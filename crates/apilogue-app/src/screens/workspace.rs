//! 01 · 请求工作区（深色主界面）

use crate::app::{ApilogueApp, MainScreen, ResponseState, SettingsTab, View};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::{human_size, Method as CoreMethod};
use apilogue_http::HttpResponseData;
use gpui_kit::component::input::Input;
use gpui_kit::*;

const LINE_H: f32 = 23.5;
const MAX_BODY_CHARS: usize = 200_000;
const MAX_RENDER_LINES: usize = 400;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .child(tabstrip(&t, cx))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .flex()
                .flex_row()
                .child(sidebar(&t, cx))
                .child(main_panels(app, &t, cx)),
        )
        .into_any_element()
}

/* ----------------------------- tab strip ----------------------------- */

fn tabstrip(t: &Tokens, _cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    row()
        .flex_none()
        .h(px(40.))
        .w_full()
        .bg(t.panel)
        .border_b_1()
        .border_color(t.line)
        .pl(px(10.))
        .child(tab(&t, Method::Post, "创建用户", true, true))
        .child(tab(&t, Method::Get, "获取用户列表", false, false))
        .child(tab(&t, Method::Get, "获取用户详情", false, false))
        .child(tab(&t, Method::Ws, "实时通知", false, false))
        .child(
            div()
                .w(px(36.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(t.text_muted)
                .hover(move |s| s.text_color(t.text))
                .child(icon(Ic::Plus, t.text_muted, 13.)),
        )
        .child(div().flex_1())
        .child(
            div().pr(px(12.)).child(
                row()
                    .h(px(28.))
                    .px(px(9.))
                    .gap(px(7.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .child(dot(7., t.accent))
                    .child(normal("环境", 12., t.text_muted))
                    .child(semibold("开发环境", 12., t.text))
                    .child(icon(Ic::ChevDown, t.text_muted, 10.)),
            ),
        )
        .into_any_element()
}

fn tab(t: &Tokens, m: Method, name: &'static str, active: bool, first: bool) -> AnyElement {
    let mut el = row()
        .relative()
        .h_full()
        .pl(px(14.))
        .pr(px(10.))
        .gap(px(8.))
        .border_r_1()
        .border_color(t.line)
        .cursor_pointer();
    if first {
        el = el.border_l_1().border_color(t.line);
    }
    if active {
        el = el
            .bg(t.bg)
            .child(method_tag(t, m, 17., 34., 9.))
            .child(semibold(name, 12.5, t.text))
            .child(icon(Ic::Close, t.text_muted, 10.))
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .right(px(0.))
                    .bottom(px(0.))
                    .h(px(2.))
                    .bg(t.accent),
            );
    } else {
        el = el
            .child(method_tag(t, m, 17., 34., 9.))
            .child(normal(name, 12.5, t.text_muted))
            .child(icon(Ic::Close, t.text_faint, 10.));
    }
    el.into_any_element()
}

/* ----------------------------- sidebar ----------------------------- */

fn sidebar(t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let seg_btn = |ic: Ic, label: &'static str, active: bool| -> Div {
        let b = row()
            .flex_1()
            .h_full()
            .justify_center()
            .gap(px(5.))
            .rounded(px(6.))
            .cursor_pointer();
        if active {
            b.bg(t.panel_2)
                .border_1()
                .border_color(t.line)
                .child(icon(ic, t.text, 13.))
                .child(semibold(label, 12., t.text))
        } else {
            b.hover(move |s| s.bg(t.panel))
                .child(icon(ic, t.text_muted, 13.))
                .child(normal(label, 12., t.text_muted))
        }
    };

    let seg = row()
        .mt(px(12.))
        .mx(px(12.))
        .mb(px(6.))
        .p(px(3.))
        .gap(px(2.))
        .h(px(32.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .rounded(px(9.))
        .child(seg_btn(Ic::Layers, "集合", true))
        .child(
            seg_btn(Ic::Globe, "环境", false)
                .id("seg-env")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Main(MainScreen::Environment), cx)
                })),
        )
        .child(seg_btn(Ic::History, "历史", false));

    let head = row()
        .justify_between()
        .pt(px(10.))
        .pb(px(6.))
        .pl(px(16.))
        .pr(px(12.))
        .child(
            row()
                .gap(px(6.))
                .child(normal("集合", 11., t.text_faint))
                .child(txt("5", 11., t.text_muted, FontWeight::SEMIBOLD)),
        )
        .child(
            row()
                .child(icon_btn(Ic::Folder, t.text_muted, 13., 24., t.panel_2))
                .child(
                    div().id("col-plus").on_click(cx.listener(|this, _, _, cx| {
                        this.go(View::Main(MainScreen::Import), cx)
                    })).child(icon_btn(Ic::Plus, t.text_muted, 13., 24., t.panel_2)),
                ),
        );

    let tree = col()
        .flex_1()
        .min_h(px(0.))
        .px(px(8.))
        .overflow_hidden()
        .child(group_row(&t, Ic::ChevDown, t.accent_text, "用户服务", "4"))
        .child(leaf_row(&t, Method::Get, "获取用户列表", false))
        .child(leaf_row(&t, Method::Get, "获取用户详情", false))
        .child(leaf_row(&t, Method::Post, "创建用户", true))
        .child(leaf_row(&t, Method::Del, "删除用户", false))
        .child(spacer(0., 6.))
        .child(group_row(&t, Ic::ChevDown, t.m_put, "订单服务", "3"))
        .child(leaf_row(&t, Method::Post, "创建订单", false))
        .child(leaf_row(&t, Method::Get, "订单详情", false))
        .child(leaf_row(&t, Method::Del, "取消订单", false))
        .child(spacer(0., 6.))
        .child(group_row(&t, Ic::ChevDown, t.m_post, "认证接口", "2"))
        .child(leaf_row(&t, Method::Post, "登录", false))
        .child(leaf_row(&t, Method::Post, "刷新 Token", false))
        .child(spacer(0., 6.))
        .child(group_row(&t, Ic::ChevRight, t.m_ws, "WebSocket", "2"))
        .child(spacer(0., 6.))
        .child(group_row(&t, Ic::ChevRight, t.m_patch, "文件上传", "2"));

    let footer = row()
        .flex_none()
        .id("side-webdav")
        .border_t_1()
        .border_color(t.line)
        .px(px(12.))
        .pt(px(10.))
        .pb(px(11.))
        .gap(px(10.))
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel))
        .on_click(cx.listener(|this, _, _, cx| {
            this.go(View::Settings(SettingsTab::WebDav), cx)
        }))
        .child(
            div()
                .flex_none()
                .size(px(32.))
                .rounded(px(9.))
                .bg(t.accent_soft)
                .border_1()
                .border_color(t.accent_line)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Cloud, t.accent_text, 16.)),
        )
        .child(
            col()
                .gap(px(2.))
                .child(semibold("WebDAV 已同步", 12., t.text))
                .child(normal("坚果云 · 2 分钟前", 11., t.text_faint)),
        )
        .child(div().flex_1())
        .child(icon_btn(Ic::Refresh, t.text_muted, 13., 24., t.panel_2));

    col()
        .flex_none()
        .w(px(286.))
        .min_h(px(0.))
        .bg(t.sidebar)
        .border_r_1()
        .border_color(t.line)
        .child(seg)
        .child(head)
        .child(tree)
        .child(footer)
        .into_any_element()
}

