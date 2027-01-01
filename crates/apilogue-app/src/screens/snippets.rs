//! Code snippet modal (REQ-20).
//!
//! Generates runnable code for the current request in Rust (reqwest),
//! JavaScript (fetch / axios), Python (requests), Go (net/http) and Java
//! (OkHttp). Variables, path variables and auth are resolved before codegen.

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::SnippetLanguage;
use gpui_kit::*;
use crate::scale::px;

pub fn snippet_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;

    // Header -----------------------------------------------------------------
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .gap(px(12.))
        .child(
            row()
                .min_w(px(0.))
                .gap(px(10.))
                .child(icon_box(
                    Ic::Code,
                    t.accent_text,
                    16.,
                    32.,
                    9.,
                    t.accent_soft,
                ))
                .child(
                    col()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(bold("生成代码片段", 14., t.text))
                                .child(tag(
                                    &t,
                                    t.accent_text,
                                    t.accent_soft,
                                    app.snippet_language.label(),
                                )),
                        )
                        .child(normal(
                            "按当前请求生成可直接运行的代码：变量已解析、路径变量与授权已注入",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("snippets-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_snippets(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    // Language chips ---------------------------------------------------------
    let mut langs = row().px(px(16.)).pb(px(10.)).gap(px(6.)).flex_wrap();
    for lang in SnippetLanguage::ALL {
        let active = app.snippet_language == lang;
        let label = lang.label();
        let mut chip = row()
            .id(SharedString::from(format!(
                "snippet-lang-{}",
                lang.id()
            )))
            .h(px(30.))
            .px(px(10.))
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .border_color(if active { t.accent_line } else { t.line })
            .bg(if active { t.accent_soft } else { t.panel })
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2));
        if active {
            chip = chip.child(icon(Ic::Check, t.accent_text, 11.));
        }
        chip = chip
            .child(if active {
                semibold(label, 11.5, t.accent_text)
            } else {
                normal(label, 11.5, t.text_muted)
            })
            .on_click(cx.listener(move |this, _, _, cx| this.set_snippet_language(lang, cx)));
        langs = langs.child(chip);
    }

    // Warnings ---------------------------------------------------------------
    let warnings_block: Option<AnyElement> = if app.snippet_warnings.is_empty() {
        None
    } else {
        let message = format!(
            "{}（未定义变量按原样保留占位符）",
            app.snippet_warnings.join("；")
        );
        Some(
            row()
                .mx(px(16.))
                .mb(px(10.))
                .px(px(10.))
                .py(px(8.))
                .gap(px(7.))
                .rounded(px(8.))
                .bg(t.warn_soft)
                .border_1()
                .border_color(alpha_hex(0xfbbf24, 0.28))
                .child(icon(Ic::Alert, t.warn_text, 13.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(message, 10.5, t.warn_text)),
                )
                .into_any_element(),
        )
    };

    // Code preview -----------------------------------------------------------
    let mut code_col = col().py(px(10.));
    let line_count = app.snippet_code.lines().count();
    if line_count == 0 {
        code_col = code_col.child(
            pad_left(normal("当前没有可生成的代码", 12., t.text_faint), 12.),
        );
    } else {
        let code_size = app.code_font_size as f32;
        for (index, line) in app.snippet_code.lines().enumerate() {
            code_col = code_col.child(
                row()
                    .flex_none()
                    .min_h(px((code_size * 1.55).max(20.)))
                    .gap(px(12.))
                    .items_start()
                    .child(
                        div().w(px(34.)).flex_none().child(mono(
                            (index + 1).to_string(),
                            (code_size - 1.5).max(9.),
                            t.text_faint,
                            FontWeight::NORMAL,
                        )),
                    )
                    .child(
                        div().flex_none().child(mono(
                            line.to_string(),
                            code_size,
                            t.code_fg,
                            FontWeight::NORMAL,
                        )),
                    ),
            );
        }
    }
    let code_panel = col()
        .mx(px(16.))
        .mb(px(10.))
        .rounded(px(10.))
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(
            row()
                .h(px(30.))
                .px(px(10.))
                .gap(px(6.))
                .bg(t.bg_2)
                .border_b_1()
                .border_color(t.line)
                .child(icon(Ic::Terminal, t.text_faint, 11.))
                .child(normal("代码预览", 10.5, t.text_faint))
                .child(div().flex_1())
                .child(normal(
                    format!("{} 行 · 只读，可复制", line_count),
                    10.,
                    t.text_faint,
                )),
        )
        .child(
            div()
                .id("snippet-code-scroll")
                .max_h(px(390.))
                .overflow_y_scroll()
                .overflow_x_scroll()
                .child(code_col),
        );

    // Footer -----------------------------------------------------------------
    let copy_label = if app.snippet_copied {
        "已复制"
    } else {
        "复制代码"
    };
    let footer = row()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(2.))
        .pb(px(12.))
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                "提示：代码中的 URL / Headers / Body / 授权按当前环境变量解析并合并；文件字段使用当前选择的本机路径。",
                10.,
                t.text_faint,
            )),
        )
        .child(
            row()
                .flex_none()
                .gap(px(8.))
                .child(
                    button(
                        &t,
                        BtnKind::Primary,
                        Some(if app.snippet_copied {
                            Ic::Check
                        } else {
                            Ic::Copy
                        }),
                        copy_label,
                        32.,
                        false,
                    )
                    .id("snippets-copy")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_snippet(cx))),
                )
                .child(
                    button(&t, BtnKind::Secondary, None, "关闭", 32., false)
                        .id("snippets-close")
                        .on_click(cx.listener(|this, _, _, cx| this.close_snippets(cx))),
                ),
        );

    let mut panel = col()
        .id("snippets-panel")
        .role(Role::Dialog)
        .aria_label(crate::i18n::tr("生成代码片段"))
        .w(px(920.))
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
        .child(langs);
    if let Some(warnings) = warnings_block {
        panel = panel.child(warnings);
    }
    let panel = panel.child(code_panel).child(footer);

    div()
        .id("snippets-backdrop")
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
                this.close_snippets(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_snippets(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}

fn pad_left(el: Div, px_value: f32) -> Div {
    row().pl(px(px_value)).child(el)
}
