use std::{
    cmp::Ordering as CmpOrdering,
    path::{Path, PathBuf},
    time::Duration,
};

use chrono::{Duration as ChronoDuration, Local, NaiveDate};
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, IconName, IndexPath, Selectable, StyledExt, Theme, ThemeMode,
    WindowExt,
    button::{Button, ButtonVariant, ButtonVariants},
    calendar::Date as PickerDate,
    checkbox::Checkbox,
    date_picker::{DatePicker, DatePickerEvent, DatePickerState},
    dialog::{DialogClose, DialogFooter},
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    menu::{ContextMenuExt as _, PopupMenuItem},
    select::{Select, SelectEvent, SelectState},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use open_to_do::{
    AppSettings, BadgeService, DEFAULT_LIST_FILE_NAME, Key, Lang, Ordering, Recurrence, Step,
    Storage, Task, TaskList, ViewFilter, ViewOrdering, due_badge_count, move_item_before,
    transfer::{
        ArchiveKind, ArchiveOptions, ArchivePreview, create_archive, inspect_archive,
        restore_archive,
    },
    updates::{self, UpdateState},
};

fn archive_kind_label(kind: ArchiveKind, lang: Lang) -> &'static str {
    match kind {
        ArchiveKind::Backup => lang.t(Key::ArchiveKindBackup),
        ArchiveKind::Export => lang.t(Key::ArchiveKindExport),
    }
}

fn recurrence_options(lang: Lang) -> [&'static str; 5] {
    [
        lang.t(Key::RecurrenceNone),
        lang.t(Key::RecurrenceEveryDay),
        lang.t(Key::RecurrenceEveryWeek),
        lang.t(Key::RecurrenceEveryMonth),
        lang.t(Key::RecurrenceEveryYear),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TaskRef {
    list: String,
    id: String,
}

#[derive(Clone)]
struct TaskDrag {
    source: TaskRef,
    view_key: String,
    title: String,
}

#[derive(Clone)]
struct StepDrag {
    task: TaskRef,
    index: usize,
    title: String,
}

struct DragPreview(String);

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .shadow_md()
            .child(self.0.clone())
    }
}

pub struct OpenToDoApp {
    storage: Storage,
    badge: BadgeService,
    lists: Vec<TaskList>,
    ordering: Ordering,
    filter: ViewFilter,
    selected: Option<TaskRef>,
    show_completed: bool,
    dark_theme: bool,
    lang: Lang,
    auto_check_updates: bool,
    update_state: UpdateState,
    status: String,
    quick_add: Entity<InputState>,
    search: Entity<InputState>,
    new_list: Entity<InputState>,
    new_step: Entity<InputState>,
    detail_step: Entity<InputState>,
    editing_step: Option<usize>,
    detail_title: Entity<InputState>,
    detail_due: Entity<DatePickerState>,
    detail_notes: Entity<TextareaState>,
    recurrence: Entity<SelectState<Vec<&'static str>>>,
    detail_loaded: Option<TaskRef>,
    syncing_details: bool,
    transfer_busy: bool,
    include_recovery: bool,
    apply_imported_theme: bool,
    transfer_status: String,
    transfer_preview: Option<ArchivePreview>,
    _subscriptions: Vec<Subscription>,
}