fn count_badge(t: &Tokens, label: &str) -> Div {
    row()
        .flex_none()
        .h(px(17.))
        .px(px(6.))
        .rounded(px(9.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(mono(label, 10., t.text_faint, FontWeight::SEMIBOLD))
}

fn group_row(t: &Tokens, chev: Ic, folder: Rgba, name: &'static str, count: &'static str) -> Div {
    row()
        .h(px(30.))
        .px(px(7.))
        .gap(px(6.))
        .rounded(px(7.))
        .child(icon(chev, t.text_faint, 11.))
        .child(icon(Ic::Folder, folder, 13.))
        .child(semibold(name, 12.5, t.text))
        .child(div().flex_1())
        .child(count_badge(t, count))
}

fn leaf_row(t: &Tokens, m: Method, name: &'static str, active: bool) -> Div {
    let r = row()
        .relative()
        .h(px(30.))
        .pl(px(27.))
        .pr(px(7.))
        .gap(px(6.))
        .rounded(px(7.));
    if active {
        r.bg(t.sel)
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(7.))
                    .w(px(2.))
                    .h(px(16.))
                    .rounded(px(1.))
                    .bg(t.accent),
            )
            .child(method_tag(t, m, 17., 34., 9.))
            .child(semibold(name, 12.5, t.text))
    } else {
        r.child(method_tag(t, m, 17., 34., 9.))
            .child(normal(name, 12.5, t.text_2))
    }
}

/* ----------------------------- main ----------------------------- */

fn main_panels(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .child(request_panel(app, &t, cx))
        .child(response_panel(app, &t, cx))
        .into_any_element()
}

fn crumbs(app: &ApilogueApp, t: &Tokens) -> Div {
    let mut el = row()
        .gap(px(6.))
        .mb(px(9.))
        .child(txt("用户服务", 11.5, t.text_2, FontWeight::MEDIUM))
        .child(normal("/", 11.5, t.text_faint))
        .child(normal("用户", 11.5, t.text_faint))
        .child(normal("/", 11.5, t.text_faint))
        .child(txt("创建用户", 11.5, t.text_2, FontWeight::MEDIUM));
    if !app.warnings.is_empty() {
        el = el.child(
            row()
                .ml(px(8.))
                .gap(px(4.))
                .child(icon(Ic::Alert, t.warn, 11.))
                .child(txt(
                    format!("未定义变量：{}", app.warnings.join("、")),
                    11.,
                    t.warn_text,
                    FontWeight::MEDIUM,
                )),
        );
    }
    el.child(div().flex_1()).child(
        row()
            .gap(px(4.))
            .child(icon(Ic::Check, t.text_faint, 11.))
            .child(normal("已保存", 11.5, t.text_faint)),
    )
}

