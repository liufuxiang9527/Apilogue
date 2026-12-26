//! 04 · 集合运行器与测试

use crate::app::{ApilogueApp, MainScreen, View};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;

pub fn render(_app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .child(tabstrip(&t, cx))
        .child(
            col()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .px(px(20.))
                .pt(px(14.))
                .pb(px(14.))
                .gap(px(12.))
                .child(runner_head(&t))
                .child(stat_cards(&t))
                .child(
                    row()
                        .flex_1()
                        .min_h(px(0.))
                        .items_start()
                        .gap(px(12.))
                        .child(queue_card(&t))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .h_full()
                                .gap(px(12.))
                                .child(results_card(&t))
                                .child(console_card(&t)),
                        ),
                ),
        )
        .into_any_element()
}

/* ----------------------------- tabs ----------------------------- */

fn tabstrip(t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    row()
        .flex_none()
        .h(px(40.))
        .w_full()
        .bg(t.panel)
        .border_b_1()
        .border_color(t.line)
        .pl(px(10.))
        .child(
            row()
                .relative()
                .h_full()
                .pl(px(14.))
                .pr(px(10.))
                .gap(px(8.))
                .border_r_1()
                .border_color(t.line)
                .bg(t.bg)
                .cursor_pointer()
                .child(icon(Ic::Play, t.accent_text, 13.))
                .child(semibold("集合运行器 · 用户服务", 12.5, t.text))
                .child(icon(Ic::Close, t.text_muted, 10.))
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .bottom(px(0.))
                        .h(px(2.))
                        .bg(t.accent),
                ),
        )
        .child(
            row()
                .id("runner-tab-workspace")
                .h_full()
                .pl(px(14.))
                .pr(px(10.))
                .gap(px(8.))
                .border_r_1()
                .border_color(t.line)
                .cursor_pointer()
                .hover(move |s| s.bg(t.bg))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Main(MainScreen::Workspace), cx)
                }))
                .child(method_tag(&t, Method::Post, 17., 34., 9.))
                .child(normal("创建用户", 12.5, t.text_muted))
                .child(icon(Ic::Close, t.text_faint, 10.)),
        )
        .child(
            div()
                .w(px(36.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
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

/* ----------------------------- head + metrics ----------------------------- */

fn runner_head(t: &Tokens) -> AnyElement {
    row()
        .flex_none()
        .gap(px(12.))
        .child(
            col()
                .gap(px(3.))
                .child(bold("集合运行器", 17., t.text))
                .child(
                    row()
                        .gap(px(8.))
                        .child(normal("用户服务", 11.5, t.text_muted))
                        .child(normal("·", 11.5, t.text_faint))
                        .child(normal("5 个请求", 11.5, t.text_muted))
                        .child(normal("·", 11.5, t.text_faint))
                        .child(normal("数据文件", 11.5, t.text_muted))
                        .child(mono("users.csv", 11.5, t.text_2, FontWeight::MEDIUM))
                        .child(normal("（5 行）", 11.5, t.text_muted))
                        .child(normal("·", 11.5, t.text_faint))
                        .child(normal("请求间隔 200 ms", 11.5, t.text_muted)),
                ),
        )
        .child(div().flex_1())
        .child(
            row()
                .gap(px(10.))
                .child(
                    row()
                        .h(px(30.))
                        .px(px(10.))
                        .gap(px(7.))
                        .rounded(px(8.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(normal("迭代", 11.5, t.text_muted))
                        .child(mono("3 / 5", 11.5, t.text, FontWeight::SEMIBOLD)),
                )
                .child(
                    div()
                        .w(px(150.))
                        .h(px(6.))
                        .rounded(px(3.))
                        .bg(t.panel_2)
                        .overflow_hidden()
                        .child(div().w(px(93.)).h_full().rounded(px(3.)).bg(t.accent)),
                )
                .child(button(t, BtnKind::Secondary, Some(Ic::Pause), "暂停", 28., true))
                .child(button(t, BtnKind::DangerSoft, Some(Ic::Stop), "停止", 28., true)),
        )
        .into_any_element()
}

fn metric(t: &Tokens, ic: Ic, label: &'static str, value: &'static str, small: &'static str, color: Rgba) -> AnyElement {
    card(t)
        .flex_1()
        .min_w(px(0.))
        .px(px(14.))
        .py(px(11.))
        .gap(px(2.))
        .child(
            row()
                .gap(px(6.))
                .child(icon(ic, t.text_faint, 13.))
                .child(normal(label, 11.5, t.text_muted)),
        )
        .child(
            row()
                .items_end()
                .gap(px(6.))
                .child(mono(value, 20., color, FontWeight::BOLD))
                .child(div().pb(px(3.)).child(normal(small, 11., t.text_faint))),
        )
        .into_any_element()
}

fn stat_cards(t: &Tokens) -> AnyElement {
    row()
        .flex_none()
        .gap(px(12.))
        .child(metric(t, Ic::Check, "通过请求", "9", "已执行 10", t.ok_text))
        .child(metric(t, Ic::Alert, "失败请求", "1", "删除用户", t.danger_text))
        .child(metric(t, Ic::Shield, "断言通过", "18", "/ 20", t.accent_text))
        .child(metric(t, Ic::Zap, "平均耗时", "86", "ms", t.text))
        .into_any_element()
}

/* ----------------------------- queue ----------------------------- */

fn st_icon(t: &Tokens, kind: u8) -> Div {
    // 0 = pass, 1 = fail, 2 = running, 3 = pending
    match kind {
        0 => div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .bg(t.ok_soft)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::Check, t.ok, 10.)),
        1 => div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .bg(t.danger_soft)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::Close, t.danger, 10.)),
        2 => div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .bg(t.accent)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::Refresh, t.on_accent, 10.)),
        _ => div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .border_1()
            .border_dashed()
            .border_color(t.line_3),
    }
}

