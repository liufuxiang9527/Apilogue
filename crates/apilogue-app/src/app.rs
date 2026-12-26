//! Application state + shared chrome (titlebar, status bar, overlay host).

use crate::icons::{icon, Ic};
use crate::screens;
use crate::theme::{tokens, ThemeMode, Tokens};
use crate::ui::*;
use apilogue_core::Method;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MainScreen {
    Workspace,
    Environment,
    Runner,
    Import,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsTab {
    WebDav,
    Appearance,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Main(MainScreen),
    Settings(SettingsTab),
}

/// State of the response viewer in the workspace screen.
pub enum ResponseState {
    /// Initial design mock shown before the first real request is sent.
    Sample,
    Loading,
    Success(apilogue_http::HttpResponseData),
    Error(String),
}

pub struct ApilogueApp {
    pub view: View,
    pub theme: ThemeMode,
    pub show_update: bool,
    /// Editable request URL (defaults to `{{base_url}}/{{api_version}}/users`).
    pub url_input: Entity<InputState>,
    /// Request method, cycled by clicking the method selector.
    pub method: Method,
    pub response: ResponseState,
    /// Warnings from the last request preparation (undefined variables etc).
    pub warnings: Vec<String>,
    _subscriptions: Vec<Subscription>,
}

impl ApilogueApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Optional developer switches for previewing a specific screen while the
        // prototype is still static (ignored when unset).
        let start = std::env::var("APILOGUE_START").unwrap_or_default();
        let view = match start.as_str() {
            "env" => View::Main(MainScreen::Environment),
            "runner" => View::Main(MainScreen::Runner),
            "import" => View::Main(MainScreen::Import),
            "webdav" => View::Settings(SettingsTab::WebDav),
            "appearance" => View::Settings(SettingsTab::Appearance),
            _ => View::Main(MainScreen::Workspace),
        };
        let theme = if std::env::var("APILOGUE_THEME").map(|v| v == "light").unwrap_or(false) {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        let default_url = apilogue_core::default_request().url;
        let url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(default_url)
                .placeholder("输入请求 URL，例如 https://api.example.com/v1/users")
        });
        let enter_sub = cx.subscribe_in(
            &url_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                if matches!(
                    event,
                    InputEvent::PressEnter {
                        secondary: false,
                        shift: false
                    }
                ) {
                    this.send_request(cx);
                }
            },
        );
        Self {
            view,
            theme,
            show_update: start == "update",
            url_input,
            method: Method::Post,
            response: ResponseState::Sample,
            warnings: Vec::new(),
            _subscriptions: vec![enter_sub],
        }
    }

    /// Prepare and execute the current request on GPUI's background executor.
    pub fn send_request(&mut self, cx: &mut Context<Self>) {
        if matches!(self.response, ResponseState::Loading) {
            return;
        }
        let mut spec = apilogue_core::default_request();
        spec.method = self.method;
        spec.url = self.url_input.read(cx).value().to_string();

        let mut vars = apilogue_core::default_variables();
        // Developer/demo override, e.g. point {{base_url}} at a local test server.
        if let Ok(base) = std::env::var("APILOGUE_BASE_URL") {
            let base = base.trim();
            if !base.is_empty() {
                vars.insert("base_url".to_string(), base.to_string());
            }
        }

        match apilogue_core::prepare(&spec, &vars) {
            Ok((prepared, warnings)) => {
                self.warnings = warnings;
                self.response = ResponseState::Loading;
                cx.notify();

                let background = cx.background_spawn(async move { apilogue_http::send(&prepared) });
                cx.spawn(async move |this, cx| {
                    let result = background.await;
                    let _ = this.update(cx, |this, cx| {
                        this.response = match result {
                            Ok(data) => ResponseState::Success(data),
                            Err(err) => ResponseState::Error(err.to_string()),
                        };
                        cx.notify();
                    });
                })
                .detach();
            }
            Err(err) => {
                self.warnings.clear();
                self.response = ResponseState::Error(err.to_string());
                cx.notify();
            }
        }
    }

    pub fn t(&self) -> Tokens {
        tokens(self.theme)
    }

    pub fn go(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    pub fn set_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.theme = mode;
        cx.notify();
    }

    pub fn is_settings(&self) -> bool {
        matches!(self.view, View::Settings(_))
    }

    /* ----------------------------- titlebar ----------------------------- */

    fn titlebar(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let t = *t;
        let left = row()
            .flex_1()
            .min_w_0()
            .gap(px(10.))
            .child(
                row()
                    .id("tb-logo")
                    .gap(px(7.))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go(View::Main(MainScreen::Workspace), cx)
                    }))
                    .child(icon_box(Ic::LogoA, t.on_accent, 16., 26., 8., t.accent))
                    .child(bold("Apilogue", 14., t.text)),
            )
            .child(vline(&t, 16.))
            .child(
                row()
                    .h(px(26.))
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .child(normal("个人工作区", 12., t.text_2))
                    .child(icon(Ic::ChevDown, t.text_muted, 11.)),
            );

        let search = row()
            .w(px(430.))
            .h(px(28.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(t.line)
            .bg(t.input)
            .child(icon(Ic::Search, t.text_faint, 13.))
            .child(normal("搜索集合、请求或命令…", 12., t.text_faint))
            .child(div().flex_1())
            .child(kbd(&t, "Ctrl"))
            .child(kbd(&t, "K"));

        let settings_active = self.is_settings();
        let mut right = row().flex_1().justify_end().h_full().gap(px(6.));
        right = right
            .child(
                row()
                    .gap(px(6.))
                    .px(px(6.))
                    .child(dot(7., t.ok))
                    .child(normal("已同步 · 14:32", 11.5, t.text_muted)),
            )
            .child(
                row()
                    .gap(px(5.))
                    .h(px(28.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .child(icon(Ic::Globe, t.text_muted, 13.))
                    .child(normal("简体中文", 12., t.text_muted)),
            )
            .child(
                div()
                    .id("tb-settings")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go(View::Settings(SettingsTab::WebDav), cx)
                    }))
                    .child(icon_btn(
                        Ic::Settings,
                        if settings_active { t.accent_text } else { t.text_muted },
                        15.,
                        28.,
                        t.panel_2,
                    )),
            );

        // window controls
        let win_btn = |ic: Ic, danger: bool| {
            div()
                .w(px(44.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| {
                    if danger {
                        s.bg(rgb(0xe5484d)).text_color(rgb(0xffffff))
                    } else {
                        s.bg(t.panel_2)
                    }
                })
                .child(icon(ic, if danger { t.text_muted } else { t.text_muted }, 12.))
        };
        right = right
            .child(
                div().h_full().flex().items_center().ml(px(4.)).child(
                    div()
                        .flex()
                        .h_full()
                        .child(win_btn(Ic::Min, false))
                        .child(win_btn(Ic::Max, false))
                        .child(win_btn(Ic::Close, true)),
                ),
            );

        div()
            .flex_none()
            .h(px(44.))
            .w_full()
            .flex()
            .items_center()
            .bg(t.chrome)
            .border_b_1()
            .border_color(t.line)
            .pl(px(14.))
            .child(left)
            .child(search)
            .child(right)
            .into_any_element()
    }

    /* ----------------------------- status bar ----------------------------- */

    fn status_item(&self, ic: Option<Ic>, label: impl Into<SharedString>, color: Rgba) -> AnyElement {
        let mut el = row().gap(px(5.));
        if let Some(ic) = ic {
            el = el.child(icon(ic, color, 11.));
        }
        el.child(txt(label, 11., color, FontWeight::NORMAL)).into_any_element()
    }

    fn statusbar(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let t = *t;
        let faint = t.text_faint;
        let muted = t.text_muted;

        let mut left = row().gap(px(7.));
        match self.view {
            View::Main(MainScreen::Runner) => {
                left = left
                    .child(icon(Ic::Play, muted, 11.))
                    .child(normal("运行中 · 迭代 3 / 5", 11., muted));
            }
            View::Main(MainScreen::Import) => {
                left = left
                    .child(icon(Ic::Shield, faint, 11.))
                    .child(normal("离线优先 · 数据仅存本地", 11., faint));
            }
            _ => {
                left = left
                    .child(icon(Ic::Shield, faint, 11.))
                    .child(normal("离线优先 · 数据仅存本地", 11., faint));
            }
        }

        let mut right = row().gap(px(14.));
        match self.view {
            View::Main(MainScreen::Workspace) | View::Main(MainScreen::Environment) => {
                right = right
                    .child(self.status_item(Some(Ic::Braces), "UTF-8 · JSON", faint))
                    .child(
                        row()
                            .gap(px(5.))
                            .child(dot(6., t.ok))
                            .child(normal("WebDAV 已同步", 11., faint)),
                    );
            }
            View::Main(MainScreen::Runner) => {
                right = right
                    .child(self.status_item(Some(Ic::Globe), "简体中文", faint))
                    .child(
                        row()
                            .gap(px(5.))
                            .child(dot(6., t.ok))
                            .child(normal("WebDAV 已同步", 11., faint)),
                    );
            }
            View::Main(MainScreen::Import) | View::Settings(SettingsTab::WebDav) => {
                right = right
                    .child(self.status_item(Some(Ic::Globe), "简体中文", faint))
                    .child(
                        row()
                            .gap(px(5.))
                            .child(dot(6., t.ok))
                            .child(normal("WebDAV 已同步", 11., faint)),
                    );
            }
            View::Settings(SettingsTab::Appearance) => {
                right = right
                    .child(self.status_item(
                        Some(Ic::Sun),
                        format!("主题：{}", self.theme.name()),
                        faint,
                    ))
                    .child(
                        row()
                            .gap(px(5.))
                            .child(dot(6., t.ok))
                            .child(normal("WebDAV 已同步", 11., faint)),
                    );
            }
        }

        let version = div()
            .id("status-version")
            .cursor_pointer()
            .rounded(px(4.))
            .px(px(4.))
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_update = true;
                cx.notify();
            }))
            .child(normal("v0.6.2", 11., faint));

        div()
            .flex_none()
            .h(px(26.))
            .w_full()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(14.))
            .bg(t.chrome)
            .border_t_1()
            .border_color(t.line)
            .child(left)
            .child(div().flex_1())
            .child(right)
            .child(version)
            .into_any_element()
    }

    /* ----------------------------- content ----------------------------- */

    fn content(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let t = *t;
        match self.view {
            View::Main(MainScreen::Workspace) => screens::workspace::render(self, &t, cx),
            View::Main(MainScreen::Environment) => screens::environment::render(self, &t, cx),
            View::Main(MainScreen::Runner) => screens::runner::render(self, &t, cx),
            View::Main(MainScreen::Import) => screens::import::render(self, &t, cx),
            View::Settings(SettingsTab::WebDav) => screens::webdav::render(self, &t, cx),
            View::Settings(SettingsTab::Appearance) => screens::appearance::render(self, &t, cx),
        }
    }
}

impl Render for ApilogueApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.t();
        let content = self.content(&t, cx);
        let titlebar = self.titlebar(&t, cx);
        let statusbar = self.statusbar(&t, cx);
        let update = if self.show_update {
            Some(screens::update::render(&t, cx))
        } else {
            None
        };

        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(t.bg)
            .text_color(t.text)
            .font_family(UI_FONT)
            .child(titlebar)
            .child(div().flex_1().min_h_0().w_full().flex().flex_col().child(content))
            .child(statusbar);

        if let Some(update) = update {
            root = root.child(update);
        }
        root
    }
}