fn core_method_color(t: &Tokens, m: CoreMethod) -> Rgba {
    match m {
        CoreMethod::Get => t.m_get,
        CoreMethod::Post => t.m_post,
        CoreMethod::Put => t.m_put,
        CoreMethod::Patch => t.m_patch,
        CoreMethod::Delete => t.m_del,
        CoreMethod::Head | CoreMethod::Options => t.m_put,
    }
}

fn request_panel(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let method = app.method;
    let loading = matches!(app.response, ResponseState::Loading);

    let (send_bg, send_fg, send_ic) = if loading {
        (t.accent_soft, t.accent_text, Ic::Refresh)
    } else {
        (t.accent, t.on_accent, Ic::Send)
    };
    let send_hover = if t.is_dark { rgb(0x4ae2ae) } else { rgb(0x10a97a) };
    let send_height_bg = if loading { send_bg } else { send_hover };

    let url_row = row()
        .h(px(40.))
        .gap(px(8.))
        .mb(px(12.))
        .child(
            row()
                .id("method-select")
                .flex_none()
                .w(px(108.))
                .h_full()
                .justify_center()
                .gap(px(5.))
                .rounded(px(9.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line_2)
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.method = this.method.next();
                    cx.notify();
                }))
                .child(mono(method.as_str(), 12.5, core_method_color(&t, method), FontWeight::BOLD))
                .child(icon(Ic::ChevDown, t.text_muted, 11.)),
        )
        .child(
            row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .px(px(9.))
                .rounded(px(9.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line_2)
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Input::new(&app.url_input)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .h(px(38.))
                            .w_full()
                            .text_size(px(12.5))
                            .font_family(MONO_FONT)
                            .text_color(t.text),
                    ),
                ),
        )
        .child(
            row()
                .id("send-btn")
                .flex_none()
                .h(px(40.))
                .px(px(16.))
                .gap(px(7.))
                .rounded(px(9.))
                .bg(send_bg)
                .cursor_pointer()
                .hover(move |s| s.bg(send_height_bg))
                .on_click(cx.listener(|this, _, _, cx| this.send_request(cx)))
                .child(icon(send_ic, send_fg, 14.))
                .child(bold(if loading { "发送中…" } else { "发送" }, 13., send_fg))
                .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(alpha_hex(if t.is_dark { 0x04261c } else { 0xffffff }, 0.28)))
                .child(icon(Ic::ChevDown, send_fg, 12.)),
        );

    let tabs = row()
        .h(px(34.))
        .border_b_1()
        .border_color(t.line)
        .mb(px(10.))
        .child(req_tab(&t, "参数", Some("2"), false))
        .child(req_tab(&t, "授权", Some("Bearer"), false))
        .child(req_tab(&t, "Headers", Some("5"), false))
        .child(req_tab(&t, "Body", Some("raw · JSON"), true))
        .child(req_tab(&t, "脚本", None, false))
        .child(req_tab(&t, "设置", None, false))
        .child(div().flex_1())
        .child(
            row()
                .gap(px(6.))
                .child(
                    row()
                        .h(px(24.))
                        .px(px(8.))
                        .gap(px(5.))
                        .rounded(px(6.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(icon(Ic::Braces, t.text_muted, 12.))
                        .child(normal("格式化", 11., t.text_muted)),
                )
                .child(icon_btn(Ic::Save, t.text_muted, 13., 24., t.panel_2)),
        );

    // request JSON body
    let mut code = col().flex_1().min_w(px(0.)).pt(px(12.));
    code = code
        .child(brace_line(&t, "{"))
        .child(kv_line(&t, 16., "\"name\"", "\"林知夏\"", t.syn_str, true))
        .child(kv_line(&t, 16., "\"email\"", "\"zhixia@example.com\"", t.syn_str, true))
        .child(kv_line(&t, 16., "\"role\"", "\"admin\"", t.syn_str, true))
        .child(
            row()
                .h(px(LINE_H))
                .pl(px(16.))
                .child(mono("\"tags\"", 12.5, t.syn_key, FontWeight::NORMAL))
                .child(mono(":", 12.5, t.syn_punc, FontWeight::NORMAL))
                .child(spacer(4., 0.))
                .child(mono("[", 12.5, t.syn_punc, FontWeight::NORMAL))
                .child(mono("\"internal\"", 12.5, t.syn_str, FontWeight::NORMAL))
                .child(mono(",", 12.5, t.syn_punc, FontWeight::NORMAL))
                .child(spacer(4., 0.))
                .child(mono("\"beta\"", 12.5, t.syn_str, FontWeight::NORMAL))
                .child(mono("],", 12.5, t.syn_punc, FontWeight::NORMAL)),
        )
        .child(kv_line(&t, 16., "\"notify\"", "true", t.syn_bool, false))
        .child(brace_line(&t, "}"));

    let editor = div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_row()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(gutter(&t, 7))
        .child(code);

    col()
        .flex_none()
        .h(px(384.))
        .w_full()
        .pt(px(12.))
        .px(px(20.))
        .child(crumbs(app, &t))
        .child(url_row)
        .child(tabs)
        .child(editor)
        .into_any_element()
}

fn req_tab(t: &Tokens, label: &'static str, badge: Option<&'static str>, active: bool) -> AnyElement {
    let mut el = row()
        .relative()
        .h_full()
        .px(px(10.))
        .gap(px(6.))
        .cursor_pointer();
    if active {
        el = el.child(semibold(label, 12.5, t.text));
    } else {
        el = el.child(normal(label, 12.5, t.text_muted));
    }
    if let Some(badge) = badge {
        let (fg, bg, border) = if active {
            (t.accent_text, t.accent_soft, rgba(0x00000000))
        } else {
            (t.text_muted, t.panel, t.line)
        };
        el = el.child(
            div()
                .h(px(17.))
                .px(px(5.))
                .rounded(px(4.))
                .bg(bg)
                .border_1()
                .border_color(border)
                .flex()
                .items_center()
                .child(mono(badge, 10., fg, FontWeight::SEMIBOLD)),
        );
    }
    if active {
        el = el.child(
            div()
                .absolute()
                .left(px(0.))
                .right(px(0.))
                .bottom(px(-1.))
                .h(px(2.))
                .bg(t.accent),
        );
    }
    el.into_any_element()
}

/* ----------------------------- response ----------------------------- */

fn response_panel(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    match &app.response {
        ResponseState::Sample => sample_panel(t, cx),
        ResponseState::Loading => loading_panel(t),
        ResponseState::Success(data) => success_panel(t, data),
        ResponseState::Error(message) => error_panel(t, message),
    }
}

fn status_tone(status: u16) -> Tone {
    if (200..300).contains(&status) {
        Tone::Ok
    } else if (300..400).contains(&status) {
        Tone::Warn
    } else {
        Tone::Danger
    }
}

fn response_actions(t: &Tokens) -> AnyElement {
    row()
        .gap(px(1.))
        .child(icon_btn(Ic::Copy, t.text_muted, 13., 24., t.panel_2))
        .child(icon_btn(Ic::Save, t.text_muted, 13., 24., t.panel_2))
        .child(icon_btn(Ic::More, t.text_muted, 13., 24., t.panel_2))
        .into_any_element()
}

fn loading_panel(t: &Tokens) -> AnyElement {
    let t = *t;
    let head = row()
        .h(px(28.))
        .mb(px(8.))
        .gap(px(9.))
        .child(bold("响应", 13., t.text))
        .child(pill(&t, Tone::Neutral, Some(Ic::Refresh), "请求中…"))
        .child(div().flex_1())
        .child(response_actions(&t));
    let body = div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .child(
            col()
                .items_center()
                .gap(px(8.))
                .child(icon(Ic::Refresh, t.accent_text, 20.))
                .child(semibold("正在发送请求…", 12.5, t.text_2))
                .child(normal("等待服务器响应", 11., t.text_faint)),
        );
    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .pt(px(12.))
        .px(px(20.))
        .pb(px(10.))
        .border_t_1()
        .border_color(t.line)
        .child(head)
        .child(body)
        .into_any_element()
}

fn error_panel(t: &Tokens, message: &str) -> AnyElement {
    let t = *t;
    let head = row()
        .h(px(28.))
        .mb(px(8.))
        .gap(px(9.))
        .child(bold("响应", 13., t.text))
        .child(pill(&t, Tone::Danger, Some(Ic::Alert), "请求失败"))
        .child(div().flex_1())
        .child(response_actions(&t));
    let body = div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .child(
            col()
                .w(px(560.))
                .gap(px(8.))
                .child(icon_box(Ic::Alert, t.danger_text, 20., 42., 12., t.danger_soft))
                .child(bold("请求发送失败", 13.5, t.text))
                .child(
                    div()
                        .w(px(540.))
                        .child(div().child(paragraph(message.to_string(), 12., t.text_muted))),
                )
                .child(normal("请检查 URL、网络连接与超时设置后重试", 11., t.text_faint)),
        );
    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .pt(px(12.))
        .px(px(20.))
        .pb(px(10.))
        .border_t_1()
        .border_color(t.line)
        .child(head)
        .child(body)
        .into_any_element()
}

fn res_tab_dyn(
    t: &Tokens,
    label: &'static str,
    badge: Option<String>,
    active: bool,
) -> AnyElement {
    let mut el = row()
        .relative()
        .h(px(30.))
        .px(px(9.))
        .gap(px(6.))
        .cursor_pointer();
    if active {
        el = el.child(semibold(label, 12., t.text));
    } else {
        el = el.child(normal(label, 12., t.text_muted));
    }
    if let Some(badge) = badge {
        let fg = if active { t.accent_text } else { t.text_faint };
        el = el.child(txt(badge, 10.5, fg, FontWeight::SEMIBOLD));
    }
    if active {
        el = el.child(
            div()
                .absolute()
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .h(px(2.))
                .bg(t.accent),
        );
    }
    el.into_any_element()
}

fn info_chip(t: &Tokens, label: String) -> AnyElement {
    row()
        .flex_none()
        .h(px(24.))
        .px(px(8.))
        .rounded(px(6.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(normal(label, 11.5, t.text_2))
        .into_any_element()
}

struct CodeTok {
    text: String,
    color: Rgba,
}

struct CodeLine {
    indent: usize,
    toks: Vec<CodeTok>,
}

fn json_quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{}\"", s.replace('"', "\\\"")))
}

