mod app;
mod diag_log;
mod docs;
mod docs_site;
mod fonts;
mod graphql_ws;
mod grpc;
mod i18n;
mod icons;
mod import_backup;
mod launch;
mod messaging;
mod oauth_flow;
mod scale;
mod screens;
mod script_snippets;
mod shortcuts;
mod sse;
mod theme;
mod tray;
mod ui;
mod window_state;
mod ws;

use app::ApilogueApp;
use gpui_kit::*;

fn install_crash_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let data_dir = apilogue_storage::default_data_dir();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_string());
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let timestamp_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let _ = apilogue_storage::write_crash_report(
            &data_dir,
            &message,
            &location,
            &backtrace,
            timestamp_ms,
        );
        default_hook(info);
    }));
}

fn main() {
    install_crash_hook();
    // UX-19: command-line file / cURL requests (also used by "open with" file
    // associations and by a second instance forwarding to the running one).
    let launch_args: Vec<String> = std::env::args().skip(1).collect();
    let launch_request = launch::parse_launch_args(&launch_args);
    // UX-09: read the saved window placement before opening the window. The
    // data directory resolution matches `ApilogueApp::new`.
    let (startup_data_dir, _) = apilogue_storage::default_data_dir_with_mode();
    // UX-19 single instance: when another process already owns the data-dir
    // write lock, hand the request over and focus its window, then exit.
    let preacquired_lock = match apilogue_storage::InstanceLock::acquire(&startup_data_dir) {
        Ok(lock) => Some(lock),
        Err(apilogue_storage::LockError::Locked { info }) => {
            if let Some(request) = &launch_request {
                let _ = launch::write_forward_request(&startup_data_dir, request);
            }
            if let Some(holder) = info {
                launch::focus_existing_window(holder.pid);
            }
            return;
        }
        Err(apilogue_storage::LockError::Io(_)) => None,
    };
    let saved_window = apilogue_storage::load_layout(&startup_data_dir).and_then(|l| l.window);
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            // REQ-27: add Ctrl+Shift+Z as an alternate redo binding for text
            // editors (Ctrl+Y is already bound; macOS uses Cmd+Shift+Z).
            #[cfg(not(target_os = "macos"))]
            cx.bind_keys([gpui_kit::KeyBinding::new(
                "ctrl-shift-z",
                gpui_kit::component::input::Redo,
                Some("Input"),
            )]);
            // UX-21: native application menu bar (macOS) / menu definitions.
            shortcuts::register_global_menu_handlers(cx);
            cx.set_menus(shortcuts::menus());
            let displays: Vec<(f32, f32, f32, f32)> = cx
                .displays()
                .iter()
                .map(|display| {
                    let b = display.visible_bounds();
                    (
                        f32::from(b.origin.x),
                        f32::from(b.origin.y),
                        f32::from(b.size.width),
                        f32::from(b.size.height),
                    )
                })
                .collect();
            let placement =
                window_state::resolve_window_placement(saved_window.as_ref(), &displays);
            let window_bounds = window_state::window_bounds_for_restore(&placement);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(window_bounds),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Apilogue".into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    window_min_size: Some(window_state::window_min_size()),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(move |cx| {
                        ApilogueApp::new(window, cx, launch_request, preacquired_lock)
                    })
                },
            )
            .detach_and_log_err(cx);
        });
}