impl OpenToDoApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::load();
        let lang = open_to_do::i18n::current();
        let dark_theme = settings.dark_theme;
        let auto_check_updates = settings.check_updates;
        Theme::change(
            if dark_theme {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            Some(window),
            cx,
        );
        let mut storage = Storage::open(settings.storage_root.clone()).unwrap_or_else(|error| {
            eprintln!(
                "{}",
                open_to_do::i18n::trf(Key::ArchiveOpenError, &[("error", &format!("{error:#}"))])
            );
            let fatal_error = open_to_do::i18n::tr(Key::ArchiveOpenFatal);
            Storage::open(open_to_do::storage::fallback_storage_root()).expect(fatal_error)
        });
        let lists = storage.load_lists().unwrap_or_default();
        let ordering = storage.load_ordering().unwrap_or_default();
        let filter = lists
            .first()
            .map(|list| ViewFilter::List(list.file_name.clone()))
            .unwrap_or(ViewFilter::All);

        let quick_add =
            cx.new(|cx| InputState::new(window, cx).placeholder(lang.t(Key::AddTaskPlaceholder)));
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(lang.t(Key::SearchPlaceholder)));
        let new_list =
            cx.new(|cx| InputState::new(window, cx).placeholder(lang.t(Key::NewListPlaceholder)));
        let new_step =
            cx.new(|cx| InputState::new(window, cx).placeholder(lang.t(Key::AddStepPlaceholder)));
        let detail_step =
            cx.new(|cx| InputState::new(window, cx).placeholder(lang.t(Key::StepTitlePlaceholder)));
        let detail_title =
            cx.new(|cx| InputState::new(window, cx).placeholder(lang.t(Key::TaskTitlePlaceholder)));
        let detail_due = cx.new(|cx| DatePickerState::new(window, cx).date_format("%Y-%m-%d"));
        let detail_notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(5)
                .placeholder(lang.t(Key::NotePlaceholder))
        });
        let recurrence = cx.new(|cx| {
            SelectState::new(
                recurrence_options(lang).to_vec(),
                Some(IndexPath::default()),
                window,
                cx,
            )
        });

        let mut subscriptions = Vec::new();
        subscriptions.push(
            cx.subscribe_in(&quick_add, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add_task(window, cx);
                }
            }),
        );
        subscriptions.push(
            cx.subscribe_in(&new_list, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.create_list(window, cx);
                }
            }),
        );
        subscriptions.push(
            cx.subscribe_in(&new_step, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add_step(window, cx);
                }
            }),
        );
        subscriptions.push(
            cx.subscribe_in(&detail_step, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.save_step_title(cx);
                }
            }),
        );
        subscriptions.push(cx.subscribe_in(&search, window, |_, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        subscriptions.push(
            cx.subscribe_in(&detail_title, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.save_detail_text(cx);
                }
            }),
        );
        subscriptions.push(
            cx.subscribe_in(&detail_due, window, |this, _, event, _, cx| {
                let DatePickerEvent::Change(value) = event;
                if this.syncing_details {
                    return;
                }
                let due = picker_to_naive(value.date());
                if let Some(reference) = this.detail_loaded.clone() {
                    this.set_due(reference, due, cx);
                }
            }),
        );
        subscriptions.push(
            cx.subscribe_in(&detail_notes, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::Blur) {
                    this.save_detail_text(cx);
                }
            }),
        );
        subscriptions.push(
            cx.subscribe_in(&recurrence, window, |this, _, event, _, cx| {
                let SelectEvent::Confirm(value) = event;
                if !this.syncing_details {
                    let options = recurrence_options(this.lang);
                    let index = value.map_or(0, |selected| {
                        options
                            .iter()
                            .position(|candidate| *candidate == selected)
                            .unwrap_or(0)
                    });
                    this.set_recurrence(index, cx);
                }
            }),
        );

        let mut app = Self {
            storage,
            badge: BadgeService::new(native_hwnd(window)),
            lists,
            ordering,
            filter,
            selected: None,
            show_completed: false,
            dark_theme,
            lang,
            auto_check_updates,
            update_state: UpdateState::Idle,
            status: lang.t(Key::Ready).to_owned(),
            quick_add,
            search,
            new_list,
            new_step,
            detail_step,
            editing_step: None,
            detail_title,
            detail_due,
            detail_notes,
            recurrence,
            detail_loaded: None,
            syncing_details: false,
            transfer_busy: false,
            include_recovery: true,
            apply_imported_theme: false,
            transfer_status: String::new(),
            transfer_preview: None,
            _subscriptions: subscriptions,
        };
        app.refresh_badge();
        app.start_watcher(cx);
        if app.auto_check_updates {
            app.check_updates(cx);
        }
        app
    }

    fn t(&self, key: Key) -> &'static str {
        self.lang.t(key)
    }

    fn tf(&self, key: Key, args: &[(&str, &str)]) -> String {
        self.lang.tf(key, args)
    }

    fn persist_settings(&mut self) {
        let settings = AppSettings {
            storage_root: self.storage.root().to_path_buf(),
            dark_theme: self.dark_theme,
            check_updates: self.auto_check_updates,
        };
        if let Err(error) = settings.save() {
            self.status = self.tf(Key::SettingSaveError, &[("error", &error.to_string())]);
        }
    }

    fn check_updates(&mut self, cx: &mut Context<Self>) {
        if matches!(self.update_state, UpdateState::Checking) {
            return;
        }
        self.update_state = UpdateState::Checking;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result =
                smol::unblock(|| std::panic::catch_unwind(updates::check_for_update)).await;
            this.update(cx, |this, cx| {
                this.update_state = match result {
                    Ok(Ok(Some(info))) => UpdateState::Available {
                        current: updates::current_version().to_owned(),
                        latest: info.version,
                        url: info.url,
                    },
                    Ok(Ok(None)) => UpdateState::UpToDate {
                        current: updates::current_version().to_owned(),
                    },
                    _ => UpdateState::Failed,
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn refresh_badge(&mut self) {
        self.badge
            .update(due_badge_count(&self.lists, self.today()));
    }

    fn today(&self) -> NaiveDate {
        Local::now().date_naive()
    }

    fn start_watcher(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                smol::Timer::after(Duration::from_secs(2)).await;
                let alive = this.update_in(cx, |this, window, cx| {
                    if this.transfer_busy {
                        return;
                    }
                    this.refresh_badge();
                    match this.storage.has_external_changes() {
                        Ok(true) => {
                            this.save_detail_text(cx);
                            match this.storage.load_lists() {
                                Ok(lists) => {
                                    let lang = this.lang;
                                    this.lists = lists;
                                    this.status = match this.storage.load_ordering() {
                                        Ok(ordering) => {
                                            this.ordering = ordering;
                                            lang.t(Key::ExternalSynced).to_owned()
                                        }
                                        Err(error) => lang.tf(
                                            Key::OrderingReadError,
                                            &[("error", &format!("{error:#}"))],
                                        ),
                                    };
                                    if this.selected_task().is_some() {
                                        this.sync_detail_inputs(window, cx);
                                    } else {
                                        this.selected = None;
                                        this.detail_loaded = None;
                                        this.editing_step = None;
                                    }
                                    this.refresh_badge();
                                }
                                Err(error) => {
                                    let lang = this.lang;
                                    this.status = lang
                                        .tf(Key::ReloadError, &[("error", &format!("{error:#}"))]);
                                }
                            }
                        }
                        Ok(false) => return,
                        Err(error) => {
                            let lang = this.lang;
                            this.status =
                                lang.tf(Key::SyncError, &[("error", &format!("{error:#}"))]);
                        }
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn task(&self, reference: &TaskRef) -> Option<Task> {
        self.lists
            .iter()
            .find(|list| list.file_name == reference.list)?
            .task(&reference.id)
            .cloned()
    }

    fn selected_task(&self) -> Option<Task> {
        self.task(self.selected.as_ref()?)
    }

    fn select_task(&mut self, selected: TaskRef, window: &mut Window, cx: &mut Context<Self>) {
        self.save_detail_text(cx);
        self.save_step_title(cx);
        self.selected = Some(selected);
        self.sync_detail_inputs(window, cx);
        cx.notify();
    }

    fn sync_detail_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.syncing_details = true;
        self.editing_step = None;
        self.detail_loaded = self.selected.clone();
        let task = self.selected_task();
        let title = task
            .as_ref()
            .map_or("", |task| task.title.as_str())
            .to_owned();
        let due = task.as_ref().and_then(|task| task.due);
        let notes = task
            .as_ref()
            .map_or("", |task| task.notes.as_str())
            .to_owned();
        let recurrence = match task.as_ref().and_then(|task| task.recurrence) {
            None => 0,
            Some(Recurrence::Daily(1)) => 1,
            Some(Recurrence::Weekly(1)) => 2,
            Some(Recurrence::Monthly(1)) => 3,
            Some(Recurrence::Yearly(1)) => 4,
            Some(_) => 0,
        };
        self.detail_title.update(cx, |state, cx| {
            state.set_value(title, window, cx);
        });
        self.detail_due.update(cx, |state, cx| {
            state.set_date(naive_to_picker(due), window, cx);
        });
        self.detail_notes.update(cx, |state, cx| {
            state.set_value(notes, window, cx);
        });
        self.recurrence.update(cx, |state, cx| {
            state.set_selected_index(Some(IndexPath::default().row(recurrence)), window, cx);
        });
        self.new_step.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.detail_step.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.syncing_details = false;
    }

    fn save_detail_text(&mut self, cx: &mut Context<Self>) -> bool {
        if self.syncing_details {
            return true;
        }
        let Some(reference) = self.detail_loaded.clone() else {
            return true;
        };
        let title = self.detail_title.read(cx).value().trim().to_owned();
        let notes = self.detail_notes.read(cx).value().to_string();
        let Some(mut list) = self
            .lists
            .iter()
            .find(|list| list.file_name == reference.list)
            .cloned()
        else {
            return true;
        };
        let Some(task) = list.task_mut(&reference.id) else {
            return true;
        };
        if title.is_empty() {
            self.status = self.t(Key::TitleEmpty).to_owned();
            cx.notify();
            return false;
        }
        if task.title == title && task.notes == notes {
            return true;
        }
        task.title = title;
        task.notes = notes;
        self.persist_list(list, cx)
    }

    fn add_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.quick_add.read(cx).value().trim().to_owned();
        if title.is_empty() {
            return;
        }
        let Some(mut list) = self.target_list() else {
            self.status = self.t(Key::CreateListFirst).to_owned();
            cx.notify();
            return;
        };
        let mut task = Task::new(title);
        match self.filter {
            ViewFilter::MyDay => task.my_day = Some(self.today()),
            ViewFilter::Important => task.starred = true,
            ViewFilter::Planned => task.due = Some(self.today()),
            _ => {}
        }
        let reference = TaskRef {
            list: list.file_name.clone(),
            id: task.id.clone(),
        };
        list.tasks.push(task);
        if self.persist_list(list, cx) {
            self.selected = Some(reference);
            self.sync_detail_inputs(window, cx);
            self.quick_add.update(cx, |state, cx| {
                state.set_value("", window, cx);
            });
        }
    }

    fn target_list(&self) -> Option<TaskList> {
        if let ViewFilter::List(file_name) = &self.filter {
            return self
                .lists
                .iter()
                .find(|list| &list.file_name == file_name)
                .cloned();
        }
        self.lists
            .iter()
            .find(|list| list.file_name == DEFAULT_LIST_FILE_NAME)
            .or_else(|| self.lists.first())
            .cloned()
    }

    fn create_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_list.read(cx).value().trim().to_owned();
        match self.storage.create_list(&name) {
            Ok(list) => {
                self.filter = ViewFilter::List(list.file_name.clone());
                self.selected = None;
                self.detail_loaded = None;
                self.status = self.tf(Key::ListCreated, &[("name", &list.name)]);
                self.lists = self.storage.load_lists().unwrap_or_default();
                self.new_list.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                });
                cx.notify();
            }
            Err(error) => {
                self.status = format!("{error:#}");
                cx.notify();
            }
        }
    }

    fn toggle_task(&mut self, reference: TaskRef, completed: bool, cx: &mut Context<Self>) {
        self.mutate_task(&reference, cx, |task, today| {
            task.set_completed(completed, today)
        });
    }

    fn mutate_task(
        &mut self,
        reference: &TaskRef,
        cx: &mut Context<Self>,
        mutation: impl FnOnce(&mut Task, NaiveDate) -> Option<Task>,
    ) {
        let Some(mut list) = self
            .lists
            .iter()
            .find(|list| list.file_name == reference.list)
            .cloned()
        else {
            return;
        };
        let Some(task) = list.task_mut(&reference.id) else {
            return;
        };
        let next = mutation(task, self.today());
        if let Some(next) = next {
            list.tasks.push(next);
        }
        self.persist_list(list, cx);
    }

    fn toggle_star(&mut self, reference: TaskRef, cx: &mut Context<Self>) {
        self.mutate_task(&reference, cx, |task, _| {
            task.starred = !task.starred;
            None
        });
    }

    fn toggle_my_day(&mut self, reference: TaskRef, cx: &mut Context<Self>) {
        self.mutate_task(&reference, cx, |task, today| {
            task.toggle_my_day(today);
            None
        });
    }

    fn set_due(&mut self, reference: TaskRef, due: Option<NaiveDate>, cx: &mut Context<Self>) {
        self.mutate_task(&reference, cx, |task, _| {
            task.due = due;
            None
        });
    }

    fn set_recurrence(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(reference) = self.detail_loaded.clone() else {
            return;
        };
        let recurrence = match index {
            1 => Some(Recurrence::Daily(1)),
            2 => Some(Recurrence::Weekly(1)),
            3 => Some(Recurrence::Monthly(1)),
            4 => Some(Recurrence::Yearly(1)),
            _ => None,
        };
        self.mutate_task(&reference, cx, |task, _| {
            task.recurrence = recurrence;
            None
        });
    }

    fn begin_edit_step(
        &mut self,
        index: usize,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing_step == Some(index) {
            return;
        }
        self.save_step_title(cx);
        self.editing_step = Some(index);
        self.detail_step.update(cx, |state, cx| {
            state.set_value(title, window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    fn save_step_title(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.editing_step.take() else {
            return;
        };
        let title = self.detail_step.read(cx).value().trim().to_owned();
        if title.is_empty() {
            self.status = self.t(Key::StepTitleEmpty).to_owned();
            cx.notify();
            return;
        }
        let Some(reference) = self.selected.clone() else {
            cx.notify();
            return;
        };
        let unchanged = self
            .task(&reference)
            .and_then(|task| task.steps.get(index).map(|step| step.title == title))
            .unwrap_or(true);
        if unchanged {
            cx.notify();
            return;
        }
        self.mutate_task(&reference, cx, |task, _| {
            if let Some(step) = task.steps.get_mut(index) {
                step.title = title;
            }
            None
        });
    }

    fn add_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.new_step.read(cx).value().trim().to_owned();
        let Some(reference) = self.selected.clone() else {
            return;
        };
        if title.is_empty() {
            return;
        }
        self.mutate_task(&reference, cx, |task, _| {
            task.steps.push(Step::new(title));
            None
        });
        self.new_step.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
    }

    fn toggle_step(&mut self, index: usize, completed: bool, cx: &mut Context<Self>) {
        if let Some(reference) = self.selected.clone() {
            self.mutate_task(&reference, cx, |task, _| {
                if let Some(step) = task.steps.get_mut(index) {
                    step.completed = completed;
                }
                None
            });
        }
    }

    fn delete_step(&mut self, index: usize, cx: &mut Context<Self>) {
        self.save_step_title(cx);
        self.editing_step = None;
        if let Some(reference) = self.selected.clone() {
            self.mutate_task(&reference, cx, |task, _| {
                if index < task.steps.len() {
                    task.steps.remove(index);
                }
                None
            });
        }
    }

    fn delete_task(&mut self, reference: TaskRef, cx: &mut Context<Self>) {
        if let Some(mut list) = self
            .lists
            .iter()
            .find(|list| list.file_name == reference.list)
            .cloned()
        {
            list.tasks.retain(|task| task.id != reference.id);
            self.persist_list(list, cx);
        }
        if self.selected.as_ref() == Some(&reference) {
            self.selected = None;
            self.detail_loaded = None;
        }
        let mut ordering = self.ordering.clone();
        let mut ordering_changed = false;
        for view in ordering.views.values_mut() {
            let before = view.task_ids.len();
            view.task_ids.retain(|id| id != &reference.id);
            ordering_changed |= view.task_ids.len() != before;
        }
        if ordering_changed {
            self.persist_ordering(ordering, cx);
        }
        cx.notify();
    }

    fn move_task_to_list(
        &mut self,
        reference: TaskRef,
        destination: String,
        cx: &mut Context<Self>,
    ) {
        if reference.list == destination {
            return;
        }
        let Some(mut source) = self
            .lists
            .iter()
            .find(|list| list.file_name == reference.list)
            .cloned()
        else {
            return;
        };
        let Some(mut target) = self
            .lists
            .iter()
            .find(|list| list.file_name == destination)
            .cloned()
        else {
            return;
        };
        let Some(index) = source.tasks.iter().position(|task| task.id == reference.id) else {
            return;
        };
        let task = source.tasks.remove(index);
        let destination_name = target.name.clone();
        target.tasks.push(task);
        match self.storage.save_list_pair(&target, &source) {
            Ok(()) => {
                self.replace_list(target);
                self.replace_list(source);
                if self.selected.as_ref() == Some(&reference) {
                    self.selected = Some(TaskRef {
                        list: destination,
                        id: reference.id,
                    });
                    self.detail_loaded = self.selected.clone();
                }
                self.status = self.tf(Key::TaskMoved, &[("name", &destination_name)]);
            }
            Err(error) => {
                self.status = format!("{error:#}");
                self.lists = self.storage.load_lists().unwrap_or_default();
            }
        }
        self.refresh_badge();
        cx.notify();
    }

    fn open_due_dialog(&mut self, reference: TaskRef, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.task(&reference).and_then(|task| task.due);
        let picker = cx.new(|cx| {
            let mut picker = DatePickerState::new(window, cx).date_format("%Y-%m-%d");
            picker.set_date(naive_to_picker(current), window, cx);
            picker
        });
        let view = cx.entity();
        let lang = self.lang;
        window.open_dialog(cx, move |dialog, _, _| {
            let picker = picker.clone();
            let reference = reference.clone();
            let view = view.clone();
            dialog
                .title(lang.t(Key::SelectDueTitle))
                .child(
                    div().w(px(360.)).child(
                        DatePicker::new(&picker)
                            .placeholder(lang.t(Key::SelectDatePlaceholder))
                            .cleanable(true),
                    ),
                )
                .on_ok(move |_, _, cx| {
                    let due = picker_to_naive(picker.read(cx).date());
                    view.update(cx, |this, cx| {
                        this.set_due(reference.clone(), due, cx);
                    });
                    true
                })
        });
    }

    fn request_delete_current_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ViewFilter::List(file_name) = &self.filter else {
            return;
        };
        if file_name == DEFAULT_LIST_FILE_NAME {
            self.status = self.t(Key::DefaultListUndeletable).to_owned();
            cx.notify();
            return;
        }
        let Some(list) = self
            .lists
            .iter()
            .find(|list| &list.file_name == file_name)
            .cloned()
        else {
            return;
        };
        let name = list.name;
        let file_name = list.file_name;
        let view = cx.entity();
        let lang = self.lang;
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            let file_name = file_name.clone();
            alert
                .title(lang.tf(Key::DeleteListTitle, &[("name", &name)]))
                .description(lang.t(Key::DeleteListDescription))
                .icon(Icon::new(IconName::Delete))
                .confirm()
                .ok_text(lang.t(Key::Delete))
                .cancel_text(lang.t(Key::Cancel))
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        this.delete_list(file_name.clone(), cx);
                    });
                    true
                })
        });
    }

    fn delete_list(&mut self, file_name: String, cx: &mut Context<Self>) {
        if let Some(list) = self
            .lists
            .iter()
            .find(|list| list.file_name == file_name)
            .cloned()
        {
            match self.storage.delete_list(&list) {
                Ok(()) => {
                    self.lists = self.storage.load_lists().unwrap_or_default();
                    self.filter = self
                        .lists
                        .first()
                        .map(|list| ViewFilter::List(list.file_name.clone()))
                        .unwrap_or(ViewFilter::All);
                    self.selected = None;
                    self.detail_loaded = None;
                    self.status = self.t(Key::ListDeleted).to_owned();
                }
                Err(error) => self.status = format!("{error:#}"),
            }
        }
        self.refresh_badge();
        cx.notify();
    }

    fn persist_list(&mut self, list: TaskList, cx: &mut Context<Self>) -> bool {
        let saved = match self.storage.save_list(&list) {
            Ok(()) => {
                self.replace_list(list);
                self.status = self.t(Key::Saved).to_owned();
                true
            }
            Err(error) => {
                self.status = format!("{error:#}");
                self.lists = self.storage.load_lists().unwrap_or_default();
                false
            }
        };
        self.refresh_badge();
        cx.notify();
        saved
    }

    fn replace_list(&mut self, list: TaskList) {
        if let Some(existing) = self
            .lists
            .iter_mut()
            .find(|existing| existing.file_name == list.file_name)
        {
            *existing = list;
        } else {
            self.lists.push(list);
        }
    }

    fn persist_ordering(&mut self, ordering: Ordering, cx: &mut Context<Self>) {
        match self.storage.save_ordering(&ordering) {
            Ok(()) => {
                self.ordering = ordering;
                self.status = self.t(Key::OrderSaved).to_owned();
            }
            Err(error) => {
                self.status = format!("{error:#}");
                self.ordering = self.storage.load_ordering().unwrap_or_default();
            }
        }
        cx.notify();
    }

    fn open_settings_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.save_detail_text(cx) {
            return;
        }
        let lang = self.lang;
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let (
                dark_theme,
                root,
                busy,
                include_recovery,
                apply_theme,
                status,
                preview,
                update_state,
                auto_check_updates,
            ) = {
                let app = view.read(cx);
                (
                    app.dark_theme,
                    app.storage.root().display().to_string(),
                    app.transfer_busy,
                    app.include_recovery,
                    app.apply_imported_theme,
                    app.transfer_status.clone(),
                    app.transfer_preview.clone(),
                    app.update_state.clone(),
                    app.auto_check_updates,
                )
            };
            let preview_text = preview.map(|preview| {
                let warnings = if preview.warnings.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", preview.warnings.join("; "))
                };
                let lists = preview.list_count.to_string();
                let tasks = preview.task_count.to_string();
                let files = preview.file_count.to_string();
                lang.tf(
                    Key::LastArchiveVerified,
                    &[
                        ("lists", &lists),
                        ("tasks", &tasks),
                        ("files", &files),
                        ("warnings", &warnings),
                    ],
                )
            });
            let theme_view = view.clone();
            let folder_view = view.clone();
            let backup_view = view.clone();
            let export_view = view.clone();
            let restore_view = view.clone();
            let recovery_view = view.clone();
            let imported_theme_view = view.clone();
            let check_updates_view = view.clone();
            let auto_updates_view = view.clone();
            let update_checking = matches!(update_state, UpdateState::Checking);
            let update_status = match update_state {
                UpdateState::Idle | UpdateState::Checking => div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(lang.t(Key::UpdateChecking))
                    .into_any_element(),
                UpdateState::UpToDate { current } => div()
                    .text_sm()
                    .child(lang.tf(Key::UpdateUpToDate, &[("version", &current)]))
                    .into_any_element(),
                UpdateState::Available { latest, url, .. } => v_flex()
                    .gap_2()
                    .items_start()
                    .child(
                        div()
                            .text_sm()
                            .child(lang.tf(Key::UpdateAvailable, &[("version", &latest)])),
                    )
                    .child(
                        Button::new("open-release")
                            .primary()
                            .icon(IconName::ExternalLink)
                            .label(lang.t(Key::OpenReleasePage))
                            .on_click(move |_, _, cx| {
                                cx.open_url(&url);
                            }),
                    )
                    .into_any_element(),
                UpdateState::Failed => div()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(lang.t(Key::UpdateError))
                    .into_any_element(),
            };
            dialog
                .title(lang.t(Key::Settings))
                .w(px(620.))
                .overlay_closable(!busy)
                .keyboard(!busy)
                .close_button(!busy)
                .child(
                    div()
                        .id("settings-scroll")
                        .max_h(px(590.))
                        .overflow_y_scroll()
                        .child(
                            v_flex()
                                .gap_5()
                                .pr_1()
                                .child(
                                    v_flex()
                                        .gap_3()
                                        .child(div().font_semibold().child(lang.t(Key::Appearance)))
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_3()
                                                .child(
                                                    v_flex()
                                                        .gap_1()
                                                        .child(lang.t(Key::AppTheme))
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(
                                                                    cx.theme().muted_foreground,
                                                                )
                                                                .child(if dark_theme {
                                                                    lang.t(Key::DarkThemeActive)
                                                                } else {
                                                                    lang.t(Key::LightThemeActive)
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    Button::new("settings-theme")
                                                        .icon(if dark_theme {
                                                            IconName::Sun
                                                        } else {
                                                            IconName::Moon
                                                        })
                                                        .label(if dark_theme {
                                                            lang.t(Key::UseLightTheme)
                                                        } else {
                                                            lang.t(Key::UseDarkTheme)
                                                        })
                                                        .disabled(busy)
                                                        .on_click(move |_, window, cx| {
                                                            theme_view.update(cx, |this, cx| {
                                                                this.toggle_theme(window, cx);
                                                            });
                                                        }),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_3()
                                                .child(
                                                    v_flex()
                                                        .gap_1()
                                                        .child(lang.t(Key::LanguageLabel))
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(
                                                                    cx.theme().muted_foreground,
                                                                )
                                                                .child(
                                                                    lang.t(Key::LanguageAutomatic),
                                                                ),
                                                        ),
                                                )
                                                .child(div().text_sm().child(lang.native_name())),
                                        ),
                                )
                                .child(div().h(px(1.)).bg(cx.theme().border))
                                .child(
                                    v_flex()
                                        .gap_3()
                                        .child(
                                            div()
                                                .font_semibold()
                                                .child(lang.t(Key::StorageSection)),
                                        )
                                        .child(
                                            div().text_sm().child(lang.t(Key::CurrentDataFolder)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(root),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(lang.t(Key::ChangeFolderWarning)),
                                        )
                                        .child(
                                            Button::new("settings-folder")
                                                .icon(IconName::FolderOpen)
                                                .label(lang.t(Key::ChooseFolder))
                                                .disabled(busy)
                                                .on_click(move |_, _, cx| {
                                                    folder_view.update(cx, |this, cx| {
                                                        this.choose_folder(cx);
                                                    });
                                                }),
                                        ),
                                )
                                .child(div().h(px(1.)).bg(cx.theme().border))
                                .child(
                                    v_flex()
                                        .gap_3()
                                        .child(
                                            div().font_semibold().child(lang.t(Key::BackupSection)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(lang.t(Key::BackupDescription)),
                                        )
                                        .child(
                                            Checkbox::new("include-recovery")
                                                .label(lang.t(Key::IncludeRecovery))
                                                .checked(include_recovery)
                                                .disabled(busy)
                                                .on_change(move |value, _, cx| {
                                                    recovery_view.update(cx, |this, cx| {
                                                        this.include_recovery = *value;
                                                        cx.notify();
                                                    });
                                                }),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .child(
                                                    Button::new("create-backup")
                                                        .primary()
                                                        .icon(IconName::FolderOpen)
                                                        .label(lang.t(Key::CreateBackup))
                                                        .disabled(busy)
                                                        .on_click(move |_, _, cx| {
                                                            backup_view.update(cx, |this, cx| {
                                                                this.start_archive_creation(
                                                                    ArchiveKind::Backup,
                                                                    cx,
                                                                );
                                                            });
                                                        }),
                                                )
                                                .child(
                                                    Button::new("create-export")
                                                        .icon(IconName::FileText)
                                                        .label(lang.t(Key::ExportData))
                                                        .disabled(busy)
                                                        .on_click(move |_, _, cx| {
                                                            export_view.update(cx, |this, cx| {
                                                                this.start_archive_creation(
                                                                    ArchiveKind::Export,
                                                                    cx,
                                                                );
                                                            });
                                                        }),
                                                ),
                                        )
                                        .child(div().h(px(1.)).bg(cx.theme().border))
                                        .child(
                                            div().font_semibold().child(lang.t(Key::ImportRestore)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(lang.t(Key::RestoreDescription)),
                                        )
                                        .child(
                                            Checkbox::new("apply-imported-theme")
                                                .label(lang.t(Key::ApplyImportedTheme))
                                                .checked(apply_theme)
                                                .disabled(busy)
                                                .on_change(move |value, _, cx| {
                                                    imported_theme_view.update(cx, |this, cx| {
                                                        this.apply_imported_theme = *value;
                                                        cx.notify();
                                                    });
                                                }),
                                        )
                                        .child(
                                            Button::new("restore-archive")
                                                .icon(IconName::FolderOpen)
                                                .label(lang.t(Key::ImportRestoreButton))
                                                .disabled(busy)
                                                .on_click(move |_, _, cx| {
                                                    restore_view.update(cx, |this, cx| {
                                                        this.start_restore(cx);
                                                    });
                                                }),
                                        )
                                        .when(!status.is_empty(), |this| {
                                            this.child(
                                                div()
                                                    .text_sm()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(status),
                                            )
                                        })
                                        .when_some(preview_text, |this, text| {
                                            this.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(text),
                                            )
                                        }),
                                )
                                .child(div().h(px(1.)).bg(cx.theme().border))
                                .child(
                                    v_flex()
                                        .gap_3()
                                        .child(
                                            div()
                                                .font_semibold()
                                                .child(lang.t(Key::UpdatesSection)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(lang.t(Key::UpdateDescription)),
                                        )
                                        .child(
                                            Checkbox::new("auto-check-updates")
                                                .label(lang.t(Key::AutoCheckUpdates))
                                                .checked(auto_check_updates)
                                                .disabled(busy)
                                                .on_change(move |value, _, cx| {
                                                    auto_updates_view.update(cx, |this, cx| {
                                                        this.auto_check_updates = *value;
                                                        this.persist_settings();
                                                        cx.notify();
                                                    });
                                                }),
                                        )
                                        .child(update_status)
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(lang.tf(
                                                    Key::UpdateCurrentVersion,
                                                    &[("version", updates::current_version())],
                                                )),
                                        )
                                        .child(
                                            Button::new("check-updates")
                                                .icon(IconName::RefreshCw)
                                                .label(lang.t(Key::CheckUpdates))
                                                .disabled(busy || update_checking)
                                                .on_click(move |_, _, cx| {
                                                    check_updates_view.update(cx, |this, cx| {
                                                        this.check_updates(cx);
                                                    });
                                                }),
                                        ),
                                ),
                        ),
                )
                .footer(
                    DialogFooter::new()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(concat!("Open To Do v", env!("CARGO_PKG_VERSION"))),
                        )
                        .child(
                            DialogClose::new()
                                .trigger(|button| button.label(lang.t(Key::Close)).disabled(busy)),
                        ),
                )
        });
    }

    fn start_archive_creation(&mut self, kind: ArchiveKind, cx: &mut Context<Self>) {
        if self.transfer_busy || !self.save_detail_text(cx) {
            return;
        }
        let root = self.storage.root().to_path_buf();
        let directory = root
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let suffix = match kind {
            ArchiveKind::Backup => "backup",
            ArchiveKind::Export => "export",
        };
        let suggested = format!(
            "open-to-do-{suffix}-{}.zip",
            Local::now().format("%Y%m%d-%H%M%S")
        );
        let options = ArchiveOptions {
            kind,
            include_recovery: self.include_recovery,
            dark_theme: self.dark_theme,
        };
        let response = cx.prompt_for_new_path(&directory, Some(&suggested));
        self.transfer_busy = true;
        self.transfer_status = self.t(Key::SelectArchiveDestination).to_owned();
        cx.notify();
        cx.spawn(async move |this, cx| match response.await {
            Ok(Ok(Some(destination))) => {
                this.update(cx, |this, cx| {
                    this.transfer_status = this.t(Key::CreatingArchive).to_owned();
                    cx.notify();
                })
                .ok();
                let task_destination = destination.clone();
                let result =
                    smol::unblock(move || create_archive(&root, &task_destination, options)).await;
                this.update(cx, |this, cx| {
                    let lang = this.lang;
                    this.transfer_busy = false;
                    match result {
                        Ok(preview) => {
                            this.status = lang.tf(
                                Key::ArchiveCreated,
                                &[
                                    ("kind", archive_kind_label(kind, lang)),
                                    ("path", &destination.display().to_string()),
                                ],
                            );
                            this.transfer_status = this.status.clone();
                            this.transfer_preview = Some(preview);
                        }
                        Err(error) => {
                            this.status =
                                lang.tf(Key::ArchiveFailed, &[("error", &format!("{error:#}"))]);
                            this.transfer_status = this.status.clone();
                        }
                    }
                    cx.notify();
                })
                .ok();
            }
            Ok(Ok(None)) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status = this.t(Key::OperationCancelled).to_owned();
                    cx.notify();
                })
                .ok();
            }
            Ok(Err(error)) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status =
                        this.tf(Key::FileSelectionFailed, &[("error", &error.to_string())]);
                    cx.notify();
                })
                .ok();
            }
            Err(error) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status =
                        this.tf(Key::FileSelectionFailed, &[("error", &error.to_string())]);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn start_restore(&mut self, cx: &mut Context<Self>) {
        if self.transfer_busy || !self.save_detail_text(cx) {
            return;
        }
        let response = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.t(Key::VerifyArchivePrompt).into()),
        });
        self.transfer_busy = true;
        self.transfer_status = self.t(Key::SelectZipArchive).to_owned();
        cx.notify();
        cx.spawn(async move |this, cx| match response.await {
            Ok(Ok(Some(paths))) => {
                let Some(archive) = paths.into_iter().next() else {
                    this.update(cx, |this, cx| {
                        this.transfer_busy = false;
                        cx.notify();
                    })
                    .ok();
                    return;
                };
                this.update(cx, |this, cx| {
                    this.transfer_status = this.t(Key::VerifyingArchive).to_owned();
                    cx.notify();
                })
                .ok();
                let task_archive = archive.clone();
                let result = smol::unblock(move || inspect_archive(&task_archive)).await;
                this.update_in(cx, |this, window, cx| {
                    let lang = this.lang;
                    this.transfer_busy = false;
                    match result {
                        Ok(preview) => {
                            this.transfer_status = lang.t(Key::ArchiveVerified).to_owned();
                            this.transfer_preview = Some(preview.clone());
                            this.confirm_restore(archive, preview, window, cx);
                        }
                        Err(error) => {
                            this.status =
                                lang.tf(Key::InvalidArchive, &[("error", &format!("{error:#}"))]);
                            this.transfer_status = this.status.clone();
                        }
                    }
                    cx.notify();
                })
                .ok();
            }
            Ok(Ok(None)) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status = this.t(Key::OperationCancelled).to_owned();
                    cx.notify();
                })
                .ok();
            }
            Ok(Err(error)) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status = this.tf(
                        Key::ArchiveSelectionFailed,
                        &[("error", &error.to_string())],
                    );
                    cx.notify();
                })
                .ok();
            }
            Err(error) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status = this.tf(
                        Key::ArchiveSelectionFailed,
                        &[("error", &error.to_string())],
                    );
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn confirm_restore(
        &mut self,
        archive: PathBuf,
        preview: ArchivePreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.entity();
        let lang = self.lang;
        let lists = preview.list_count.to_string();
        let tasks = preview.task_count.to_string();
        let files = preview.file_count.to_string();
        let mut description = lang.tf(
            Key::RestoreConfirmDescription,
            &[
                ("path", &archive.display().to_string()),
                ("lists", &lists),
                ("tasks", &tasks),
                ("files", &files),
            ],
        );
        if !preview.warnings.is_empty() {
            let warnings = lang.tf(
                Key::RestoreWarnings,
                &[("warnings", &preview.warnings.join("; "))],
            );
            description.push_str(&format!("\n\n{warnings}"));
        }
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            let archive = archive.clone();
            alert
                .title(lang.t(Key::RestoreConfirmTitle))
                .description(description.clone())
                .icon(Icon::new(IconName::FolderOpen))
                .confirm()
                .ok_text(lang.t(Key::ChooseFolder))
                .cancel_text(lang.t(Key::Cancel))
                .on_ok(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        this.choose_restore_destination(archive.clone(), cx);
                    });
                    true
                })
        });
    }

    fn choose_restore_destination(&mut self, archive: PathBuf, cx: &mut Context<Self>) {
        if self.transfer_busy {
            return;
        }
        let response = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.t(Key::RestoreDestinationPrompt).into()),
        });
        self.transfer_busy = true;
        self.transfer_status = self.t(Key::SelectEmptyFolder).to_owned();
        cx.notify();
        cx.spawn(async move |this, cx| match response.await {
            Ok(Ok(Some(paths))) => {
                let Some(destination) = paths.into_iter().next() else {
                    this.update(cx, |this, cx| {
                        this.transfer_busy = false;
                        cx.notify();
                    })
                    .ok();
                    return;
                };
                this.update(cx, |this, cx| {
                    this.transfer_status = this.t(Key::RestoringFiles).to_owned();
                    cx.notify();
                })
                .ok();
                let task_archive = archive.clone();
                let task_destination = destination.clone();
                let result =
                    smol::unblock(move || restore_archive(&task_archive, &task_destination)).await;
                this.update_in(cx, |this, window, cx| {
                    let lang = this.lang;
                    match result {
                        Ok(preview) => match Storage::open(destination.clone()) {
                            Ok(mut storage) => match storage.load_lists() {
                                Ok(lists) => {
                                    let ordering = match storage.load_ordering() {
                                        Ok(ordering) => ordering,
                                        Err(error) => {
                                            this.status = lang.tf(
                                                Key::RestoreExtractedOrderingError,
                                                &[
                                                    ("path", &destination.display().to_string()),
                                                    ("error", &format!("{error:#}")),
                                                ],
                                            );
                                            this.transfer_status = this.status.clone();
                                            this.transfer_busy = false;
                                            cx.notify();
                                            return;
                                        }
                                    };
                                    this.ordering = ordering;
                                    this.storage = storage;
                                    this.lists = lists;
                                    this.filter = this
                                        .lists
                                        .first()
                                        .map(|list| ViewFilter::List(list.file_name.clone()))
                                        .unwrap_or(ViewFilter::All);
                                    this.selected = None;
                                    this.detail_loaded = None;
                                    if this.apply_imported_theme
                                        && this.dark_theme != preview.dark_theme
                                    {
                                        this.dark_theme = preview.dark_theme;
                                        Theme::change(
                                            if this.dark_theme {
                                                ThemeMode::Dark
                                            } else {
                                                ThemeMode::Light
                                            },
                                            Some(window),
                                            cx,
                                        );
                                    }
                                    let settings = AppSettings {
                                        storage_root: destination.clone(),
                                        dark_theme: this.dark_theme,
                                        check_updates: this.auto_check_updates,
                                    };
                                    let path = destination.display().to_string();
                                    this.status = match settings.save() {
                                        Ok(()) => {
                                            lang.tf(Key::RestoreCompleted, &[("path", &path)])
                                        }
                                        Err(error) => lang.tf(
                                            Key::RestoreCompletedSettingsError,
                                            &[("error", &error.to_string())],
                                        ),
                                    };
                                    this.transfer_status = this.status.clone();
                                    this.transfer_preview = Some(preview);
                                    this.refresh_badge();
                                }
                                Err(error) => {
                                    this.status = lang.tf(
                                        Key::RestoreExtractedLoadError,
                                        &[
                                            ("path", &destination.display().to_string()),
                                            ("error", &format!("{error:#}")),
                                        ],
                                    );
                                    this.transfer_status = this.status.clone();
                                }
                            },
                            Err(error) => {
                                this.status = lang.tf(
                                    Key::RestoreExtractedOpenError,
                                    &[
                                        ("path", &destination.display().to_string()),
                                        ("error", &format!("{error:#}")),
                                    ],
                                );
                                this.transfer_status = this.status.clone();
                            }
                        },
                        Err(error) => {
                            this.status =
                                lang.tf(Key::RestoreFailed, &[("error", &format!("{error:#}"))]);
                            this.transfer_status = this.status.clone();
                        }
                    }
                    this.transfer_busy = false;
                    cx.notify();
                })
                .ok();
            }
            Ok(Ok(None)) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status = this.t(Key::RestoreCancelled).to_owned();
                    cx.notify();
                })
                .ok();
            }
            Ok(Err(error)) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status =
                        this.tf(Key::FolderSelectionFailed, &[("error", &error.to_string())]);
                    cx.notify();
                })
                .ok();
            }
            Err(error) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status =
                        this.tf(Key::FolderSelectionFailed, &[("error", &error.to_string())]);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        if self.transfer_busy || !self.save_detail_text(cx) {
            return;
        }
        let response = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.t(Key::UseThisFolderPrompt).into()),
        });
        self.transfer_busy = true;
        self.transfer_status = self.t(Key::SelectDataFolder).to_owned();
        cx.notify();
        cx.spawn(async move |this, cx| match response.await {
            Ok(Ok(Some(paths))) => {
                let Some(path) = paths.into_iter().next() else {
                    this.update(cx, |this, cx| {
                        this.transfer_busy = false;
                        cx.notify();
                    })
                    .ok();
                    return;
                };
                this.update(cx, |this, cx| {
                    match Storage::open(path.clone()) {
                        Ok(mut storage) => match storage.load_lists() {
                            Ok(lists) => match storage.load_ordering() {
                                Ok(ordering) => {
                                    this.ordering = ordering;
                                    this.storage = storage;
                                    this.lists = lists;
                                    this.filter = this
                                        .lists
                                        .first()
                                        .map(|list| ViewFilter::List(list.file_name.clone()))
                                        .unwrap_or(ViewFilter::All);
                                    this.selected = None;
                                    this.detail_loaded = None;
                                    this.refresh_badge();
                                    let settings = AppSettings {
                                        storage_root: path,
                                        dark_theme: this.dark_theme,
                                        check_updates: this.auto_check_updates,
                                    };
                                    this.status = match settings.save() {
                                        Ok(()) => this.t(Key::DataFolderConfigured).to_owned(),
                                        Err(error) => this.tf(
                                            Key::FolderOpenedSettingsError,
                                            &[("error", &error.to_string())],
                                        ),
                                    };
                                }
                                Err(error) => this.status = format!("{error:#}"),
                            },
                            Err(error) => this.status = format!("{error:#}"),
                        },
                        Err(error) => this.status = format!("{error:#}"),
                    }
                    this.transfer_busy = false;
                    this.transfer_status = this.status.clone();
                    cx.notify();
                })
                .ok();
            }
            Ok(Ok(None)) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status = this.t(Key::OperationCancelled).to_owned();
                    cx.notify();
                })
                .ok();
            }
            Ok(Err(error)) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status =
                        this.tf(Key::FolderSelectionFailed, &[("error", &error.to_string())]);
                    cx.notify();
                })
                .ok();
            }
            Err(error) => {
                this.update(cx, |this, cx| {
                    this.transfer_busy = false;
                    this.transfer_status =
                        this.tf(Key::FolderSelectionFailed, &[("error", &error.to_string())]);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dark_theme = !self.dark_theme;
        Theme::change(
            if self.dark_theme {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            Some(window),
            cx,
        );
        let settings = AppSettings {
            storage_root: self.storage.root().to_path_buf(),
            dark_theme: self.dark_theme,
            check_updates: self.auto_check_updates,
        };
        self.status = match settings.save() {
            Ok(()) => self.t(Key::ThemePreferenceSaved).to_owned(),
            Err(error) => self.tf(Key::ThemeSaveError, &[("error", &error.to_string())]),
        };
        cx.notify();
    }

    fn smart_view_key(filter: &ViewFilter) -> Option<&'static str> {
        match filter {
            ViewFilter::MyDay => Some("my-day"),
            ViewFilter::Important => Some("important"),
            ViewFilter::Planned => Some("planned"),
            ViewFilter::All => Some("all"),
            ViewFilter::List(_) => None,
        }
    }

    fn current_view_key(&self) -> String {
        Self::smart_view_key(&self.filter).map_or_else(
            || match &self.filter {
                ViewFilter::List(file) => format!("list:{file}"),
                _ => unreachable!(),
            },
            str::to_owned,
        )
    }

    fn visible_tasks(&self, cx: &App) -> Vec<(String, Task)> {
        let query = self.search.read(cx).value().to_lowercase();
        let today = self.today();
        let mut tasks = self
            .lists
            .iter()
            .flat_map(|list| {
                list.tasks
                    .iter()
                    .filter(|task| self.filter.matches(task, list, today))
                    .filter(|task| {
                        query.is_empty()
                            || task.title.to_lowercase().contains(&query)
                            || task.notes.to_lowercase().contains(&query)
                    })
                    .map(move |task| (list.file_name.clone(), task.clone()))
            })
            .collect::<Vec<_>>();

        if let ViewFilter::List(_) = self.filter {
            return tasks;
        }
        let key = Self::smart_view_key(&self.filter).expect("smart view");
        let view = self.ordering.views.get(key);
        if view.is_some_and(|view| view.manual) {
            let ids = view.map_or(&[][..], |view| view.task_ids.as_slice());
            tasks.sort_by(|(_, left), (_, right)| {
                rank_of(ids, &left.id)
                    .cmp(&rank_of(ids, &right.id))
                    .then_with(|| compare_tasks(left, right))
            });
        } else {
            tasks.sort_by(|(_, left), (_, right)| compare_tasks(left, right));
        }
        tasks
    }

    fn reorder_task(&mut self, drag: TaskDrag, target: Option<TaskRef>, cx: &mut Context<Self>) {
        if drag.view_key != self.current_view_key()
            || target.as_ref() == Some(&drag.source)
            || self.search.read(cx).value().trim() != ""
        {
            return;
        }
        match self.filter.clone() {
            ViewFilter::List(file_name) => {
                if drag.source.list != file_name
                    || target
                        .as_ref()
                        .is_some_and(|target| target.list != file_name)
                {
                    return;
                }
                let Some(mut list) = self
                    .lists
                    .iter()
                    .find(|list| list.file_name == file_name)
                    .cloned()
                else {
                    return;
                };
                let Some(from) = list.tasks.iter().position(|task| task.id == drag.source.id)
                else {
                    return;
                };
                let to = target
                    .and_then(|target| list.tasks.iter().position(|task| task.id == target.id));
                if move_item_before(&mut list.tasks, from, to) {
                    self.persist_list(list, cx);
                }
            }
            filter => {
                let key = Self::smart_view_key(&filter).expect("smart view");
                let mut ids = self
                    .visible_tasks(cx)
                    .into_iter()
                    .map(|(_, task)| task.id)
                    .collect::<Vec<_>>();
                let previous = self
                    .ordering
                    .views
                    .get(key)
                    .map(|view| view.task_ids.clone())
                    .unwrap_or_default();
                let Some(from) = ids.iter().position(|id| id == &drag.source.id) else {
                    return;
                };
                let to = target.and_then(|target| ids.iter().position(|id| id == &target.id));
                if !move_item_before(&mut ids, from, to) {
                    return;
                }
                for id in previous {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                let mut ordering = self.ordering.clone();
                ordering.views.insert(
                    key.into(),
                    ViewOrdering {
                        manual: true,
                        task_ids: ids,
                    },
                );
                self.persist_ordering(ordering, cx);
            }
        }
    }

    fn reorder_step(&mut self, drag: StepDrag, target: Option<usize>, cx: &mut Context<Self>) {
        if Some(&drag.task) != self.selected.as_ref() || target == Some(drag.index) {
            return;
        }
        self.save_step_title(cx);
        self.editing_step = None;
        self.mutate_task(&drag.task, cx, |task, _| {
            move_item_before(&mut task.steps, drag.index, target);
            None
        });
    }

    fn reset_current_ordering(&mut self, cx: &mut Context<Self>) {
        match self.filter.clone() {
            ViewFilter::List(file_name) => {
                if let Some(mut list) = self
                    .lists
                    .iter()
                    .find(|list| list.file_name == file_name)
                    .cloned()
                {
                    list.tasks.sort_by(compare_tasks);
                    self.persist_list(list, cx);
                }
            }
            filter => {
                let key = Self::smart_view_key(&filter).expect("smart view");
                let mut ordering = self.ordering.clone();
                ordering.views.insert(key.into(), ViewOrdering::default());
                self.persist_ordering(ordering, cx);
            }
        }
    }

    fn nav_item(
        &self,
        filter: ViewFilter,
        label: String,
        icon: IconName,
        count: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self.filter == filter;
        div()
            .id(SharedString::from(format!(
                "nav-{}",
                filter.title(self.lang)
            )))
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .when(active, |this| {
                this.bg(cx.theme().accent)
                    .text_color(cx.theme().accent_foreground)
            })
            .when(!active, |this| {
                this.hover(|style| style.bg(cx.theme().muted))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.save_detail_text(cx);
                this.save_step_title(cx);
                this.filter = filter.clone();
                this.selected = None;
                this.detail_loaded = None;
                cx.notify();
            }))
            .child(Icon::new(icon).size_4())
            .child(div().flex_1().child(label))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(count.to_string()),
            )
    }

    fn task_row(&self, list: String, task: Task, cx: &mut Context<Self>) -> AnyElement {
        let reference = TaskRef {
            list,
            id: task.id.clone(),
        };
        let selected = self.selected.as_ref() == Some(&reference);
        let today = self.today();
        let in_my_day = task.my_day == Some(today);
        let overdue = task.due.is_some_and(|date| date < today && !task.completed);
        let allow_drag = self.search.read(cx).value().trim().is_empty();
        let view_key = self.current_view_key();
        let lang = self.lang;
        let date_format = lang.date_format();
        let show_my_day_badge = in_my_day && !matches!(self.filter, ViewFilter::MyDay);
        let schedule = match (task.due, task.recurrence) {
            (Some(date), Some(recurrence)) => Some(format!(
                "{} · {}",
                date.format(date_format),
                recurrence.label(lang)
            )),
            (Some(date), None) => Some(date.format(date_format).to_string()),
            (None, Some(recurrence)) => Some(recurrence.label(lang)),
            (None, None) => None,
        };
        let steps = if task.steps.is_empty() {
            None
        } else {
            let done = task.steps.iter().filter(|step| step.completed).count();
            Some(lang.tf(
                Key::StepsProgress,
                &[
                    ("done", &done.to_string()),
                    ("total", &task.steps.len().to_string()),
                ],
            ))
        };
        let has_metadata = show_my_day_badge || schedule.is_some() || steps.is_some();

        let drag = TaskDrag {
            source: reference.clone(),
            view_key: view_key.clone(),
            title: task.title.clone(),
        };
        let drop_target = reference.clone();
        let predicate_target = reference.clone();
        let predicate_view = view_key.clone();
        let toggle_reference = reference.clone();
        let star_reference = reference.clone();
        let select_reference = reference.clone();
        let menu_reference = reference.clone();
        let view = cx.entity();
        let list_names = self
            .lists
            .iter()
            .map(|list| (list.file_name.clone(), list.name.clone()))
            .collect::<Vec<_>>();

        div()
            .id(SharedString::from(format!("task-row-{}", reference.id)))
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(selected, |this| this.bg(cx.theme().accent))
            .can_drop(move |payload, _, _| {
                payload.downcast_ref::<TaskDrag>().is_some_and(|drag| {
                    drag.view_key == predicate_view
                        && drag.source.id != predicate_target.id
                        && allow_drag
                })
            })
            .drag_over::<TaskDrag>(|style, _, _, cx| {
                style.border_t_2().border_color(cx.theme().primary)
            })
            .on_drop(cx.listener(move |this, drag: &TaskDrag, _, cx| {
                this.reorder_task(drag.clone(), Some(drop_target.clone()), cx);
            }))
            .child(
                div()
                    .id(SharedString::from(format!("drag-task-{}", task.id)))
                    .cursor_move()
                    .text_color(cx.theme().muted_foreground)
                    .when(allow_drag, |this| {
                        this.on_drag(drag, |drag, _, _, cx| {
                            cx.new(|_| DragPreview(drag.title.clone()))
                        })
                    })
                    .child(Icon::new(IconName::EllipsisVertical).size_4()),
            )
            .child(
                Checkbox::new(SharedString::from(format!("done-{}", task.id)))
                    .checked(task.completed)
                    .on_change(cx.listener(move |this, value, _, cx| {
                        this.toggle_task(toggle_reference.clone(), *value, cx);
                    })),
            )
            .child(
                div()
                    .id(SharedString::from(format!("select-{}", task.id)))
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_task(select_reference.clone(), window, cx);
                    }))
                    .child(
                        div()
                            .text_sm()
                            .when(task.completed, |this| {
                                this.text_color(cx.theme().muted_foreground).line_through()
                            })
                            .child(task.title.clone()),
                    )
                    .when(has_metadata, |this| {
                        this.child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .text_xs()
                                .when(show_my_day_badge, |this| {
                                    this.child(
                                        h_flex()
                                            .items_center()
                                            .gap_1()
                                            .text_color(cx.theme().primary)
                                            .child(Icon::new(IconName::Sun).size_3())
                                            .child(lang.t(Key::ViewMyDay)),
                                    )
                                })
                                .when_some(schedule, |this, schedule| {
                                    this.child(
                                        div()
                                            .when(overdue, |this| {
                                                this.text_color(cx.theme().danger)
                                            })
                                            .when(!overdue, |this| {
                                                this.text_color(cx.theme().muted_foreground)
                                            })
                                            .child(schedule),
                                    )
                                })
                                .when_some(steps, |this, steps| {
                                    this.child(
                                        div().text_color(cx.theme().muted_foreground).child(steps),
                                    )
                                }),
                        )
                    }),
            )
            .child(
                Button::new(SharedString::from(format!("star-{}", task.id)))
                    .ghost()
                    .icon(if task.starred {
                        IconName::StarFill
                    } else {
                        IconName::Star
                    })
                    .when(task.starred, |this| this.text_color(cx.theme().warning))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_star(star_reference.clone(), cx);
                    })),
            )
            .context_menu(move |menu, window, cx| {
                let day_ref = menu_reference.clone();
                let important_ref = menu_reference.clone();
                let complete_ref = menu_reference.clone();
                let delete_ref = menu_reference.clone();
                let completed = task.completed;
                let starred = task.starred;
                let day_view = view.clone();
                let important_view = view.clone();
                let complete_view = view.clone();
                let delete_view = view.clone();
                let due_reference = menu_reference.clone();
                let due_view = view.clone();
                let move_reference = menu_reference.clone();
                let move_view = view.clone();
                let move_lists = list_names.clone();

                let menu = menu
                    .item(
                        PopupMenuItem::new(if in_my_day {
                            lang.t(Key::RemoveMyDay)
                        } else {
                            lang.t(Key::AddMyDay)
                        })
                        .icon(if in_my_day {
                            IconName::Minus
                        } else {
                            IconName::Sun
                        })
                        .on_click(window.listener_for(
                            &day_view,
                            move |this, _, _, cx| {
                                this.toggle_my_day(day_ref.clone(), cx);
                            },
                        )),
                    )
                    .item(
                        PopupMenuItem::new(if starred {
                            lang.t(Key::RemoveImportant)
                        } else {
                            lang.t(Key::MarkImportant)
                        })
                        .icon(if starred {
                            IconName::StarOff
                        } else {
                            IconName::Star
                        })
                        .on_click(window.listener_for(
                            &important_view,
                            move |this, _, _, cx| {
                                this.toggle_star(important_ref.clone(), cx);
                            },
                        )),
                    )
                    .item(
                        PopupMenuItem::new(if completed {
                            lang.t(Key::MarkIncomplete)
                        } else {
                            lang.t(Key::MarkCompleted)
                        })
                        .icon(if completed {
                            IconName::Undo2
                        } else {
                            IconName::CircleCheck
                        })
                        .on_click(window.listener_for(
                            &complete_view,
                            move |this, _, _, cx| {
                                this.toggle_task(complete_ref.clone(), !completed, cx);
                            },
                        )),
                    )
                    .separator();

                let menu = menu.submenu_with_icon(
                    Some(Icon::new(IconName::Calendar)),
                    lang.t(Key::DueMenu),
                    window,
                    cx,
                    move |menu, window, _| {
                        let today_ref = due_reference.clone();
                        let tomorrow_ref = due_reference.clone();
                        let pick_ref = due_reference.clone();
                        let clear_ref = due_reference.clone();
                        let today_view = due_view.clone();
                        let tomorrow_view = due_view.clone();
                        let pick_view = due_view.clone();
                        let clear_view = due_view.clone();
                        let tomorrow = Local::now().date_naive() + ChronoDuration::days(1);
                        menu.item(
                            PopupMenuItem::new(lang.t(Key::Today))
                                .icon(IconName::Calendar)
                                .on_click(window.listener_for(
                                    &today_view,
                                    move |this, _, _, cx| {
                                        this.set_due(
                                            today_ref.clone(),
                                            Some(Local::now().date_naive()),
                                            cx,
                                        );
                                    },
                                )),
                        )
                        .item(
                            PopupMenuItem::new(lang.t(Key::Tomorrow))
                                .icon(IconName::Calendar)
                                .on_click(window.listener_for(
                                    &tomorrow_view,
                                    move |this, _, _, cx| {
                                        this.set_due(tomorrow_ref.clone(), Some(tomorrow), cx);
                                    },
                                )),
                        )
                        .item(
                            PopupMenuItem::new(lang.t(Key::PickDate))
                                .icon(IconName::Calendar)
                                .on_click(window.listener_for(
                                    &pick_view,
                                    move |this, _, window, cx| {
                                        this.open_due_dialog(pick_ref.clone(), window, cx);
                                    },
                                )),
                        )
                        .separator()
                        .item(
                            PopupMenuItem::new(lang.t(Key::RemoveDue))
                                .icon(IconName::Ban)
                                .on_click(window.listener_for(
                                    &clear_view,
                                    move |this, _, _, cx| {
                                        this.set_due(clear_ref.clone(), None, cx);
                                    },
                                )),
                        )
                    },
                );

                let menu = menu.submenu_with_icon(
                    Some(Icon::new(IconName::FolderOpen)),
                    lang.t(Key::MoveTo),
                    window,
                    cx,
                    move |mut menu, window, _| {
                        for (file_name, name) in move_lists.clone() {
                            if file_name == move_reference.list {
                                continue;
                            }
                            let reference = move_reference.clone();
                            menu = menu.item(
                                PopupMenuItem::new(name).icon(IconName::Folder).on_click(
                                    window.listener_for(&move_view, move |this, _, _, cx| {
                                        this.move_task_to_list(
                                            reference.clone(),
                                            file_name.clone(),
                                            cx,
                                        );
                                    }),
                                ),
                            );
                        }
                        menu
                    },
                );

                menu.separator().item(
                    PopupMenuItem::new(lang.t(Key::DeleteTask))
                        .icon(IconName::Delete)
                        .danger()
                        .on_click(window.listener_for(&delete_view, move |this, _, _, cx| {
                            this.delete_task(delete_ref.clone(), cx);
                        })),
                )
            })
            .into_any_element()
    }

    fn details_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        let editing_step = self.editing_step;
        let task = self.selected_task();
        let in_my_day = task
            .as_ref()
            .is_some_and(|task| task.my_day == Some(self.today()));
        let steps = task
            .as_ref()
            .map(|task| task.steps.clone())
            .unwrap_or_default();
        let has_task = task.is_some();
        let task_reference = self.selected.clone();

        v_flex()
            .w(px(350.))
            .h_full()
            .flex_shrink_0()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(
                h_flex()
                    .p_4()
                    .items_center()
                    .justify_between()
                    .child(div().font_semibold().child(lang.t(Key::Details)))
                    .child(
                        Button::new("close-details")
                            .ghost()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_detail_text(cx);
                                this.save_step_title(cx);
                                this.selected = None;
                                this.detail_loaded = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                v_flex()
                    .id("details-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_4()
                    .gap_4()
                    .child(Input::new(&self.detail_title))
                    .child(
                        Button::new("my-day-toggle")
                            .outline()
                            .icon(IconName::Sun)
                            .label(if in_my_day {
                                lang.t(Key::RemoveMyDay)
                            } else {
                                lang.t(Key::AddMyDay)
                            })
                            .selected(in_my_day)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(reference) = this.selected.clone() {
                                    this.toggle_my_day(reference, cx);
                                }
                            })),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(lang.t(Key::DueLabel)),
                            )
                            .child(
                                DatePicker::new(&self.detail_due)
                                    .placeholder(lang.t(Key::SelectDatePlaceholder))
                                    .cleanable(true),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(lang.t(Key::RepetitionLabel)),
                            )
                            .child(Select::new(&self.recurrence)),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(lang.t(Key::StepsLabel)),
                            )
                            .children(steps.iter().enumerate().map(|(index, step)| {
                                let drag = StepDrag {
                                    task: task_reference.clone().expect("selected task"),
                                    index,
                                    title: step.title.clone(),
                                };
                                let step_task = task_reference.clone().expect("selected task");
                                h_flex()
                                    .id(("step-row", index))
                                    .gap_2()
                                    .items_center()
                                    .can_drop(move |payload, _, _| {
                                        payload.downcast_ref::<StepDrag>().is_some_and(|drag| {
                                            drag.task == step_task && drag.index != index
                                        })
                                    })
                                    .drag_over::<StepDrag>(|style, _, _, cx| {
                                        style.border_t_2().border_color(cx.theme().primary)
                                    })
                                    .on_drop(cx.listener(move |this, drag: &StepDrag, _, cx| {
                                        this.reorder_step(drag.clone(), Some(index), cx);
                                    }))
                                    .child(
                                        div()
                                            .id(("drag-step", index))
                                            .cursor_move()
                                            .text_color(cx.theme().muted_foreground)
                                            .on_drag(drag, |drag, _, _, cx| {
                                                cx.new(|_| DragPreview(drag.title.clone()))
                                            })
                                            .child(Icon::new(IconName::EllipsisVertical).size_4()),
                                    )
                                    .child(
                                        Checkbox::new(("step", index))
                                            .checked(step.completed)
                                            .on_change(cx.listener(move |this, value, _, cx| {
                                                this.toggle_step(index, *value, cx);
                                            })),
                                    )
                                    .child(if editing_step == Some(index) {
                                        div()
                                            .flex_1()
                                            .child(Input::new(&self.detail_step))
                                            .into_any_element()
                                    } else {
                                        let edit_title = step.title.clone();
                                        div()
                                            .id(("edit-step", index))
                                            .flex_1()
                                            .text_sm()
                                            .cursor_pointer()
                                            .when(step.completed, |this| {
                                                this.text_color(cx.theme().muted_foreground)
                                                    .line_through()
                                            })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.begin_edit_step(
                                                    index,
                                                    edit_title.clone(),
                                                    window,
                                                    cx,
                                                );
                                            }))
                                            .child(step.title.clone())
                                            .into_any_element()
                                    })
                                    .child(
                                        Button::new(("delete-step", index))
                                            .ghost()
                                            .icon(IconName::Close)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.delete_step(index, cx);
                                            })),
                                    )
                                    .into_any_element()
                            }))
                            .when(!steps.is_empty(), |this| {
                                let drop_task = task_reference.clone();
                                this.child(
                                    div()
                                        .id("steps-drop-end")
                                        .h(px(36.))
                                        .w_full()
                                        .rounded_md()
                                        .can_drop(move |payload, _, _| {
                                            payload.downcast_ref::<StepDrag>().is_some_and(|drag| {
                                                drop_task.as_ref() == Some(&drag.task)
                                            })
                                        })
                                        .drag_over::<StepDrag>(|style, _, _, cx| {
                                            style.bg(cx.theme().accent)
                                        })
                                        .on_drop(cx.listener(|this, drag: &StepDrag, _, cx| {
                                            this.reorder_step(drag.clone(), None, cx);
                                        })),
                                )
                            })
                            .child(Input::new(&self.new_step)),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(lang.t(Key::NotesLabel)),
                            )
                            .child(Textarea::new(&self.detail_notes).h(px(140.))),
                    )
                    .child(
                        Button::new("delete-task")
                            .outline()
                            .icon(IconName::Delete)
                            .label(lang.t(Key::DeleteTask))
                            .disabled(!has_task)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(reference) = this.selected.clone() {
                                    this.delete_task(reference, cx);
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .p_3()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(lang.t(Key::DetailsHint)),
            )
            .when(!has_task, |this| this.invisible())
            .into_any_element()
    }
}