fn primitive_tok(value: &serde_json::Value, t: &Tokens) -> Option<CodeTok> {
    match value {
        serde_json::Value::Null => Some(CodeTok {
            text: "null".into(),
            color: t.syn_bool,
        }),
        serde_json::Value::Bool(b) => Some(CodeTok {
            text: b.to_string(),
            color: t.syn_bool,
        }),
        serde_json::Value::Number(n) => Some(CodeTok {
            text: n.to_string(),
            color: t.syn_num,
        }),
        serde_json::Value::String(s) => Some(CodeTok {
            text: json_quote(s),
            color: t.syn_str,
        }),
        _ => None,
    }
}

fn json_lines(
    value: &serde_json::Value,
    indent: usize,
    key: Option<&str>,
    comma: bool,
    t: &Tokens,
    out: &mut Vec<CodeLine>,
) {
    match value {
        serde_json::Value::Object(map) if !map.is_empty() => {
            let mut toks = Vec::new();
            if let Some(k) = key {
                toks.push(CodeTok {
                    text: json_quote(k),
                    color: t.syn_key,
                });
                toks.push(CodeTok {
                    text: ": ".into(),
                    color: t.syn_punc,
                });
            }
            toks.push(CodeTok {
                text: "{".into(),
                color: t.syn_punc,
            });
            out.push(CodeLine { indent, toks });
            let len = map.len();
            for (i, (k, v)) in map.iter().enumerate() {
                json_lines(v, indent + 1, Some(k), i + 1 < len, t, out);
            }
            let mut end = vec![CodeTok {
                text: "}".into(),
                color: t.syn_punc,
            }];
            if comma {
                end.push(CodeTok {
                    text: ",".into(),
                    color: t.syn_punc,
                });
            }
            out.push(CodeLine { indent, toks: end });
        }
        serde_json::Value::Array(arr) if !arr.is_empty() => {
            let mut toks = Vec::new();
            if let Some(k) = key {
                toks.push(CodeTok {
                    text: json_quote(k),
                    color: t.syn_key,
                });
                toks.push(CodeTok {
                    text: ": ".into(),
                    color: t.syn_punc,
                });
            }
            toks.push(CodeTok {
                text: "[".into(),
                color: t.syn_punc,
            });
            out.push(CodeLine { indent, toks });
            let len = arr.len();
            for (i, v) in arr.iter().enumerate() {
                json_lines(v, indent + 1, None, i + 1 < len, t, out);
            }
            let mut end = vec![CodeTok {
                text: "]".into(),
                color: t.syn_punc,
            }];
            if comma {
                end.push(CodeTok {
                    text: ",".into(),
                    color: t.syn_punc,
                });
            }
            out.push(CodeLine { indent, toks: end });
        }
        other => {
            let mut toks = Vec::new();
            if let Some(k) = key {
                toks.push(CodeTok {
                    text: json_quote(k),
                    color: t.syn_key,
                });
                toks.push(CodeTok {
                    text: ": ".into(),
                    color: t.syn_punc,
                });
            }
            match other {
                serde_json::Value::Object(_) => toks.push(CodeTok {
                    text: "{}".into(),
                    color: t.syn_punc,
                }),
                serde_json::Value::Array(_) => toks.push(CodeTok {
                    text: "[]".into(),
                    color: t.syn_punc,
                }),
                _ => {
                    if let Some(tok) = primitive_tok(other, t) {
                        toks.push(tok);
                    }
                }
            }
            if comma {
                toks.push(CodeTok {
                    text: ",".into(),
                    color: t.syn_punc,
                });
            }
            out.push(CodeLine { indent, toks });
        }
    }
}

