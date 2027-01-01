//! 响应示例管理弹窗（MOCK-01 / MOCK-09）：查看 / 切换 / 重命名 / 删除当前请求的多个响应示例。

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use crate::scale::px;

fn body_preview(text: &str, max_chars: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    let trimmed = flat.trim();
    if trimmed.chars().count() > max_chars {
        let mut out: String = trimmed.chars().take(max_chars).collect();
        out.push('…');
        out
    } else {
        trimmed.to_string()
    }
}

pub fn examples_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let examples = app.active_request_examples();
    let request_label = app
        .active_request_names()
        .map(|(collection, name)| format!("{collection} / {name}"))
        .unwrap_or_else(|| "当前未打开请求".to_string());
    let selected = app
        .selected_example
        .as_deref()
        .and_then(|id| examples.iter().find(|example| example.id == id));

    let header = row()
        .justify_between()
        .px(px(18.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Package, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("响应示例", 14., t.text))
                        .child(normal(
                            format!(
                                "{request_label} · 已保存 {} / {} 个示例 · 切换 / 重命名 / 删除",
                                examples.len(),
                                apilogue_storage::MAX_RESPONSE_EXAMPLES
                            ),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("examples-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_examples(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let mut body = row()
        .flex_1()
        .min_h(px(0.))
        .gap(px(12.))
        .px(px(18.))
        .py(px(10.));
    if examples.is_empty() {
        body = body.child(
            col()
                .flex_1()
                .h_full()
                .min_h(px(360.))
                .items_center()
                .justify_center()
                .gap(px(6.))
                .child(icon(Ic::Package, t.text_faint, 22.))
                .child(semibold("暂无响应示例", 13., t.text_2))
                .child(
                    div().max_w(px(420.)).child(paragraph(
                        "执行请求成功后，在响应工具栏点击保存示例按钮（盒子图标），即可将该响应保存为当前请求的示例；每个请求最多保存 20 个示例，可在此切换查看、重命名或删除。",
                        10.5,
                        t.text_muted,
                    )),
                ),
        );
    } else {
        let mut list = col()
            .id("examples-list-scroll")
            .flex_none()
            .w(px(250.))
            .max_h(px(470.))
            .gap(px(6.))
            .overflow_y_scroll();
        for (idx, example) in examples.iter().enumerate() {
            let active = app.selected_example.as_deref() == Some(example.id.as_str());
            let id = example.id.clone();
            let (status_fg, status_bg) = if (200..300).contains(&example.status) {
                (t.ok_text, t.ok_soft)
            } else if example.status >= 400 {
                (t.danger_text, t.danger_soft)
            } else {
                (t.text_muted, t.panel_2)
            };
            let preview = body_preview(&example.body_text, 28);
            let mut item = row()
                .id(SharedString::from(format!("example-item-{idx}")))
                .w_full()
                .flex_none()
                .items_start()
                .gap(px(7.))
                .p(px(8.))
                .rounded(px(8.))
                .border_1()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.select_example(&id, window, cx)
                }))
                .child(
                    div()
                        .flex_none()
                        .mt(px(1.))
                        .h(px(18.))
                        .px(px(5.))
                        .rounded(px(5.))
                        .bg(status_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(mono(example.status.to_string(), 9.5, status_fg, FontWeight::BOLD)),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(raw_semibold(example.name.clone(), 11.5, t.text).truncate())
                        .child(normal(
                            format!("{} ms · {}", example.elapsed_ms, example.saved_at),
                            9.5,
                            t.text_faint,
                        ))
                        .child(
                            div()
                                .min_w(px(0.))
                                .child(paragraph(
                                    if preview.is_empty() {
                                        "（空响应体）".to_string()
                                    } else {
                                        preview
                                    },
                                    9.5,
                                    t.text_muted,
                                )),
                        ),
                );
            item = if active {
                item.bg(t.accent_soft).border_color(t.accent_line)
            } else {
                item.bg(t.panel_2)
                    .border_color(t.line)
                    .hover(move |s| s.border_color(t.accent_line))
            };
            list = list.child(item);
        }
        body = body.child(list);

        let detail: AnyElement = if let Some(example) = selected {
            let (tone, ic, pill_label) = if (200..300).contains(&example.status) {
                (
                    Tone::Ok,
                    Ic::Check,
                    format!("{} {}", example.status, example.status_text),
                )
            } else if example.status >= 400 {
                (
                    Tone::Danger,
                    Ic::Alert,
                    format!("{} {}", example.status, example.status_text),
                )
            } else {
                (
                    Tone::Neutral,
                    Ic::Info,
                    format!("{} {}", example.status, example.status_text),
                )
            };
            let name_input = Input::new(&app.example_name_input)
                .appearance(false)
                .bordered(false)
                .focus_bordered(false)
                .h(px(30.))
                .w_full()
                .text_size(px(12.))
                .text_color(t.text);
            let mut header_lines = col()
                .id("example-headers-scroll")
                .max_h(px(96.))
                .overflow_y_scroll()
                .gap(px(3.));
            if example.headers.is_empty() {
                header_lines = header_lines.child(normal("无响应头", 10.5, t.text_faint));
            } else {
                for (name, value) in &example.headers {
                    header_lines = header_lines.child(paragraph(
                        format!("{name}: {value}"),
                        10.5,
                        t.text_2,
                    ).font_family(mono_family()));
                }
            }
            let mut detail_actions = row()
                .gap(px(8.))
                .child(
                    button(
                        &t,
                        BtnKind::DangerSoft,
                        Some(Ic::Trash),
                        "删除示例",
                        28.,
                        true,
                    )
                    .id("examples-delete")
                    .on_click(cx.listener({
                        let id = example.id.clone();
                        move |this, _, window, cx| this.delete_example(&id, window, cx)
                    })),
                );
            if example.body_clipped {
                detail_actions = detail_actions.child(normal(
                    format!(
                        "响应体超过上限，已截断保存（最多 {} 字符）",
                        crate::app::RESPONSE_EXAMPLE_BODY_LIMIT
                    ),
                    10.,
                    t.warn_text,
                ));
            }
            col()
                .flex_1()
                .min_w(px(0.))
                .max_h(px(470.))
                .gap(px(9.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(
                            row()
                                .flex_1()
                                .min_w(px(0.))
                                .h(px(32.))
                                .px(px(10.))
                                .rounded(px(8.))
                                .bg(t.input)
                                .border_1()
                                .border_color(t.line)
                                .child(div().flex_1().min_w(px(0.)).child(name_input)),
                        )
                        .child(
                            button(&t, BtnKind::Secondary, Some(Ic::Check), "保存名称", 32., true)
                                .id("examples-rename")
                                .on_click(cx.listener(|this, _, _, cx| this.rename_example(cx))),
                        ),
                )
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(6.))
                        .child(pill(&t, tone, Some(ic), pill_label))
                        .child(tag(
                            &t,
                            t.text_muted,
                            t.panel_2,
                            format!("耗时 {} ms", example.elapsed_ms),
                        ))
                        .child(tag(
                            &t,
                            t.text_muted,
                            t.panel_2,
                            format!("保存于 {}", example.saved_at),
                        ))
                        .child(tag(
                            &t,
                            t.text_muted,
                            t.panel_2,
                            format!("{} 字符", example.body_text.chars().count()),
                        )),
                )
                .child(
                    col()
                        .gap(px(4.))
                        .child(semibold(
                            format!("响应头（{}）", example.headers.len()),
                            11.5,
                            t.text_2,
                        ))
                        .child(
                            div()
                                .w_full()
                                .p(px(8.))
                                .rounded(px(8.))
                                .bg(t.bg_2)
                                .border_1()
                                .border_color(t.line)
                                .child(header_lines),
                        ),
                )
                .child(
                    col()
                        .flex_1()
                        .min_h(px(0.))
                        .gap(px(4.))
                        .child(semibold(
                            format!("响应体（{} 字符）", example.body_text.chars().count()),
                            11.5,
                            t.text_2,
                        ))
                        .child(
                            div()
                                .id("example-body-scroll")
                                .w_full()
                                .flex_1()
                                .min_h(px(120.))
                                .max_h(px(230.))
                                .overflow_y_scroll()
                                .p(px(10.))
                                .rounded(px(9.))
                                .bg(t.code_bg)
                                .border_1()
                                .border_color(t.line)
                                .child(
                                    paragraph(example.body_text.clone(), 11., t.code_fg)
                                        .font_family(mono_family())
                                        .line_height(relative(1.45)),
                                ),
                        ),
                )
                .child(detail_actions)
                .into_any_element()
        } else {
            col()
                .flex_1()
                .items_center()
                .justify_center()
                .child(normal("请选择左侧示例查看详情", 11.5, t.text_faint))
                .into_any_element()
        };
        body = body.child(detail);
    }

    let footer = row()
        .justify_between()
        .gap(px(8.))
        .px(px(18.))
        .pt(px(10.))
        .pb(px(14.))
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                "响应示例与请求一起保存在 state.json，随 WebDAV 同步与 .apilogue 数据包保存；保存时仅保留状态码、响应头、响应体、耗时与时间。",
                10.,
                t.text_faint,
            )),
        )
        .child(
            button(&t, BtnKind::Ghost, None, "关闭", 32., true)
                .id("examples-close")
                .on_click(cx.listener(|this, _, _, cx| this.close_examples(cx))),
        );

    let panel = col()
        .w(px(920.))
        .max_h(px(640.))
        .rounded(px(14.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, _, cx| cx.stop_propagation()),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|_, _, _, cx| cx.stop_propagation()),
        )
        .child(header)
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(body)
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(footer);

    div()
        .id("examples-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_examples(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_examples(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}