fn queue_row(
    t: &Tokens,
    m: Method,
    name: &'static str,
    sub: &'static str,
    kind: u8,
) -> AnyElement {
    let mut r = row().h(px(50.)).px(px(8.)).gap(px(9.)).rounded(px(8.));
    if kind == 2 {
        r = r.bg(t.accent_soft);
    }
    r.child(method_tag(t, m, 17., 34., 9.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(txt(name, 12.5, t.text, FontWeight::MEDIUM))
                .child(normal(sub, 10.5, t.text_faint)),
        )
        .child(st_icon(t, kind))
        .into_any_element()
}

fn queue_card(t: &Tokens) -> AnyElement {
    let chip = |label: &'static str, kind: u8| -> Div {
        let base = div()
            .flex_none()
            .size(px(28.))
            .rounded(px(7.))
            .flex()
            .items_center()
            .justify_center()
            .border_1();
        match kind {
            0 => base.bg(t.accent_soft).border_color(t.accent_line).child(mono(label, 11., t.accent_text, FontWeight::SEMIBOLD)),
            1 => base.bg(t.danger_soft).border_color(alpha_hex(0xf87171, 0.30)).child(mono(label, 11., t.danger_text, FontWeight::SEMIBOLD)),
            2 => base.bg(t.accent).border_color(t.accent).child(mono(label, 11., t.on_accent, FontWeight::BOLD)),
            _ => base.bg(t.input).border_color(t.line).child(mono(label, 11., t.text_muted, FontWeight::SEMIBOLD)),
        }
    };

    let mut list = col().px(px(8.)).pt(px(4.)).pb(px(6.)).gap(px(1.));
    list = list
        .child(queue_row(t, Method::Get, "获取用户列表", "迭代 3 · 断言 2/2 · 41 ms", 0))
        .child(queue_row(t, Method::Post, "创建用户", "迭代 3 · 断言 3/3 · 124 ms", 0))
        .child(queue_row(t, Method::Get, "获取用户详情", "迭代 3 · 运行中…", 2))
        .child(queue_row(t, Method::Del, "删除用户", "迭代 3 · 等待执行", 3))
        .child(queue_row(t, Method::Post, "刷新 Token", "迭代 3 · 等待执行", 3));

    card(t)
        .flex_none()
        .w(px(372.))
        .h_full()
        .flex()
        .flex_col()
        .child(
            row()
                .justify_between()
                .px(px(14.))
                .pt(px(12.))
                .pb(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Play, t.accent_text, 14.))
                        .child(bold("执行队列", 12.5, t.text)),
                )
                .child(
                    row()
                        .gap(px(5.))
                        .child(dot(6., t.accent))
                        .child(normal("实时", 11., t.accent_text)),
                ),
        )
        .child(
            row()
                .gap(px(6.))
                .px(px(14.))
                .pt(px(10.))
                .pb(px(6.))
                .child(chip("1", 0))
                .child(chip("2", 1))
                .child(chip("3", 2))
                .child(chip("4", 3))
                .child(chip("5", 3))
                .child(div().ml(px(4.)).child(normal("迭代 3 进行中", 11., t.text_faint))),
        )
        .child(list)
        .child(div().flex_1())
        .child(
            row()
                .border_t_1()
                .border_color(t.line)
                .px(px(14.))
                .py(px(9.))
                .gap(px(8.))
                .child(icon(Ic::File, t.text_faint, 13.))
                .child(normal("当前数据行 #3 · tenant = acme-labs", 11., t.text_faint))
                .child(div().flex_1())
                .child(normal("查看数据文件", 11., t.text_muted)),
        )
        .into_any_element()
}