fn body_to_lines(
    body: &str,
    t: &Tokens,
    original_len: usize,
) -> (Vec<CodeLine>, Option<String>) {
    let mut note: Option<String> = None;
    let mut text = body.to_string();
    if text.len() > MAX_BODY_CHARS {
        let mut end = MAX_BODY_CHARS;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        note = Some(format!(
            "响应体较大，仅显示前 {}（原始 {}）",
            human_size(MAX_BODY_CHARS),
            human_size(original_len)
        ));
    }

    let mut lines: Vec<CodeLine> = if text.trim().is_empty() {
        Vec::new()
    } else if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
        let mut ls = Vec::new();
        json_lines(&value, 0, None, false, t, &mut ls);
        ls
    } else {
        text.lines()
            .map(|line| CodeLine {
                indent: 0,
                toks: vec![CodeTok {
                    text: line.replace('\t', "    ").chars().take(800).collect(),
                    color: t.code_fg,
                }],
            })
            .collect()
    };

    if lines.len() > MAX_RENDER_LINES {
        lines.truncate(MAX_RENDER_LINES);
        note = Some(match note {
            Some(existing) => format!("{existing}；仅显示前 {MAX_RENDER_LINES} 行"),
            None => format!("仅显示前 {MAX_RENDER_LINES} 行"),
        });
    }
    (lines, note)
}

