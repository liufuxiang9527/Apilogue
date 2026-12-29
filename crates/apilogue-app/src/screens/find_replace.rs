//! Cross-collection find & replace modal (COL-14).
//!
//! Searches collection / folder / request names, URLs, Headers, request
//! bodies, Pre-request / Tests scripts, collection variables and environment
//! variables, previews every match and replaces all occurrences at once.

use crate::app::{
    find_replace_matches_checked, ApilogueApp, FindCategory, FindMatch,
};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use crate::scale::px;

const MAX_FIND_PREVIEW: usize = 200;

fn category_caption(category: FindCategory) -> &'static str {
    category.label()
}

fn category_colors(t: &Tokens, category: FindCategory) -> (Rgba, Rgba) {
    match category {
        FindCategory::Name => (t.accent_text, t.accent_soft),
        FindCategory::Url => (t.ok_text, t.ok_soft),
        FindCategory::Headers | FindCategory::Body => (t.text_2, t.panel_2),
        FindCategory::Script => (t.warn_text, t.warn_soft),
        FindCategory::Variable => (t.accent_text, t.panel_2),
    }
}

fn match_row(
    t: &Tokens,
    idx: usize,
    m: &FindMatch,
) -> AnyElement {
    let (cat_fg, cat_bg) = category_colors(t, m.category);
    let snippet_before = m.snippet_before.clone();
    let snippet_match = m.matched_text.clone();
    let snippet_after = m.snippet_after.clone();
    row()
        .id(SharedString::from(format!("find-match-{idx}")))
        .items_start()
        .w_full()
        .px(px(10.))
        .py(px(7.))
        .gap(px(10.))
        .rounded(px(7.))
        .hover(move |s| s.bg(t.panel_2))
        .child(
            div()
                .flex_none()
                .w(px(64.))
                .child(tag(t, cat_fg, cat_bg, category_caption(m.category))),
        )
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(
                    row()
                        .min_w(px(0.))
                        .gap(px(6.))
                        .child(normal(m.field_label.clone(), 10.5, t.text_muted))
                        .child(
                            div().flex_1().min_w(px(0.)).overflow_hidden().child(
                                mono(
                                    m.location.clone(),
                                    10.5,
                                    t.text_faint,
                                    FontWeight::MEDIUM,
                                )
                                .truncate(),
                            ),
                        ),
                )
                .child(
                    row()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(normal(snippet_before, 11.5, t.text_muted))
                        .child(semibold(
                            snippet_match,
                            11.5,
                            cat_fg,
                        ))
                        .child(normal(snippet_after, 11.5, t.text_muted)),
                ),
        )
        .into_any_element()
}

