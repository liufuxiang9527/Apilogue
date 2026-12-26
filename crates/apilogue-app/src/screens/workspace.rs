//! 01 · 请求工作区（深色主界面）

use crate::app::{ApilogueApp, MainScreen, SettingsTab, View};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;

const LINE_H: f32 = 23.5;

pub fn render(_app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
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
                .child(main_panels(&t, cx)),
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

fn main_panels(t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .child(request_panel(&t))
        .child(response_panel(&t, cx))
        .into_any_element()
}

fn crumbs(t: &Tokens) -> Div {
    row()
        .gap(px(6.))
        .mb(px(9.))
        .child(txt("用户服务", 11.5, t.text_2, FontWeight::MEDIUM))
        .child(normal("/", 11.5, t.text_faint))
        .child(normal("用户", 11.5, t.text_faint))
        .child(normal("/", 11.5, t.text_faint))
        .child(txt("创建用户", 11.5, t.text_2, FontWeight::MEDIUM))
        .child(div().flex_1())
        .child(
            row()
                .gap(px(4.))
                .child(icon(Ic::Check, t.text_faint, 11.))
                .child(normal("已保存", 11.5, t.text_faint)),
        )
}

fn request_panel(t: &Tokens) -> AnyElement {
    let t = *t;

    let url_row = row()
        .h(px(40.))
        .gap(px(8.))
        .mb(px(12.))
        .child(
            row()
                .flex_none()
                .w(px(96.))
                .h_full()
                .justify_center()
                .gap(px(5.))
                .rounded(px(9.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line_2)
                .child(mono("POST", 12.5, t.m_post, FontWeight::BOLD))
                .child(icon(Ic::ChevDown, t.text_muted, 11.)),
        )
        .child(
            row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .px(px(12.))
                .rounded(px(9.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line_2)
                .child(
                    div()
                        .px(px(3.))
                        .py(px(2.))
                        .rounded(px(5.))
                        .bg(t.accent_soft)
                        .child(mono("{{base_url}}", 12.5, t.accent_text, FontWeight::SEMIBOLD)),
                )
                .child(mono("/", 12.5, t.text_faint, FontWeight::NORMAL))
                .child(mono("v1/users", 12.5, t.text, FontWeight::NORMAL)),
        )
        .child(
            row()
                .flex_none()
                .h(px(40.))
                .px(px(16.))
                .gap(px(7.))
                .rounded(px(9.))
                .bg(t.accent)
                .cursor_pointer()
                .hover(move |s| s.bg(if t.is_dark { rgb(0x4ae2ae) } else { rgb(0x10a97a) }))
                .child(icon(Ic::Send, t.on_accent, 14.))
                .child(bold("发送", 13., t.on_accent))
                .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(alpha_hex(if t.is_dark { 0x04261c } else { 0xffffff }, 0.28)))
                .child(icon(Ic::ChevDown, t.on_accent, 12.)),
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
        .child(crumbs(&t))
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

fn response_panel(t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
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

fn meta(t: &Tokens, ic: Option<Ic>, label: &'static str, divider: bool) -> AnyElement {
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
