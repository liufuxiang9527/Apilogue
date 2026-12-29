mod app;
mod docs;
mod icons;
mod scale;
mod screens;
mod script_snippets;
mod theme;
mod ui;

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
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            let bounds = Bounds::new(point(px(24.), px(24.)), size(px(1568.), px(968.)));
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Apilogue".into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    window_min_size: Some(size(px(1360.), px(860.))),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| ApilogueApp::new(window, cx)),
            )
            .detach_and_log_err(cx);
        });
}
