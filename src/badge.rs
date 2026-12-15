use chrono::NaiveDate;

use crate::TaskList;

pub const DESKTOP_FILE_ID: &str = "dev.opentodo.OpenToDo.desktop";

/// Returns the number of open tasks due today or already overdue.
pub fn due_badge_count(lists: &[TaskList], today: NaiveDate) -> u64 {
    lists
        .iter()
        .flat_map(|list| &list.tasks)
        .filter(|task| !task.completed && task.due.is_some_and(|due| due <= today))
        .count() as u64
}

pub struct BadgeService {
    platform: platform::PlatformBadge,
}

impl BadgeService {
    /// `hwnd` is used only by the unpackaged Windows fallback.
    pub fn new(hwnd: Option<isize>) -> Self {
        Self {
            platform: platform::PlatformBadge::new(hwnd),
        }
    }

    pub fn update(&mut self, count: u64) {
        self.platform.set_count(count.min(i64::MAX as u64) as i64);
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::{collections::HashMap, sync::mpsc, thread, time::Duration};

    use zbus::{blocking::Connection, zvariant::Value};

    use super::DESKTOP_FILE_ID;
    use crate::i18n::{Key, tr};

    const OBJECT_PATH: &str = "/com/canonical/unity/launcherentry/1";
    const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";

    pub struct PlatformBadge {
        sender: mpsc::Sender<i64>,
        last_count: Option<i64>,
    }

    impl PlatformBadge {
        pub fn new(_: Option<isize>) -> Self {
            let (sender, receiver) = mpsc::channel();
            let thread_error = tr(Key::BadgeThreadStart);
            thread::Builder::new()
                .name("open-to-do-launcher-badge".into())
                .spawn(move || emit_updates(receiver))
                .expect(thread_error);
            Self {
                sender,
                last_count: None,
            }
        }

        pub fn set_count(&mut self, count: i64) {
            if self.last_count == Some(count) {
                return;
            }
            self.last_count = Some(count);
            let _ = self.sender.send(count.max(0));
        }
    }

    impl Drop for PlatformBadge {
        fn drop(&mut self) {
            let _ = self.sender.send(0);
        }
    }

    fn emit_updates(receiver: mpsc::Receiver<i64>) {
        let mut connection = Connection::session().ok();
        let mut current = 0;
        loop {
            match receiver.recv_timeout(Duration::from_secs(5)) {
                Ok(count) => current = count,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => current = 0,
            }

            if connection.is_none() {
                connection = Connection::session().ok();
            }
            if let Some(active) = &connection {
                let uri = format!("application://{DESKTOP_FILE_ID}");
                let properties = HashMap::from([
                    ("count", Value::from(current)),
                    ("count-visible", Value::from(current > 0)),
                ]);
                if active
                    .emit_signal(
                        None::<&str>,
                        OBJECT_PATH,
                        INTERFACE,
                        "Update",
                        &(uri, properties),
                    )
                    .is_err()
                {
                    connection = None;
                }
            }
            if matches!(receiver.try_recv(), Err(mpsc::TryRecvError::Disconnected)) {
                break;
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::{ffi::c_void, mem, ptr};

    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{BadgeNotification, BadgeTemplateType, BadgeUpdateManager},
        Win32::{
            Foundation::{COLORREF, HWND, RECT},
            Graphics::Gdi::*,
            System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx},
            UI::{
                HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
                Shell::{ITaskbarList3, TaskbarList},
                WindowsAndMessaging::*,
            },
        },
        core::{HSTRING, PCWSTR},
    };
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentPackageFullName(length: *mut u32, full_name: *mut u16) -> i32;
    }

    const ERROR_INSUFFICIENT_BUFFER: i32 = 122;

    pub struct PlatformBadge {
        hwnd: Option<isize>,
        packaged: bool,
        last_count: Option<u32>,
    }

    impl PlatformBadge {
        pub fn new(hwnd: Option<isize>) -> Self {
            Self {
                hwnd,
                packaged: has_package_identity(),
                last_count: None,
            }
        }

        pub fn set_count(&mut self, count: i64) {
            let count = count.clamp(0, 100) as u32;
            if self.last_count == Some(count) {
                return;
            }
            self.last_count = Some(count);
            if self.packaged && update_native_badge(count).is_ok() {
                return;
            }
            if let Some(hwnd) = self.hwnd {
                let _ = update_overlay_badge(hwnd, count);
            }
        }
    }

    impl Drop for PlatformBadge {
        fn drop(&mut self) {
            if self.packaged {
                let _ = update_native_badge(0);
            }
            if let Some(hwnd) = self.hwnd {
                let _ = update_overlay_badge(hwnd, 0);
            }
        }
    }

    fn has_package_identity() -> bool {
        let mut length = 0;
        let result = unsafe { GetCurrentPackageFullName(&mut length, ptr::null_mut()) };
        result == ERROR_INSUFFICIENT_BUFFER
    }

    fn update_native_badge(count: u32) -> windows::core::Result<()> {
        let updater = BadgeUpdateManager::CreateBadgeUpdaterForApplication()?;
        if count == 0 {
            return updater.Clear();
        }
        let document: XmlDocument =
            BadgeUpdateManager::GetTemplateContent(BadgeTemplateType::BadgeNumber)?;
        document
            .DocumentElement()?
            .SetAttribute(&HSTRING::from("value"), &HSTRING::from(count.to_string()))?;
        let notification = BadgeNotification::CreateBadgeNotification(&document)?;
        updater.Update(&notification)
    }

    fn update_overlay_badge(hwnd: isize, count: u32) -> windows::core::Result<()> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_ALL)?;
            let hwnd = HWND(hwnd as *mut c_void);
            if count == 0 {
                return taskbar.SetOverlayIcon(hwnd, HICON::default(), PCWSTR::null());
            }
            let description = wide(&crate::i18n::trf(
                crate::i18n::Key::BadgeDescription,
                &[("count", &count.to_string())],
            ));
            let icon = draw_badge_icon(hwnd, count)?;
            let result = taskbar.SetOverlayIcon(hwnd, icon, PCWSTR(description.as_ptr()));
            let _ = DestroyIcon(icon);
            result
        }
    }

    fn draw_badge_icon(hwnd: HWND, count: u32) -> windows::core::Result<HICON> {
        unsafe {
            let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd)).max(16);
            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            let mut bitmap_info = BITMAPINFO::default();
            bitmap_info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
            bitmap_info.bmiHeader.biWidth = size;
            bitmap_info.bmiHeader.biHeight = -size;
            bitmap_info.bmiHeader.biPlanes = 1;
            bitmap_info.bmiHeader.biBitCount = 32;
            bitmap_info.bmiHeader.biCompression = BI_RGB.0;
            let mut bits = ptr::null_mut();
            let bitmap =
                CreateDIBSection(Some(hdc), &bitmap_info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                let _ = DeleteDC(hdc);
                return Err(windows::core::Error::from_thread());
            }
            let pixel_len = size as usize * size as usize * 4;
            ptr::write_bytes(bits, 0, pixel_len);
            let old_bitmap = SelectObject(hdc, HGDIOBJ(bitmap.0));
            let brush = CreateSolidBrush(COLORREF(0x0000_00d0));
            let old_brush = SelectObject(hdc, HGDIOBJ(brush.0));
            let _ = Ellipse(hdc, 0, 0, size, size);

            let mut font_info = LOGFONTW {
                lfHeight: -(size * 3 / 5),
                lfWeight: FW_BOLD.0 as i32,
                ..Default::default()
            };
            let face = wide("Segoe UI");
            let face_len = face.len().min(font_info.lfFaceName.len());
            font_info.lfFaceName[..face_len].copy_from_slice(&face[..face_len]);
            let font = CreateFontIndirectW(&font_info);
            let old_font = SelectObject(hdc, HGDIOBJ(font.0));
            let _ = SetBkMode(hdc, TRANSPARENT);
            let _ = SetTextColor(hdc, COLORREF(0x00ff_ffff));
            let label = if count > 99 {
                "99+".into()
            } else {
                count.to_string()
            };
            let mut text: Vec<u16> = label.encode_utf16().collect();
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: size,
                bottom: size,
            };
            let _ = DrawTextW(
                hdc,
                &mut text,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
            );

            SelectObject(hdc, old_font);
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_bitmap);

            let pixels = ptr::slice_from_raw_parts_mut(bits as *mut u8, pixel_len);
            let radius = (size as i32) / 2;
            let stride = (size as usize).div_ceil(16) * 2;
            let mut mask_bits = vec![0u8; stride * size as usize];
            for y in 0..size as i32 {
                for x in 0..size as i32 {
                    let dx = x - radius;
                    let dy = y - radius;
                    let inside = dx * dx + dy * dy <= radius * radius;
                    if inside {
                        let alpha = (y as usize * size as usize + x as usize) * 4 + 3;
                        (*pixels)[alpha] = 255;
                    } else {
                        let bit = y as usize * stride + (x as usize / 8);
                        mask_bits[bit] |= 0x80 >> (x % 8);
                    }
                }
            }
            let mask = CreateBitmap(
                size as i32,
                size as i32,
                1,
                1,
                Some(mask_bits.as_ptr() as *const c_void),
            );
            let icon_info = ICONINFO {
                fIcon: true.into(),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask,
                hbmColor: bitmap,
            };
            let icon = CreateIconIndirect(&icon_info);
            let _ = DeleteObject(HGDIOBJ(mask.0));
            let _ = DeleteObject(HGDIOBJ(font.0));
            let _ = DeleteObject(HGDIOBJ(brush.0));
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(hdc);
            let icon = icon?;
            if icon.is_invalid() {
                Err(windows::core::Error::from_thread())
            } else {
                Ok(icon)
            }
        }
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain([0]).collect()
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod platform {
    pub struct PlatformBadge;

    impl PlatformBadge {
        pub fn new(_: Option<isize>) -> Self {
            Self
        }

        pub fn set_count(&mut self, _: i64) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Task;

    fn list(tasks: Vec<Task>) -> TaskList {
        TaskList {
            name: "Test".into(),
            file_name: "Test.txt".into(),
            tasks,
        }
    }

    #[test]
    fn counts_only_open_tasks_due_today_or_overdue() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let mut overdue = Task::new("Scaduta");
        overdue.due = NaiveDate::from_ymd_opt(2026, 12, 1);
        let mut today_task = Task::new("Oggi");
        today_task.due = Some(today);
        let mut future = Task::new("Futura");
        future.due = NaiveDate::from_ymd_opt(2026, 12, 11);
        let mut completed = Task::new("Completata");
        completed.due = Some(today);
        completed.completed = true;
        let no_date = Task::new("Senza data");

        let count = due_badge_count(
            &[
                list(vec![overdue, today_task]),
                list(vec![future, completed, no_date]),
            ],
            today,
        );
        assert_eq!(count, 2);
    }
}