/* ----------------------------- results ----------------------------- */

fn fchip(t: &Tokens, label: &'static str, count: &'static str, dot_color: Option<Rgba>, active: bool) -> Div {
    let mut el = row().h(px(24.)).px(px(8.)).gap(px(5.)).rounded(px(6.));
    if active {
        el = el.bg(t.panel_2);
    }
    if let Some(c) = dot_color {
        el = el.child(dot(5., c));
    }
    el.child(normal(label, 11., if active { t.text } else { t.text_muted }))
        .child(mono(count, 10., if active { t.text } else { t.text_faint }, FontWeight::SEMIBOLD))
}

fn tres(
    t: &Tokens,
    pass: bool,
    name: &'static str,
    sub: &'static str,
    right: AnyElement,
) -> AnyElement {
    let mut r = row().px(px(8.)).py(px(8.)).gap(px(9.)).rounded(px(7.));
    if !pass {
        r = r.bg(t.danger_soft);
    }
    r.child(st_icon(t, if pass { 0 } else { 1 }))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(1.))
                .child(txt(name, 12., if pass { t.text } else { t.danger_text }, FontWeight::MEDIUM))
                .child(normal(sub, 10.5, t.text_faint)),
        )
        .child(right)
        .into_any_element()
}

fn results_card(t: &Tokens) -> AnyElement {
    let dur = |s: &'static str| -> AnyElement { mono(s, 10.5, t.text_faint, FontWeight::MEDIUM).into_any_element() };
    let err = col()
        .items_end()
        .gap(px(1.))
        .child(mono("expected 200 but got 204", 10.5, t.danger_text, FontWeight::MEDIUM))
        .child(normal("实际状态码 204 No Content", 10., t.text_faint));

    card(t)
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(
            row()
                .justify_between()
                .px(px(14.))
                .pt(px(12.))
                .pb(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Shield, t.text_muted, 14.))
                        .child(bold("测试结果", 12.5, t.text)),
                )
                .child(
                    row()
                        .gap(px(4.))
                        .child(fchip(t, "全部", "20", Some(t.text_faint), true))
                        .child(fchip(t, "通过", "18", Some(t.ok), false))
                        .child(fchip(t, "失败", "2", Some(t.danger), false)),
                ),
        )
        .child(
            col()
                .px(px(8.))
                .pt(px(6.))
                .pb(px(8.))
                .gap(px(1.))
                .child(tres(t, true, "状态码为 201", "创建用户 · 迭代 3", dur("1.2 ms")))
                .child(tres(t, true, "响应包含 id", "创建用户 · 迭代 3", dur("0.4 ms")))
                .child(tres(t, true, "响应时间 < 500 ms", "创建用户 · 迭代 3", dur("0.1 ms")))
                .child(tres(
                    t,
                    false,
                    "状态码为 200",
                    "删除用户 · 迭代 2 · 断言脚本第 4 行",
                    err.into_any_element(),
                ))
                .child(tres(t, true, "响应体为空", "删除用户 · 迭代 2", dur("0.3 ms")))
                .child(tres(t, true, "返回列表长度大于 0", "获取用户列表 · 迭代 3", dur("1.0 ms"))),
        )
        .into_any_element()
}