fn code_scroll(t: &Tokens, lines: &[CodeLine], note: Option<&str>) -> AnyElement {
    let t = *t;
    let mut list = col().py(px(12.));
    if lines.is_empty() {
        list = list.child(
            row()
                .h(px(LINE_H))
                .pl(px(16.))
                .child(normal("（响应体为空）", 12., t.text_faint)),
        );
    }
    for (idx, line) in lines.iter().enumerate() {
        let mut code_row = row().h_full().items_center();
        if line.indent > 0 {
            code_row = code_row.pl(px(16. * line.indent as f32));
        }
        for tok in &line.toks {
            if let Some(trimmed) = tok.text.strip_suffix(' ') {
                if !trimmed.is_empty() {
                    code_row = code_row.child(mono(trimmed.to_string(), 12.5, tok.color, FontWeight::NORMAL));
                }
                code_row = code_row.child(spacer(4., 0.));
            } else if !tok.text.is_empty() {
                code_row = code_row.child(mono(tok.text.clone(), 12.5, tok.color, FontWeight::NORMAL));
            }
        }
        list = list.child(
            row()
                .h(px(LINE_H))
                .items_center()
                .child(
                    div()
                        .flex_none()
                        .w(px(40.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_end()
                        .pr(px(9.))
                        .bg(t.code_gutter)
                        .border_r_1()
                        .border_color(t.line)
                        .child(mono((idx + 1).to_string(), 11.5, t.text_faint, FontWeight::NORMAL)),
                )
                .child(code_row),
        );
    }
    if let Some(note) = note {
        list = list.child(
            row()
                .h(px(LINE_H))
                .pl(px(16.))
                .child(txt(note.to_string(), 11., t.warn_text, FontWeight::MEDIUM)),
        );
    }

    div()
        .id("response-body")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(
            div()
                .id("response-body-scroll")
                .size_full()
                .overflow_y_scroll()
                .child(list),
        )
        .into_any_element()
}

fn success_panel(t: &Tokens, data: &HttpResponseData) -> AnyElement {
    let t = *t;
    let tone = status_tone(data.status);
    let mut status_label = data.status.to_string();
    if !data.status_text.trim().is_empty() {
        status_label.push(' ');
        status_label.push_str(data.status_text.trim());
    }
    let status_icon = match tone {
        Tone::Ok => Ic::Check,
        Tone::Warn => Ic::Alert,
        _ => Ic::Close,
    };

    let head = row()
        .h(px(28.))
        .mb(px(8.))
        .gap(px(9.))
        .child(bold("响应", 13., t.text))
        .child(pill(&t, tone, Some(status_icon), status_label))
        .child(meta(&t, Some(Ic::Zap), format!("{} ms", data.elapsed_ms), true))
        .child(meta(&t, None, human_size(data.body_bytes_len), true))
        .child(meta(&t, None, data.http_version.clone(), true))
        .child(div().flex_1())
        .child(response_actions(&t));

    let cookie_count = data
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
        .count();
    let sub = row()
        .h(px(32.))
        .mb(px(8.))
        .gap(px(2.))
        .child(res_tab_dyn(&t, "Body", None, true))
        .child(res_tab_dyn(&t, "Headers", Some(data.headers.len().to_string()), false))
        .child(res_tab_dyn(&t, "Cookies", Some(cookie_count.to_string()), false))
        .child(res_tab_dyn(&t, "耗时", None, false))
        .child(
            row()
                .gap(px(8.))
                .ml(px(8.))
                .child(
                    row()
                        .p(px(2.))
                        .gap(px(2.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(t.line)
                        .bg(t.input)
                        .child(seg_mini(&t, "Pretty", true))
                        .child(seg_mini(&t, "Raw", false))
                        .child(seg_mini(&t, "Preview", false)),
                )
                .child(
                    row()
                        .w(px(150.))
                        .h(px(26.))
                        .px(px(8.))
                        .gap(px(6.))
                        .rounded(px(7.))
                        .bg(t.input)
                        .border_1()
                        .border_color(t.line)
                        .child(icon(Ic::Search, t.text_faint, 11.))
                        .child(normal("搜索响应…", 11.5, t.text_faint)),
                )
                .child(icon_btn(Ic::Link, t.text_muted, 13., 24., t.panel_2)),
        );

    let (lines, note) = body_to_lines(&data.body_text, &t, data.body_bytes_len);
    let editor = code_scroll(&t, &lines, note.as_deref());

    let content_type = data
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.clone());
    let ct_short = content_type
        .as_deref()
        .map(|v| v.split(';').next().unwrap_or(v).trim().to_string())
        .unwrap_or_else(|| "—".to_string());

    let strip = row()
        .h(px(30.))
        .mt(px(8.))
        .gap(px(8.))
        .child(
            row()
                .gap(px(5.))
                .child(icon(Ic::Shield, t.ok, 13.))
                .child(txt("响应", 11., t.text_faint, FontWeight::SEMIBOLD)),
        )
        .child(info_chip(&t, format!("Content-Type: {ct_short}")))
        .child(info_chip(&t, format!("解码 · {}", data.charset)))
        .child(div().flex_1())
        .child(normal(format!("{} 个响应头", data.headers.len()), 11., t.text_faint));

    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .pt(px(12.))
        .px(px(20.))
        .pb(px(10.))
        .border_t_1()
        .border_color(t.line)
        .child(head)
        .child(sub)
        .child(editor)
        .child(strip)
        .into_any_element()
}

fn sample_panel(t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let head = row()
        .h(px(28.))
        .mb(px(8.))
        .gap(px(9.))
        .child(bold("响应", 13., t.text))
        .child(pill(&t, Tone::Ok, Some(Ic::Check), "201 Created"))
        .child(meta(&t, Some(Ic::Zap), "128 ms", true))
        .child(meta(&t, None, "1.24 KB", true))
        .child(meta(&t, None, "HTTP/1.1", true))
        .child(div().flex_1())
        .child(icon_btn(Ic::Copy, t.text_muted, 13., 24., t.panel_2))
        .child(icon_btn(Ic::Save, t.text_muted, 13., 24., t.panel_2))
        .child(icon_btn(Ic::More, t.text_muted, 13., 24., t.panel_2));

    let sub = row()
        .h(px(32.))
        .mb(px(8.))
        .gap(px(2.))
        .child(res_tab(&t, "Body", None, true))
        .child(res_tab(&t, "Headers", Some("8"), false))
        .child(res_tab(&t, "Cookies", Some("2"), false))
        .child(
            div()
                .id("res-tests-tab")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Main(MainScreen::Runner), cx)
                }))
                .child(res_tab(&t, "测试", Some("3/3"), false)),
        )
        .child(res_tab(&t, "耗时", None, false))
        .child(
            row()
                .gap(px(8.))
                .ml(px(8.))
                .child(
                    row()
                        .p(px(2.))
                        .gap(px(2.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(t.line)
                        .bg(t.input)
                        .child(seg_mini(&t, "Pretty", true))
                        .child(seg_mini(&t, "Raw", false))
                        .child(seg_mini(&t, "Preview", false)),
                )
                .child(
                    row()
                        .w(px(150.))
                        .h(px(26.))
                        .px(px(8.))
                        .gap(px(6.))
                        .rounded(px(7.))
                        .bg(t.input)
                        .border_1()
                        .border_color(t.line)
                        .child(icon(Ic::Search, t.text_faint, 11.))
                        .child(normal("搜索响应…", 11.5, t.text_faint)),
                )
                .child(icon_btn(Ic::Link, t.text_muted, 13., 24., t.panel_2)),
        );

    // response JSON
    let mut code = col().flex_1().min_w(px(0.)).pt(px(12.));
    code = code
        .child(brace_line(&t, "{"))
        .child(kv_line(&t, 16., "\"id\"", "\"usr_8f3a2c\"", t.syn_str, true))
        .child(kv_line(&t, 16., "\"name\"", "\"林知夏\"", t.syn_str, true))
        .child(kv_line(&t, 16., "\"email\"", "\"zhixia@example.com\"", t.syn_str, true))
        .child(kv_line(&t, 16., "\"role\"", "\"admin\"", t.syn_str, true))
        .child(kv_line(&t, 16., "\"status\"", "\"active\"", t.syn_str, true))
        .child(kv_line(&t, 16., "\"createdAt\"", "\"2026-12-26T08:14:22Z\"", t.syn_str, false))
        .child(brace_line(&t, "}"));

    let editor = div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_row()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(gutter(&t, 8))
        .child(code);

    let tests = row()
        .id("test-strip")
        .h(px(30.))
        .mt(px(8.))
        .gap(px(8.))
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.go(View::Main(MainScreen::Runner), cx)
        }))
        .child(
            row()
                .gap(px(5.))
                .child(icon(Ic::Shield, t.ok, 13.))
                .child(txt("测试", 11., t.text_faint, FontWeight::SEMIBOLD)),
        )
        .child(test_chip(&t, "状态码为 201"))
        .child(test_chip(&t, "响应包含 id"))
        .child(test_chip(&t, "响应时间 < 500 ms"))
        .child(
            row()
                .gap(px(10.))
                .child(normal("3 通过", 11., t.text_faint))
                .child(normal("0 失败", 11., t.text_faint))
                .child(normal("14 ms", 11., t.text_faint)),
        );

    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .pt(px(12.))
        .px(px(20.))
        .pb(px(10.))
        .border_t_1()
        .border_color(t.line)
        .child(head)
        .child(sub)
        .child(editor)
        .child(tests)
        .into_any_element()
}

