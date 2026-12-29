//! Response comparison modal (RES-20): field-level JSON diff between two
//! saved snapshots / the current response, with a text line-diff fallback.

use crate::app::{
    diff_response_bodies, ApilogueApp, CompareSide, DiffEntry, DiffKind, ResponseDiff,
    ResponseState,
};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::human_size;
use gpui_kit::*;
use crate::scale::px;

fn snippet(text: &str, max_chars: usize) -> String {
    text.chars()
        .take(max_chars)
        .collect::<String>()
        .replace('\n', " ")
        .replace('\r', " ")
}

fn compare_picker_button(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: &'static str,
    side_label: &'static str,
    value: String,
    side: CompareSide,
) -> AnyElement {
    let has_value = value != "未选择";
    row()
        .id(id)
        .flex_1()
        .min_w(px(0.))
        .h(px(34.))
        .px(px(10.))
        .gap(px(7.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel_2))
        .on_click(cx.listener(move |this, _, _, cx| this.open_compare_picker(side, cx)))
        .child(normal(side_label, 10., t.text_faint))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .child(if has_value {
                    semibold(value, 11.5, t.text).truncate()
                } else {
                    normal(value, 11.5, t.text_faint)
                }),
        )
        .child(icon(Ic::ChevDown, t.text_faint, 11.))
        .into_any_element()
}

fn compare_picker_view(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    side: CompareSide,
) -> AnyElement {
    let side_label = match side {
        CompareSide::Left => "基准响应（A）",
        CompareSide::Right => "对比响应（B）",
    };
    let selected = match side {
        CompareSide::Left => app.compare_left.as_deref(),
        CompareSide::Right => app.compare_right.as_deref(),
    };

    let mut options = col().w_full().gap(px(2.)).py(px(4.));
    if let ResponseState::Success(data) = &app.response {
        let active = selected == Some("current");
        options = options.child(
            row()
                .id("compare-opt-current")
                .h(px(54.))
                .px(px(10.))
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(if active {
                    t.accent_line
                } else {
                    rgba(0x00000000)
                })
                .bg(if active {
                    t.accent_soft
                } else {
                    rgba(0x00000000)
                })
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_compare_source(side, "current".to_string(), cx)
                }))
                .child(icon(
                    Ic::File,
                    if active { t.accent_text } else { t.text_faint },
                    13.,
                ))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(semibold(
                            format!("当前响应 · HTTP {}", data.status),
                            12.,
                            t.text,
                        ))
                        .child(
                            div().min_w(px(0.)).overflow_hidden().child(
                                normal(
                                    format!(
                                        "{} · {}",
                                        human_size(data.body_bytes_len),
                                        snippet(&data.body_text, 48)
                                    ),
                                    10.5,
                                    t.text_muted,
                                )
                                .truncate(),
                            ),
                        ),
                )
                .child(icon(
                    Ic::Check,
                    if active {
                        t.accent_text
                    } else {
                        rgba(0x00000000)
                    },
                    12.,
                )),
        );
    }
    for snap in &app.snapshots {
        let id_select = snap.id.clone();
        let active = selected == Some(snap.id.as_str());
        options = options.child(
            row()
                .id(SharedString::from(format!("compare-opt-{}", snap.id)))
                .h(px(54.))
                .px(px(10.))
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(if active {
                    t.accent_line
                } else {
                    rgba(0x00000000)
                })
                .bg(if active {
                    t.accent_soft
                } else {
                    rgba(0x00000000)
                })
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_compare_source(side, id_select.clone(), cx)
                }))
                .child(icon(
                    Ic::Camera,
                    if active { t.accent_text } else { t.text_faint },
                    13.,
                ))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(
                            div().min_w(px(0.)).overflow_hidden().child(
                                semibold(
                                    format!("快照 · {} · {}", snap.name, snap.response.status),
                                    12.,
                                    t.text,
                                )
                                .truncate(),
                            ),
                        )
                        .child(
                            div().min_w(px(0.)).overflow_hidden().child(
                                normal(
                                    format!(
                                        "{} · {} · {}",
                                        snap.saved_at,
                                        human_size(snap.response.body_bytes_len),
                                        snippet(&snap.response.body_text, 48)
                                    ),
                                    10.5,
                                    t.text_muted,
                                )
                                .truncate(),
                            ),
                        ),
                )
                .child(icon(
                    Ic::Check,
                    if active {
                        t.accent_text
                    } else {
                        rgba(0x00000000)
                    },
                    12.,
                )),
        );
    }

    let has_options =
        matches!(app.response, ResponseState::Success(_)) || !app.snapshots.is_empty();
    let content: AnyElement = if has_options {
        div()
            .id("compare-picker-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .child(options)
            .into_any_element()
    } else {
        col()
            .flex_1()
            .min_h(px(0.))
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(icon(Ic::Diff, t.text_faint, 20.))
            .child(normal(
                "还没有可对比的响应：先发送请求或保存快照",
                11.5,
                t.text_faint,
            ))
            .into_any_element()
    };

    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .child(
            row()
                .px(px(14.))
                .pt(px(8.))
                .pb(px(6.))
                .gap(px(8.))
                .items_center()
                .child(icon(Ic::Diff, t.accent_text, 13.))
                .child(semibold(format!("选择{side_label}"), 12., t.text_2))
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Secondary, None, "返回对比", 28., true)
                        .id("compare-picker-back")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_compare_picker(cx))),
                ),
        )
        .child(div().mx(px(14.)).h(px(1.)).bg(t.line))
        .child(content)
        .into_any_element()
}