impl Render for OpenToDoApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let today = self.today();
        let my_day_count = self
            .lists
            .iter()
            .flat_map(|list| &list.tasks)
            .filter(|task| !task.completed && task.my_day == Some(today))
            .count();
        let important_count = self
            .lists
            .iter()
            .flat_map(|list| &list.tasks)
            .filter(|task| !task.completed && task.starred)
            .count();
        let planned_count = self
            .lists
            .iter()
            .flat_map(|list| &list.tasks)
            .filter(|task| !task.completed && task.due.is_some())
            .count();
        let all_count = self
            .lists
            .iter()
            .flat_map(|list| &list.tasks)
            .filter(|task| !task.completed)
            .count();
        let tasks = self.visible_tasks(cx);
        let open = tasks.iter().filter(|(_, task)| !task.completed).count();
        let completed = tasks.iter().filter(|(_, task)| task.completed).count();
        let selected = self.selected.is_some();
        let storage_root = self.storage.root().display().to_string();
        let status = self.status.clone();
        let lists = self.lists.clone();
        let filter = self.filter.clone();
        let allow_drag = self.search.read(cx).value().trim().is_empty() && !tasks.is_empty();

        h_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                v_flex()
                    .w(px(255.))
                    .h_full()
                    .flex_shrink_0()
                    .bg(cx.theme().sidebar)
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .p_4()
                            .gap_3()
                            .items_center()
                            .child(
                                div()
                                    .size_8()
                                    .rounded_lg()
                                    .bg(rgb(0x1976d2))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(white())
                                    .child(Icon::new(IconName::Check).size_5()),
                            )
                            .child(div().text_lg().font_bold().child("Open To Do")),
                    )
                    .child(
                        div().px_3().pb_3().child(
                            Input::new(&self.search)
                                .prefix(Icon::new(IconName::Search).size_4())
                                .cleanable(true),
                        ),
                    )
                    .child(
                        v_flex()
                            .id("navigation-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .px_2()
                            .gap_1()
                            .child(self.nav_item(
                                ViewFilter::MyDay,
                                lang.t(Key::ViewMyDay).to_owned(),
                                IconName::Sun,
                                my_day_count,
                                cx,
                            ))
                            .child(self.nav_item(
                                ViewFilter::Important,
                                lang.t(Key::ViewImportant).to_owned(),
                                IconName::Star,
                                important_count,
                                cx,
                            ))
                            .child(self.nav_item(
                                ViewFilter::Planned,
                                lang.t(Key::ViewPlanned).to_owned(),
                                IconName::Calendar,
                                planned_count,
                                cx,
                            ))
                            .child(self.nav_item(
                                ViewFilter::All,
                                lang.t(Key::NavAll).to_owned(),
                                IconName::Inbox,
                                all_count,
                                cx,
                            ))
                            .child(
                                div()
                                    .px_3()
                                    .pt_5()
                                    .pb_2()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(lang.t(Key::MyLists)),
                            )
                            .children(lists.iter().map(|list| {
                                let count =
                                    list.tasks.iter().filter(|task| !task.completed).count();
                                self.nav_item(
                                    ViewFilter::List(list.file_name.clone()),
                                    list.name.clone(),
                                    IconName::FileText,
                                    count,
                                    cx,
                                )
                            })),
                    )
                    .child(
                        h_flex()
                            .p_3()
                            .gap_2()
                            .child(div().flex_1().child(Input::new(&self.new_list)))
                            .child(
                                Button::new("create-list")
                                    .primary()
                                    .icon(IconName::Plus)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.create_list(window, cx)
                                    })),
                            ),
                    )
                    .child(
                        div().px_3().pb_3().child(
                            Button::new("open-settings")
                                .ghost()
                                .icon(IconName::Settings)
                                .label(lang.t(Key::Settings))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_settings_dialog(window, cx)
                                })),
                        ),
                    ),
            )
            .child(
                v_flex()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .px_6()
                            .py_5()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .text_2xl()
                                    .font_bold()
                                    .child(filter.title(lang)),
                            )
                            .child(
                                Button::new("reset-order")
                                    .ghost()
                                    .icon(IconName::SortAscending)
                                    .label(lang.t(Key::AutoOrder))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.reset_current_ordering(cx)
                                    })),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(
                                        lang.tf(Key::Remaining, &[("count", &open.to_string())]),
                                    ),
                            )
                            .when(
                                matches!(
                                    &filter,
                                    ViewFilter::List(file_name)
                                        if file_name != DEFAULT_LIST_FILE_NAME
                                ),
                                |this| {
                                    this.child(
                                        Button::new("delete-list")
                                            .ghost()
                                            .icon(IconName::Delete)
                                            .label(lang.t(Key::DeleteList))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.request_delete_current_list(window, cx)
                                            })),
                                    )
                                },
                            ),
                    )
                    .child(
                        div().px_6().pb_4().child(
                            h_flex()
                                .gap_2()
                                .child(div().flex_1().child(Input::new(&self.quick_add)))
                                .child(
                                    Button::new("add-task")
                                        .primary()
                                        .icon(IconName::Plus)
                                        .label(lang.t(Key::Add))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.add_task(window, cx)
                                        })),
                                ),
                        ),
                    )
                    .child(
                        v_flex()
                            .id("tasks-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .when(tasks.is_empty(), |this| {
                                this.child(
                                    v_flex()
                                        .flex_1()
                                        .items_center()
                                        .justify_center()
                                        .gap_2()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(Icon::new(IconName::Check).size_8())
                                        .child(lang.t(Key::NoTasks)),
                                )
                            })
                            .children(
                                tasks
                                    .iter()
                                    .filter(|(_, task)| !task.completed)
                                    .cloned()
                                    .map(|(list, task)| self.task_row(list, task, cx)),
                            )
                            .when(self.show_completed && completed > 0, |this| {
                                this.child(
                                    div()
                                        .p_4()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(lang.tf(
                                            Key::CompletedHeading,
                                            &[("count", &completed.to_string())],
                                        )),
                                )
                                .children(
                                    tasks
                                        .iter()
                                        .filter(|(_, task)| task.completed)
                                        .cloned()
                                        .map(|(list, task)| self.task_row(list, task, cx)),
                                )
                            })
                            .when(allow_drag, |this| {
                                this.child(
                                    div()
                                        .id("tasks-drop-end")
                                        .h(px(20.))
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .on_drop(cx.listener(|this, drag: &TaskDrag, _, cx| {
                                            this.reorder_task(drag.clone(), None, cx);
                                        })),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .p_3()
                            .px_6()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .justify_between()
                            .items_center()
                            .child(
                                Button::new("toggle-completed")
                                    .ghost()
                                    .label(if self.show_completed {
                                        lang.tf(
                                            Key::HideCompleted,
                                            &[("count", &completed.to_string())],
                                        )
                                    } else {
                                        lang.tf(
                                            Key::ShowCompleted,
                                            &[("count", &completed.to_string())],
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_completed = !this.show_completed;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                v_flex()
                                    .items_end()
                                    .child(div().text_xs().child(status))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(storage_root),
                                    ),
                            ),
                    ),
            )
            .when(selected, |this| this.child(self.details_panel(cx)))
            .into_any_element()
    }
}

#[cfg(windows)]
fn native_hwnd(window: &Window) -> Option<isize> {
    let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?;
    let raw_window_handle::RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get())
}

#[cfg(not(windows))]
fn native_hwnd(_: &Window) -> Option<isize> {
    None
}

fn compare_tasks(left: &Task, right: &Task) -> CmpOrdering {
    left.completed
        .cmp(&right.completed)
        .then_with(|| left.due.cmp(&right.due))
        .then_with(|| right.starred.cmp(&left.starred))
        .then_with(|| left.title.to_lowercase().cmp(&right.title.to_lowercase()))
}

fn rank_of(ids: &[String], id: &str) -> usize {
    ids.iter()
        .position(|candidate| candidate == id)
        .unwrap_or(usize::MAX)
}

fn naive_to_picker(date: Option<NaiveDate>) -> PickerDate {
    PickerDate::Single(date.map(|date| {
        date.format("%Y-%m-%d")
            .to_string()
            .parse()
            .expect("NaiveDate produce sempre una data ISO valida")
    }))
}

fn picker_to_naive(date: PickerDate) -> Option<NaiveDate> {
    match date {
        PickerDate::Single(date) => {
            date.and_then(|date| NaiveDate::parse_from_str(&date.to_string(), "%Y-%m-%d").ok())
        }
        PickerDate::Range(_, _) => None,
    }
}