fn meta(t: &Tokens, ic: Option<Ic>, label: impl Into<SharedString>, divider: bool) -> AnyElement {
    let label: SharedString = label.into();
    let mut el = row().gap(px(5.)).pl(px(if divider { 8. } else { 0. }));
    if divider {
        el = el
            .border_l_1()
            .border_color(t.line_2)
            .child(div().ml(px(0.)));
    }
    if let Some(ic) = ic {
        el = el.child(icon(ic, t.text_muted, 11.));
    }
    el.child(mono(label, 11.5, t.text_muted, FontWeight::MEDIUM))
        .into_any_element()
}

fn res_tab(t: &Tokens, label: &'static str, badge: Option<&'static str>, active: bool) -> AnyElement {
    let mut el = row()
        .relative()
        .h(px(30.))
        .px(px(9.))
        .gap(px(6.))
        .cursor_pointer();
    if active {
        el = el.child(semibold(label, 12., t.text));
    } else {
        el = el.child(normal(label, 12., t.text_muted));
    }
    if let Some(badge) = badge {
        let fg = if active { t.accent_text } else { t.text_faint };
        el = el.child(txt(badge, 10.5, fg, FontWeight::SEMIBOLD));
    }
    if active {
        el = el.child(
            div()
                .absolute()
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .h(px(2.))
                .bg(t.accent),
        );
    }
    el.into_any_element()
}