fn field_box(
    t: &Tokens,
    ic: Ic,
    input: AnyElement,
) -> AnyElement {
    row()
        .w_full()
        .h(px(36.))
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(icon(ic, t.text_muted, 14.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .flex()
                .items_center()
                .child(input),
        )
        .into_any_element()
}

pub fn find_replace_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let query = app.find_query_input.read(cx).value().to_string();
    let matches_result: Result<Vec<FindMatch>, String> = if query.is_empty() {
        Ok(Vec::new())
    } else {
        find_replace_matches_checked(
            &app.collections,
            &app.environments,
            &app.globals,
            &query,
            app.find_case_sensitive,
            app.find_regex,
        )
    };
    let regex_error = matches_result.as_ref().err().cloned();
    let matches: Vec<FindMatch> = matches_result.unwrap_or_default();

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(
                    Ic::Search,
                    t.accent_text,
                    16.,
                    32.,
                    9.,
                    t.accent_soft,
                ))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("跨集合查找与替换", 14., t.text))
                        .child(normal(
                            "查找并替换集合 / 文件夹 / 请求名称、URL、Headers、Body、脚本与变量",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("find-replace-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_find_replace(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let query_input = Input::new(&app.find_query_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(30.))
        .w_full()
        .text_size(px(12.5))
        .text_color(t.text);
    let replace_input = Input::new(&app.find_replace_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(30.))
        .w_full()
        .text_size(px(12.5))
        .text_color(t.text);

    let case_button = button(
        &t,
        if app.find_case_sensitive {
            BtnKind::Soft
        } else {
            BtnKind::Secondary
        },
        if app.find_case_sensitive {
            Some(Ic::Check)
        } else {
            None
        },
        "区分大小写",
        32.,
        false,
    )
    .id("find-replace-case")
    .on_click(cx.listener(|this, _, _, cx| this.toggle_find_case_sensitive(cx)));

    let regex_button = button(
        &t,
        if app.find_regex {
            BtnKind::Soft
        } else {
            BtnKind::Secondary
        },
        if app.find_regex {
            Some(Ic::Check)
        } else {
            None
        },
        ".* 正则",
        32.,
        false,
    )
    .id("find-replace-regex")
    .on_click(cx.listener(|this, _, _, cx| this.toggle_find_regex(cx)));

    let form = col()
        .w_full()
        .gap(px(10.))
        .child(
            col()
                .gap(px(5.))
                .child(normal("查找内容", 10.5, t.text_muted))
                .child(field_box(&t, Ic::Search, query_input.into_any_element())),
        )
        .child(
            col()
                .gap(px(5.))
                .child(normal("替换为（留空则删除匹配内容）", 10.5, t.text_muted))
                .child(field_box(
                    &t,
                    Ic::Pencil,
                    replace_input.into_any_element(),
                )),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(case_button)
                .child(regex_button)
                .child(div().flex_1())
                .child(
                    div()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(
                            normal(
                                if app.find_regex {
                                    "正则模式：替换支持 $1 / ${name} 捕获组与 $$ 字面量。"
                                } else {
                                    "Secret 变量值不参与查找与替换；仅写入本地持久配置，不改历史 / 快照 / 草稿。"
                                },
                                10.5,
                                t.text_faint,
                            )
                            .truncate(),
                        ),
                ),
        );

    let feedback: Option<AnyElement> =
        app.find_feedback.as_ref().map(|(ok, message)| {
            let (fg, bg, border, ic) = if *ok {
                (t.ok_text, t.ok_soft, alpha_hex(0x34d399, 0.28), Ic::Check)
            } else {
                (
                    t.danger_text,
                    t.danger_soft,
                    alpha_hex(0xf87171, 0.28),
                    Ic::Alert,
                )
            };
            row()
                .w_full()
                .px(px(10.))
                .py(px(7.))
                .gap(px(7.))
                .rounded(px(7.))
                .bg(bg)
                .border_1()
                .border_color(border)
                .child(icon(ic, fg, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(message.clone(), 11., fg)),
                )
                .into_any_element()
        });

    let summary: AnyElement = if query.is_empty() {
        row()
            .gap(px(8.))
            .items_center()
            .child(icon(Ic::Info, t.text_faint, 12.))
            .child(normal(
                "输入关键字后将在工作区实时统计匹配数量（支持中文与空格，按字面量匹配）。",
                10.5,
                t.text_faint,
            ))
            .into_any_element()
    } else if let Some(err) = regex_error.clone() {
        row()
            .w_full()
            .gap(px(8.))
            .items_center()
            .child(icon(Ic::Alert, t.danger_text, 13.))
            .child(
                div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    normal(err, 11., t.danger_text).truncate(),
                ),
            )
            .into_any_element()
    } else if matches.is_empty() {
        row()
            .gap(px(8.))
            .items_center()
            .child(icon(Ic::Search, t.text_faint, 13.))
            .child(normal(
                if app.find_case_sensitive {
                    "没有匹配项（区分大小写已开启）"
                } else {
                    "没有匹配项"
                },
                11.,
                t.text_faint,
            ))
            .into_any_element()
    } else {
        row()
            .gap(px(8.))
            .items_center()
            .child(pill(
                &t,
                Tone::Ok,
                Some(Ic::Search),
                format!("{} 处匹配", matches.len()),
            ))
            .child(icon(Ic::ArrowRight, t.text_faint, 11.))
            .child(normal(
                format!("替换为「{}」", app.find_replace_input.read(cx).value()),
                10.5,
                t.text_muted,
            ))
            .into_any_element()
    };

    let mut list = col()
        .id("find-replace-results")
        .w_full()
        .max_h(px(282.))
        .overflow_y_scroll()
        .gap(px(1.));
    if matches.is_empty() {
        list = list.child(
            col()
                .w_full()
                .items_center()
                .py(px(34.))
                .gap(px(6.))
                .child(icon(
                    if query.is_empty() { Ic::Search } else { Ic::Info },
                    t.text_faint,
                    20.,
                ))
                .child(normal(
                    if query.is_empty() {
                        "开始查找后，这里会列出每一条匹配及所在位置"
                    } else if regex_error.is_some() {
                        "请检查正则表达式语法（括号、方括号或转义是否完整）"
                    } else {
                        "尝试更换关键字，或关闭「区分大小写」"
                    },
                    11.5,
                    t.text_faint,
                ))
                .child(normal(
                    "覆盖范围：集合与文件夹名称、请求名称 / URL / Headers / Body / 脚本、集合 / 环境 / 全局变量",
                    10.5,
                    t.text_muted,
                )),
        );
    } else {
        for (idx, m) in matches.iter().take(MAX_FIND_PREVIEW).enumerate() {
            list = list.child(match_row(&t, idx, m));
        }
        if matches.len() > MAX_FIND_PREVIEW {
            list = list.child(
                row()
                    .w_full()
                    .justify_center()
                    .py(px(8.))
                    .child(normal(
                        format!(
                            "仅预览前 {} 处匹配，共 {} 处；全部替换仍会处理所有匹配",
                            MAX_FIND_PREVIEW,
                            matches.len()
                        ),
                        10.5,
                        t.text_faint,
                    )),
            );
        }
    }

    let apply_label = if matches.is_empty() {
        "全部替换".to_string()
    } else {
        format!("全部替换（{} 处）", matches.len())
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
            div().flex_1().min_w(px(0.)).child(
                paragraph(
                    if regex_error.is_some() {
                        "请先修正正则表达式后再替换；Esc 关闭弹窗。"
                    } else if app.find_regex {
                        "Enter 立即替换 · Esc 关闭 · Ctrl+Shift+F 再次打开；正则模式支持 $1 / ${name} 捕获组。"
                    } else {
                        "Enter 立即替换 · Esc 关闭 · Ctrl+Shift+F 再次打开；切换「.* 正则」可启用捕获组替换。"
                    },
                    10.5,
                    t.text_faint,
                ),
            ),
        )
        .child(
            row()
                .flex_none()
                .gap(px(8.))
                .child(
                    button(&t, BtnKind::Secondary, None, "关闭", 32., false)
                        .id("find-replace-close")
                        .on_click(cx.listener(|this, _, _, cx| this.close_find_replace(cx))),
                )
                .child(
                    button(&t, BtnKind::Primary, None, &apply_label, 32., false)
                        .id("find-replace-apply")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.apply_find_replace(window, cx)
                        })),
                ),
        );

    let mut body = col()
        .w_full()
        .gap(px(10.))
        .px(px(16.))
        .pt(px(4.))
        .pb(px(12.))
        .child(form);
    if let Some(feedback) = feedback {
        body = body.child(feedback);
    }
    body = body
        .child(
            row()
                .w_full()
                .min_h(px(26.))
                .items_center()
                .child(div().flex_1().min_w(px(0.)).child(summary)),
        )
        .child(
            div()
                .w_full()
                .rounded(px(9.))
                .bg(t.bg_2)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(list),
        );

    let panel = col()
        .w(px(820.))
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
        .id("find-replace-backdrop")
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
                this.close_find_replace(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_find_replace(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}