fn value_block(
    t: &Tokens,
    label: &'static str,
    value: &str,
    fg: Rgba,
    bg: Rgba,
) -> AnyElement {
    col()
        .w_full()
        .min_w(px(0.))
        .gap(px(3.))
        .child(normal(label, 9.5, t.text_faint))
        .child(
            div()
                .w_full()
                .min_w(px(0.))
                .p(px(7.))
                .rounded(px(6.))
                .bg(bg)
                .border_1()
                .border_color(t.line)
                .child(
                    paragraph(value.to_string(), 11., fg)
                        .font_family(mono_family())
                        .w_full()
                        .min_w(px(0.))
                        .line_height(relative(1.45)),
                ),
        )
        .into_any_element()
}

fn diff_entry_row(t: &Tokens, entry: &DiffEntry, idx: usize) -> AnyElement {
    let (marker, marker_fg, marker_bg) = match entry.kind {
        DiffKind::Added => ("+", t.ok_text, t.ok_soft),
        DiffKind::Removed => ("-", t.danger_text, t.danger_soft),
        DiffKind::Changed => ("~", t.warn_text, t.warn_soft),
    };
    let mut card = col()
        .w_full()
        .min_w(px(0.))
        .p(px(8.))
        .gap(px(5.))
        .rounded(px(8.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .child(
            row()
                .gap(px(6.))
                .items_center()
                .child(
                    div()
                        .flex_none()
                        .w(px(18.))
                        .h(px(18.))
                        .rounded(px(5.))
                        .bg(marker_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(mono(marker, 11., marker_fg, FontWeight::BOLD)),
                )
                .child(mono(entry.path.clone(), 11.5, t.text, FontWeight::SEMIBOLD))
                .child(div().flex_1())
                .child(normal(format!("#{}", idx + 1), 9.5, t.text_faint)),
        );
    match entry.kind {
        DiffKind::Changed => {
            card = card.child(
                row()
                    .w_full()
                    .min_w(px(0.))
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div().flex_1().min_w(px(0.)).child(value_block(
                            t,
                            "A 基准原值",
                            entry.left.as_deref().unwrap_or(""),
                            t.danger_text,
                            t.danger_soft,
                        )),
                    )
                    .child(
                        div().flex_1().min_w(px(0.)).child(value_block(
                            t,
                            "B 对比新值",
                            entry.right.as_deref().unwrap_or(""),
                            t.ok_text,
                            t.ok_soft,
                        )),
                    ),
            );
        }
        DiffKind::Added => {
            card = card.child(value_block(
                t,
                "B 新增值",
                entry.right.as_deref().unwrap_or(""),
                t.ok_text,
                t.ok_soft,
            ));
        }
        DiffKind::Removed => {
            card = card.child(value_block(
                t,
                "A 已删除值",
                entry.left.as_deref().unwrap_or(""),
                t.danger_text,
                t.danger_soft,
            ));
        }
    }
    card.into_any_element()
}

fn compare_diff_view(t: &Tokens, diff: &ResponseDiff) -> AnyElement {
    let mut summary = row()
        .px(px(14.))
        .pb(px(8.))
        .gap(px(6.))
        .items_center();
    if diff.entries.is_empty() {
        summary = summary.child(pill(t, Tone::Ok, Some(Ic::Check), "未发现差异"));
    } else {
        if diff.added > 0 {
            summary = summary.child(pill(
                t,
                Tone::Ok,
                Some(Ic::Plus),
                format!("新增 {}", diff.added),
            ));
        }
        if diff.removed > 0 {
            summary = summary.child(pill(
                t,
                Tone::Danger,
                Some(Ic::Min),
                format!("删除 {}", diff.removed),
            ));
        }
        if diff.changed > 0 {
            summary = summary.child(pill(
                t,
                Tone::Warn,
                Some(Ic::Alert),
                format!("修改 {}", diff.changed),
            ));
        }
    }
    summary = summary
        .child(div().flex_1())
        .child(normal(
            format!("共 {} 处差异", diff.entries.len()),
            10.5,
            t.text_faint,
        ));

    let mut body = col().px(px(12.)).pb(px(10.)).gap(px(6.)).w_full();
    if let Some(note) = &diff.note {
        body = body.child(
            row()
                .px(px(8.))
                .py(px(6.))
                .gap(px(6.))
                .rounded(px(7.))
                .bg(t.warn_soft)
                .border_1()
                .border_color(alpha_hex(0xfbbf24, 0.3))
                .child(icon(Ic::Info, t.warn_text, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(note.clone(), 10.5, t.warn_text)),
                ),
        );
    }
    if diff.entries.is_empty() && diff.note.is_none() {
        body = body.child(
            col()
                .items_center()
                .py(px(42.))
                .gap(px(6.))
                .child(icon(Ic::Check, t.ok, 20.))
                .child(normal(
                    "两份响应的字段和值完全一致",
                    11.5,
                    t.text_faint,
                )),
        );
    }
    const MAX_SHOWN_ENTRIES: usize = 400;
    for (idx, entry) in diff.entries.iter().take(MAX_SHOWN_ENTRIES).enumerate() {
        body = body.child(diff_entry_row(t, entry, idx));
    }
    if diff.entries.len() > MAX_SHOWN_ENTRIES {
        body = body.child(
            row()
                .justify_center()
                .pt(px(4.))
                .child(normal(
                    format!(
                        "仅显示前 {MAX_SHOWN_ENTRIES} 处差异（共 {} 处）",
                        diff.entries.len()
                    ),
                    10.5,
                    t.text_faint,
                )),
        );
    }

    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .child(summary)
        .child(
            div()
                .id("compare-diff-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .child(body),
        )
        .into_any_element()
}

fn compare_main_view(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let left_label = app
        .compare_left
        .as_deref()
        .and_then(|id| app.comparison_source(id))
        .map(|(label, _)| label)
        .unwrap_or_else(|| "未选择".to_string());
    let right_label = app
        .compare_right
        .as_deref()
        .and_then(|id| app.comparison_source(id))
        .map(|(label, _)| label)
        .unwrap_or_else(|| "未选择".to_string());

    let toolbar = row()
        .px(px(14.))
        .pt(px(6.))
        .pb(px(8.))
        .gap(px(8.))
        .items_center()
        .child(compare_picker_button(
            t,
            cx,
            "compare-pick-left",
            "A 基准",
            left_label,
            CompareSide::Left,
        ))
        .child(
            div()
                .id("compare-swap")
                .flex_none()
                .size(px(28.))
                .rounded(px(7.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(|this, _, _, cx| this.swap_compare_sides(cx)))
                .child(icon(Ic::Swap, t.text_muted, 13.)),
        )
        .child(compare_picker_button(
            t,
            cx,
            "compare-pick-right",
            "B 对比",
            right_label,
            CompareSide::Right,
        ));

    let left_source = app
        .compare_left
        .as_deref()
        .and_then(|id| app.comparison_source(id));
    let right_source = app
        .compare_right
        .as_deref()
        .and_then(|id| app.comparison_source(id));

    let content: AnyElement = match (left_source, right_source) {
        (Some((_, left_body)), Some((_, right_body))) => {
            let diff = diff_response_bodies(&left_body, &right_body);
            compare_diff_view(t, &diff)
        }
        _ => col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(icon_box(Ic::Diff, t.text_faint, 22., 48., 12., t.panel_2))
            .child(semibold("请选择两份响应进行对比", 12.5, t.text_2))
            .child(
                div().max_w(px(390.)).child(paragraph(
                    "可对比当前响应与已保存快照，或两个快照。发送请求成功后点击响应工具栏的相机图标即可保存快照。",
                    11.,
                    t.text_faint,
                )),
            )
            .into_any_element(),
    };

    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .child(toolbar)
        .child(div().mx(px(14.)).h(px(1.)).bg(t.line))
        .child(content)
        .into_any_element()
}

/// Response comparison modal (RES-20).
pub fn compare_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Diff, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("响应对比", 14., t.text))
                        .child(normal(
                            "字段级对比两次响应的 JSON 字段；非 JSON 响应回退为文本行对比",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("compare-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_compare(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let body: AnyElement = if let Some(side) = app.compare_picking {
        compare_picker_view(app, &t, cx, side)
    } else {
        compare_main_view(app, &t, cx)
    };

    let footer = row()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(10.))
        .pb(px(12.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                "字段路径使用 JSONPath 风格（$ 为根）；仅列出新增 / 删除 / 修改的字段，相同字段不显示；对比仅针对响应体，不含状态码与 Headers。",
                10.5,
                t.text_faint,
            )),
        )
        .child(
            button(&t, BtnKind::Secondary, None, "关闭", 32., false)
                .id("compare-close")
                .on_click(cx.listener(|this, _, _, cx| this.close_compare(cx))),
        );

    let panel = col()
        .w(px(960.))
        .h(px(640.))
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
        .child(body)
        .child(footer);

    div()
        .id("compare-backdrop")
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
                this.close_compare(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_compare(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}