/* ----------------------------- console ----------------------------- */

fn console_card(t: &Tokens) -> AnyElement {
    struct Line {
        time: &'static str,
        glyph: &'static str,
        glyph_color: Rgba,
        msg: &'static str,
        msg_color: Rgba,
    }
    let lines = [
        Line { time: "14:31:58", glyph: "▶", glyph_color: t.text_muted, msg: "开始运行 用户服务 · 5 次迭代", msg_color: t.text_muted },
        Line { time: "14:31:58", glyph: "·", glyph_color: t.text_muted, msg: "数据文件 users.csv · 5 行", msg_color: t.text_muted },
        Line { time: "14:32:01", glyph: "→", glyph_color: t.m_post, msg: "POST https://api.apilogue.dev/v1/users", msg_color: t.text_2 },
        Line { time: "14:32:01", glyph: " ", glyph_color: t.text_muted, msg: "setVariable(\"user_id\", \"usr_8f3a2c\")", msg_color: t.text_muted },
        Line { time: "14:32:02", glyph: "✓", glyph_color: t.ok_text, msg: "3 项断言通过 (124 ms)", msg_color: t.ok_text },
        Line { time: "14:32:02", glyph: "→", glyph_color: t.m_post, msg: "GET https://api.apilogue.dev/v1/users/usr_8f3a2c", msg_color: t.text_2 },
        Line { time: "14:32:03", glyph: "✓", glyph_color: t.ok_text, msg: "2 项断言通过 (36 ms)", msg_color: t.ok_text },
        Line { time: "14:32:04", glyph: "✗", glyph_color: t.danger_text, msg: "删除用户: expected 200 but got 204", msg_color: t.danger_text },
        Line { time: "14:32:05", glyph: "⟳", glyph_color: t.text_muted, msg: "开始迭代 3 / 5", msg_color: t.text_muted },
        Line { time: "14:32:05", glyph: "→", glyph_color: t.m_post, msg: "GET https://api.apilogue.dev/v1/users", msg_color: t.text_2 },
        Line { time: "14:32:06", glyph: "✓", glyph_color: t.ok_text, msg: "2 项断言通过 (41 ms)", msg_color: t.ok_text },
        Line { time: "14:32:07", glyph: "→", glyph_color: t.m_post, msg: "POST https://api.apilogue.dev/v1/users", msg_color: t.text_2 },
    ];

    let mut body = col().px(px(14.)).pt(px(8.)).pb(px(10.));
    for l in lines {
        body = body.child(
            row()
                .h(px(21.))
                .gap(px(8.))
                .child(mono(l.time, 11., t.text_faint, FontWeight::NORMAL))
                .child(div().w(px(10.)).child(mono(l.glyph, 11., l.glyph_color, FontWeight::BOLD)))
                .child(mono(l.msg, 11., l.msg_color, FontWeight::NORMAL)),
        );
    }

    card(t)
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(
            row()
                .justify_between()
                .px(px(14.))
                .pt(px(12.))
                .pb(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Terminal, t.text_muted, 14.))
                        .child(bold("Console", 12.5, t.text)),
                )
                .child(
                    row()
                        .gap(px(4.))
                        .child(icon(Ic::Trash, t.text_faint, 11.))
                        .child(normal("清空", 11., t.text_faint)),
                ),
        )
        .child(body)
        .into_any_element()
}
