#![recursion_limit = "512"]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod ui;

use gpui_kit::*;
use open_to_do::i18n::{self, Key, Lang, trf};
use ui::OpenToDoApp;

fn main() {
    i18n::set_language(Lang::detect());
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--mcp") {
        if let Err(error) = open_to_do::mcp::run_from_args(&args) {
            eprintln!(
                "{}",
                trf(Key::McpServerError, &[("error", &format!("{error:#}"))])
            );
            std::process::exit(1);
        }
        return;
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(800.)), cx)),
                app_id: Some("dev.opentodo.OpenToDo".into()),
                titlebar: Some(TitlebarOptions {
                    title: Some("Open To Do".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| OpenToDoApp::new(window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
