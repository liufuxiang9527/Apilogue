//! 集合文档预览与导出（MOCK-04 / MOCK-05）。

use crate::app::ApilogueApp;
use crate::docs::{
    auth_type_label, child_folders, requests_in_folder, root_folders,
};
use crate::icons::{icon, Ic};
use crate::screens::workspace::markdown_preview;
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::parse_markdown;
use apilogue_storage::{CollectionData, FolderData, RequestData};
use gpui_kit::*;
use crate::scale::px;
use std::collections::BTreeSet;

fn description_view(t: &Tokens, text: &str, empty_label: &'static str) -> AnyElement {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        row()
            .gap(px(5.))
            .child(icon(Ic::Info, t.text_faint, 10.))
            .child(normal(empty_label, 10., t.text_faint))
            .into_any_element()
    } else {
        let blocks = parse_markdown(trimmed);
        div()
            .w_full()
            .min_w(px(0.))
            .child(markdown_preview(t, &blocks))
            .into_any_element()
    }
}

fn ui_method(method: &str) -> Method {
    match method.trim().to_ascii_uppercase().as_str() {
        "POST" => Method::Post,
        "PUT" => Method::Put,
        "PATCH" => Method::Patch,
        "DELETE" | "DEL" => Method::Del,
        "WS" => Method::Ws,
        _ => Method::Get,
    }
}

fn request_doc_card(request: &RequestData, t: &Tokens) -> AnyElement {
    let method = ui_method(&request.method);
    let name = if request.name.trim().is_empty() {
        "未命名请求".to_string()
    } else {
        request.name.trim().to_string()
    };
    col()
        .w_full()
        .gap(px(6.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(
            row()
                .gap(px(8.))
                .child(method_tag(t, method, 20., 40., 9.5))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(semibold(name, 12., t.text).truncate()),
                ),
        )
        .child(
            row()
                .items_start()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(request.url.clone(), 10.5, t.text_muted).font_family(mono_family())),
                )
                .child(
                    div()
                        .flex_none()
                        .child(normal(
                            format!("授权：{}", auth_type_label(&request.auth)),
                            10.,
                            t.text_faint,
                        )),
                ),
        )
        .child(description_view(t, &request.description, "未填写请求描述"))
        .into_any_element()
}

