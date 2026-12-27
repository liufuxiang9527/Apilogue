mod app;
mod icons;
mod screens;
mod script_snippets;
mod theme;
mod ui;

use app::ApilogueApp;
use gpui_kit::*;

fn main() {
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
