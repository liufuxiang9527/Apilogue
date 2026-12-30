//! Global search / command palette overlay (COL-09).
//!
//! Searches request names, methods, URLs, collections and folder paths,
//! environments, environment/global variable keys and built-in commands.

use crate::app::{ApilogueApp, SearchHit, SearchKind};
use crate::screens::workspace::ui_method;
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::Method as CoreMethod;
use crate::app::search_workspace;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use crate::scale::px;

fn result_icon(t: &Tokens, kind: SearchKind, method: Option<&str>) -> AnyElement {
    match kind {
        SearchKind::Request => {
            let m = method
                .and_then(CoreMethod::from_name)
                .map(ui_method)
                .unwrap_or(Method::Get);
            method_tag(t, m, 18., 38., 9.).into_any_element()
        }
        SearchKind::Environment => icon_box(Ic::Globe, t.accent_text, 13., 27., 7., t.accent_soft)
            .into_any_element(),
        SearchKind::Variable => {
            icon_box(Ic::Braces, t.warn_text, 13., 27., 7., t.panel_2).into_any_element()
        }
        SearchKind::Command => {
            icon_box(Ic::Command, t.text_muted, 13., 27., 7., t.panel_2).into_any_element()
        }
    }
}

pub fn search_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let query = app.search_input.read(cx).value().to_string();
    let hits: Vec<SearchHit> =
        search_workspace(&app.collections, &app.environments, &app.globals, &query);
    let selected = if hits.is_empty() {
        0
    } else {
        app.search_selected.min(hits.len() - 1)
    };

    let header = row()
        .flex_none()
        .h(px(48.))
        .px(px(14.))
        .gap(px(10.))
        .border_b_1()
        .border_color(t.line)
        .child(icon(Ic::Search, t.text_muted, 16.))
        .child(
            div().flex_1().min_w(px(0.)).child(
                Input::new(&app.search_input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .h(px(30.))
                    .w_full()
                    .text_size(px(13.))
                    .text_color(t.text),
            ),
        )
        .child(
            div()
                .id("search-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_search(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let mut list = col()
        .id("search-results-scroll")
        .w_full()
        .flex_1()
        .min_h(px(0.))
        .max_h(px(430.))
        .overflow_y_scroll()
        .track_scroll(&app.search_scroll_handle);
    if hits.is_empty() {
        let msg = if query.trim().is_empty() {
            "没有可用命令"
        } else {
            "没有匹配的请求、环境、变量或命令"
        };
        list = list.child(
            col()
                .w_full()
                .items_center()
                .py(px(42.))
                .gap(px(6.))
                .child(icon(Ic::Search, t.text_faint, 20.))
                .child(normal(msg, 12., t.text_faint))
                .child(normal("试试搜索 URL、方法、文件夹名、变量名或「运行器」", 10.5, t.text_muted)),
        );
    } else {
        for (idx, hit) in hits.iter().enumerate() {
            let action = hit.action.clone();
            let is_selected = idx == selected;
            let arrow_color = if is_selected {
                t.accent_text
            } else {
                t.text_faint
            };
            list = list.child(
                row()
                    .id(SharedString::from(format!("search-hit-{idx}")))
                    .role(Role::ListItem)
                    .aria_selected(is_selected)
                    .aria_label(format!("{} — {}", hit.title, hit.subtitle))
                    .h(px(46.))
                    .px(px(12.))
                    .gap(px(10.))
                    .border_1()
                    .border_color(if is_selected {
                        t.accent_line
                    } else {
                        rgba(0x00000000)
                    })
                    .bg(if is_selected {
                        t.accent_soft
                    } else {
                        rgba(0x00000000)
                    })
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        this.select_search_hit(idx, cx)
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_search_result(action.clone(), window, cx)
                    }))
                    .child(result_icon(&t, hit.kind, hit.method.as_deref()))
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(1.))
                            .child(semibold(hit.title.clone(), 12.5, t.text))
                            .child(
                                div().min_w(px(0.)).overflow_hidden().child(
                                    normal(hit.subtitle.clone(), 10.5, t.text_muted).truncate(),
                                ),
                            ),
                    )
                    .child(icon(Ic::ArrowRight, arrow_color, 12.)),
            );
        }
    }

    let empty_hint = if query.trim().is_empty() {
        "输入关键字开始搜索；↑↓ 选择 · Enter 执行 · Esc 关闭"
    } else {
        "↑↓ 选择 · Enter 打开选中项 · 点击结果跳转 · Esc 关闭"
    };
    let count_text = if hits.is_empty() {
        "0 个结果".to_string()
    } else {
        format!("{} / {} 个结果", selected + 1, hits.len())
    };
    let footer = row()
        .flex_none()
        .h(px(34.))
        .px(px(14.))
        .gap(px(8.))
        .border_t_1()
        .border_color(t.line)
        .child(icon(Ic::Info, t.text_faint, 12.))
        .child(normal(empty_hint, 10.5, t.text_faint))
        .child(div().flex_1())
        .child(normal(count_text, 10.5, t.text_faint));

    div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .pt(px(76.))
        .bg(rgba(0x040912b0))
        .child(
            col()
                .w(px(680.))
                .rounded(px(14.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(header)
                .child(list)
                .child(footer),
        )
        .into_any_element()
}