fn folder_section(
    collection: &CollectionData,
    folder: &FolderData,
    depth: usize,
    visited: &mut BTreeSet<String>,
    t: &Tokens,
) -> AnyElement {
    if !visited.insert(folder.id.clone()) {
        return div().into_any_element();
    }
    let name = if folder.name.trim().is_empty() {
        "未命名文件夹".to_string()
    } else {
        folder.name.trim().to_string()
    };
    let mut el = col()
        .w_full()
        .gap(px(8.))
        .p(px(11.))
        .rounded(px(10.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .child(
            row()
                .gap(px(6.))
                .child(icon(Ic::Folder, t.text_muted, 12.))
                .child(semibold(name, 12.5, t.text))
                .child(normal(
                    if depth == 0 {
                        "文件夹".to_string()
                    } else {
                        format!("子文件夹 · 第 {} 层", depth + 1)
                    },
                    10.,
                    t.text_faint,
                )),
        )
        .child(description_view(t, &folder.description, "未填写文件夹描述"));
    for child in child_folders(collection, &folder.id) {
        el = el.child(
            div()
                .w_full()
                .ml(px(8.))
                .child(folder_section(collection, child, depth + 1, visited, t)),
        );
    }
    for request in requests_in_folder(collection, Some(&folder.id)) {
        el = el.child(request_doc_card(request, t));
    }
    el.into_any_element()
}

pub fn collection_docs_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(collection) = app.docs_collection_id.as_deref().and_then(|id| {
        app.collections.iter().find(|c| c.id == id)
    }) else {
        return div().into_any_element();
    };
    let collection_name = if collection.name.trim().is_empty() {
        "未命名集合".to_string()
    } else {
        collection.name.trim().to_string()
    };
    let described = (if collection.description.trim().is_empty() { 0 } else { 1 })
        + collection
            .folders
            .iter()
            .filter(|folder| !folder.description.trim().is_empty())
            .count()
        + collection
            .requests
            .iter()
            .filter(|request| !request.description.trim().is_empty())
            .count();

    let header = row()
        .justify_between()
        .px(px(18.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::File, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("集合文档", 14., t.text))
                        .child(normal(
                            format!("{collection_name} · 描述汇总预览与 Markdown / HTML 导出"),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("docs-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_collection_docs(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let stats = row()
        .flex_wrap()
        .gap(px(6.))
        .px(px(18.))
        .pb(px(10.))
        .child(tag(
            &t,
            t.text_muted,
            t.panel_2,
            format!("{} 个请求", collection.requests.len()),
        ))
        .child(tag(
            &t,
            t.text_muted,
            t.panel_2,
            format!("{} 个文件夹", collection.folders.len()),
        ))
        .child(tag(
            &t,
            t.accent_text,
            t.accent_soft,
            format!("{described} 处描述"),
        ))
        .child(tag(
            &t,
            t.text_muted,
            t.panel_2,
            "凭据仅显示授权类型",
        ));

    let mut body = col()
        .w_full()
        .gap(px(12.))
        .child(
            col()
                .gap(px(5.))
                .child(bold(collection_name.clone(), 19., t.text))
                .child(normal(
                    "集合 / 文件夹 / 请求的描述按层级汇总；支持 Markdown 标题、列表、代码块与链接。",
                    10.5,
                    t.text_faint,
                ))
                .child(description_view(
                    &t,
                    &collection.description,
                    "未填写集合描述",
                )),
        );
    let mut visited = BTreeSet::new();
    for folder in root_folders(collection) {
        body = body.child(folder_section(collection, folder, 0, &mut visited, &t));
    }
    for folder in &collection.folders {
        if !visited.contains(&folder.id) {
            body = body.child(folder_section(collection, folder, 0, &mut visited, &t));
        }
    }
    let root_requests = requests_in_folder(collection, None);
    if !root_requests.is_empty() {
        if !collection.folders.is_empty() {
            body = body.child(semibold("根级请求", 13., t.text_2));
        }
        for request in root_requests {
            body = body.child(request_doc_card(request, &t));
        }
    }
    if collection.folders.is_empty()
        && collection.requests.is_empty()
        && collection.description.trim().is_empty()
    {
        body = body.child(normal("该集合暂无描述与请求。", 11.5, t.text_faint));
    }

    let scroll = div()
        .id("collection-docs-scroll")
        .flex_1()
        .min_h(px(0.))
        .max_h(px(560.))
        .overflow_y_scroll()
        .px(px(18.))
        .py(px(12.))
        .border_t_1()
        .border_b_1()
        .border_color(t.line)
        .child(body);

    let feedback: AnyElement = if let Some((ok, msg)) = &app.docs_feedback {
        let (ic, fg, bg) = if *ok {
            (Ic::Check, t.ok_text, t.ok_soft)
        } else {
            (Ic::Alert, t.danger_text, t.danger_soft)
        };
        row()
            .items_start()
            .gap(px(6.))
            .px(px(8.))
            .py(px(5.))
            .rounded(px(7.))
            .bg(bg)
            .child(icon(ic, fg, 11.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(msg.clone(), 10., fg)),
            )
            .into_any_element()
    } else {
        row()
            .gap(px(6.))
            .child(icon(Ic::Shield, t.text_faint, 11.))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    "导出文件不包含 Token / 密码 / API Key 值，仅显示授权类型与描述。",
                    10.,
                    t.text_faint,
                )),
            )
            .into_any_element()
    };

    let footer = row()
        .items_center()
        .gap(px(8.))
        .px(px(18.))
        .pt(px(10.))
        .pb(px(14.))
        .child(div().flex_1().min_w(px(0.)).child(feedback))
        .child(
            button(&t, BtnKind::Ghost, Some(Ic::Copy), "复制 Markdown", 32., true)
                .id("docs-copy-md")
                .on_click(cx.listener(|this, _, _, cx| this.copy_collection_docs_markdown(cx))),
        )
        .child(
            button(&t, BtnKind::Secondary, Some(Ic::Download), "导出 Markdown", 32., true)
                .id("docs-export-md")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.export_collection_docs_markdown(window, cx)
                })),
        )
        .child(
            button(&t, BtnKind::Primary, Some(Ic::File), "导出 HTML", 32., true)
                .id("docs-export-html")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.export_collection_docs_html(window, cx)
                })),
        )
        .child(
            button(&t, BtnKind::Ghost, None, "关闭", 32., true)
                .id("docs-close")
                .on_click(cx.listener(|this, _, _, cx| this.close_collection_docs(cx))),
        );

    let panel = col()
        .w(px(980.))
        .max_h(px(760.))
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
        .child(stats)
        .child(scroll)
        .child(footer);

    div()
        .id("collection-docs-backdrop")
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
                this.close_collection_docs(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_collection_docs(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}