fn seg_mini(t: &Tokens, label: &'static str, active: bool) -> Div {
    let b = row()
        .h(px(22.))
        .px(px(9.))
        .rounded(px(5.))
        .justify_center()
        .cursor_pointer();
    if active {
        b.bg(t.panel_3)
            .child(txt(label, 11., t.text, FontWeight::SEMIBOLD))
    } else {
        b.child(normal(label, 11., t.text_muted))
    }
}

fn test_chip(t: &Tokens, label: &'static str) -> AnyElement {
    row()
        .h(px(24.))
        .px(px(8.))
        .gap(px(5.))
        .rounded(px(6.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Check, t.ok, 11.))
        .child(normal(label, 11.5, t.text_2))
        .into_any_element()
}

/* ----------------------------- code editor pieces ----------------------------- */

fn gutter(t: &Tokens, lines: usize) -> Div {
    let mut g = col()
        .flex_none()
        .w(px(40.))
        .h_full()
        .pt(px(12.))
        .pr(px(9.))
        .bg(t.code_gutter)
        .border_r_1()
        .border_color(t.line)
        .items_end();
    for i in 1..=lines {
        g = g.child(
            div()
                .h(px(LINE_H))
                .flex()
                .items_center()
                .child(mono(i.to_string(), 11.5, t.text_faint, FontWeight::NORMAL)),
        );
    }
    g
}

fn brace_line(t: &Tokens, brace: &'static str) -> Div {
    row()
        .h(px(LINE_H))
        .child(mono(brace, 12.5, t.syn_punc, FontWeight::NORMAL))
}

fn kv_line(
    t: &Tokens,
    indent: f32,
    key: &'static str,
    value: &'static str,
    value_color: Rgba,
    comma: bool,
) -> Div {
    let mut r = row()
        .h(px(LINE_H))
        .pl(px(indent))
        .child(mono(key, 12.5, t.syn_key, FontWeight::NORMAL))
        .child(mono(":", 12.5, t.syn_punc, FontWeight::NORMAL))
        .child(spacer(4., 0.))
        .child(mono(value, 12.5, value_color, FontWeight::NORMAL));
    if comma {
        r = r.child(mono(",", 12.5, t.syn_punc, FontWeight::NORMAL));
    }
    r
}
