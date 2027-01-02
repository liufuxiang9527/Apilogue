//! 集合文档预览与导出（MOCK-04 / MOCK-05）。

use crate::app::{ApilogueApp, DocsModalTab};
use crate::docs::{
    auth_type_label, child_folders, comments_for_collection, doc_comment_target_label,
    format_doc_comment_time, requests_in_folder, root_folders,
};
use crate::icons::{icon, Ic};
use crate::screens::workspace::markdown_preview;
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::parse_markdown;
use apilogue_storage::{CollectionData, DocCommentData, FolderData, RequestData};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::*;
use crate::scale::px;
use std::collections::BTreeSet;

fn docs_input(entity: &Entity<InputState>, t: &Tokens) -> Div {
    row()
        .h(px(30.))
        .px(px(8.))
        .rounded(px(7.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(
            Input::new(entity)
                .appearance(false)
                .bordered(false)
                .focus_bordered(false)
                .h(px(24.))
                .w_full()
                .text_size(px(11.5))
                .text_color(t.text),
        )
}

fn docs_textarea(entity: &Entity<TextareaState>, t: &Tokens, height: f32) -> Div {
    div()
        .w_full()
        .h(px(height))
        .rounded(px(7.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .px(px(8.))
        .py(px(5.))
        .child(
            Textarea::new(entity)
                .appearance(false)
                .bordered(false)
                .w_full()
                .h_full()
                .text_size(px(11.5))
                .font_family(mono_family())
                .text_color(t.text),
        )
}

fn docs_tab_chip(
    tab: DocsModalTab,
    label: String,
    active: bool,
    cx: &mut Context<ApilogueApp>,
    t: &Tokens,
) -> AnyElement {
    let t = *t;
    let base = row()
        .id(SharedString::from(format!(
            "docs-tab-{}",
            match tab {
                DocsModalTab::Document => "document",
                DocsModalTab::Comments => "comments",
            }
        )))
        .h(px(28.))
        .px(px(10.))
        .gap(px(5.))
        .rounded(px(7.))
        .border_1()
        .cursor_pointer();
    let styled = if active {
        base.bg(t.accent_soft)
            .border_color(t.accent_line)
            .child(icon(Ic::Check, t.accent_text, 10.))
            .child(normal(label, 11., t.accent_text))
    } else {
        base.bg(t.panel_2)
            .border_color(t.line)
            .hover(move |s| s.bg(t.panel_2))
            .child(normal(label, 11., t.text_muted))
    };
    styled
        .on_click(cx.listener(move |this, _, _, cx| this.set_docs_tab(tab, cx)))
        .into_any_element()
}

fn comment_target_chip(
    value: String,
    label: String,
    active: bool,
    cx: &mut Context<ApilogueApp>,
    t: &Tokens,
) -> AnyElement {
    let t = *t;
    let base = row()
        .id(SharedString::from(format!("docs-comment-target-{value}")))
        .h(px(24.))
        .px(px(8.))
        .rounded(px(6.))
        .border_1()
        .cursor_pointer();
    let styled = if active {
        base.bg(t.accent_soft)
            .border_color(t.accent_line)
            .child(normal(label, 10., t.accent_text))
    } else {
        base.bg(t.panel_2)
            .border_color(t.line)
            .hover(move |s| s.bg(t.panel_2))
            .child(normal(label, 10., t.text_muted))
    };
    styled
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_docs_comment_target(value.clone(), cx)
        }))
        .into_any_element()
}

fn comments_pane(
    app: &ApilogueApp,
    collection: &CollectionData,
    comments: &[&DocCommentData],
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let selected_target = if app.docs_comment_target.trim().is_empty() {
        "collection".to_string()
    } else {
        app.docs_comment_target.clone()
    };
    let mut targets = row().flex_wrap().gap(px(5.));
    targets = targets.child(comment_target_chip(
        "collection".into(),
        "集合文档".into(),
        selected_target == "collection",
        cx,
        &t,
    ));
    for folder in &collection.folders {
        let value = format!("folder:{}", folder.id);
        targets = targets.child(comment_target_chip(
            value.clone(),
            format!("文件夹 · {}", folder.name),
            selected_target == value,
            cx,
            &t,
        ));
    }
    for request in &collection.requests {
        let value = format!("request:{}", request.id);
        targets = targets.child(comment_target_chip(
            value.clone(),
            format!("请求 · {}", request.name),
            selected_target == value,
            cx,
            &t,
        ));
    }

    let mut list = col().gap(px(8.)).w_full();
    if comments.is_empty() {
        list = list.child(
            col()
                .items_center()
                .gap(px(5.))
                .py(px(24.))
                .child(icon(Ic::Info, t.text_faint, 18.))
                .child(normal("暂无评论，添加第一条审阅意见", 11.5, t.text_muted))
                .child(normal(
                    "评论保存在本机 state.json，并会随文档站一起发布",
                    10.,
                    t.text_faint,
                )),
        );
    } else {
        for comment in comments {
            let cid = comment.id.clone();
            let cid_toggle = cid.clone();
            let cid_delete = cid.clone();
            let target_label = doc_comment_target_label(collection, comment);
            let author = if comment.author.trim().is_empty() {
                "匿名".to_string()
            } else {
                comment.author.trim().to_string()
            };
            list = list.child(
                col()
                    .id(SharedString::from(format!("doc-comment-{}", comment.id)))
                    .w_full()
                    .gap(px(5.))
                    .rounded(px(8.))
                    .bg(if comment.resolved { t.bg_2 } else { t.panel })
                    .border_1()
                    .border_color(t.line)
                    .px(px(10.))
                    .py(px(8.))
                    .child(
                        row()
                            .items_center()
                            .gap(px(6.))
                            .child(tag(
                                &t,
                                if comment.resolved {
                                    t.text_faint
                                } else {
                                    t.accent_text
                                },
                                if comment.resolved {
                                    t.panel_2
                                } else {
                                    t.accent_soft
                                },
                                target_label,
                            ))
                            .child(semibold(author, 11., t.text))
                            .child(normal(
                                format_doc_comment_time(comment.created_at_ms),
                                10.,
                                t.text_faint,
                            ))
                            .child(if comment.resolved {
                                tag(&t, t.ok_text, t.ok_soft, "已解决")
                            } else {
                                tag(&t, t.warn_text, t.warn_soft, "待处理")
                            })
                            .child(div().flex_1())
                            .child(
                                button(
                                    &t,
                                    BtnKind::Ghost,
                                    if comment.resolved {
                                        Some(Ic::Refresh)
                                    } else {
                                        Some(Ic::Check)
                                    },
                                    if comment.resolved { "重新打开" } else { "标记已解决" },
                                    24.,
                                    true,
                                )
                                .id(SharedString::from(format!("doc-comment-resolve-{cid}")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_doc_comment_resolved(&cid_toggle, cx)
                                })),
                            )
                            .child(
                                button(&t, BtnKind::DangerSoft, Some(Ic::Trash), "删除", 24., true)
                                    .id(SharedString::from(format!("doc-comment-delete-{cid}")))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.delete_doc_comment(&cid_delete, cx)
                                    })),
                            ),
                    )
                    .child(paragraph(comment.content.clone(), 11.5, t.text)),
            );
        }
    }

    col()
        .w_full()
        .gap(px(12.))
        .child(
            col()
                .w_full()
                .gap(px(8.))
                .rounded(px(10.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .p(px(12.))
                .child(
                    row()
                        .items_center()
                        .gap(px(6.))
                        .child(icon(Ic::Pencil, t.accent_text, 12.))
                        .child(semibold("添加评论", 12., t.text))
                        .child(normal(
                            "选择评论对象，填写作者与评论内容",
                            10.,
                            t.text_faint,
                        )),
                )
                .child(
                    div()
                        .id("docs-comment-targets")
                        .w_full()
                        .max_h(px(72.))
                        .overflow_y_scroll()
                        .child(targets),
                )
                .child(
                    row()
                        .items_center()
                        .gap(px(8.))
                        .child(normal("作者", 10.5, t.text_muted))
                        .child(div().w(px(180.)).child(docs_input(&app.docs_comment_author_input, &t)))
                        .child(div().flex_1())
                        .child(
                            button(&t, BtnKind::Primary, Some(Ic::Plus), "添加评论", 28., true)
                                .id("docs-comment-add")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_doc_comment(window, cx)
                                })),
                        ),
                )
                .child(docs_textarea(&app.docs_comment_input, &t, 84.)),
        )
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(icon(Ic::Terminal, t.text_muted, 12.))
                .child(semibold("评论列表", 12., t.text))
                .child(normal(
                    format!("{} 条 · 最新在前", comments.len()),
                    10.,
                    t.text_faint,
                )),
        )
        .child(list)
        .into_any_element()
}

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
    let collection_comments = comments_for_collection(&app.doc_comments, &collection.id);
    let comment_count = collection_comments.len();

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
            format!("{comment_count} 条评论"),
        ))
        .child(tag(
            &t,
            t.text_muted,
            t.panel_2,
            "凭据仅显示授权类型",
        ));

    let tab_row = row()
        .items_center()
        .gap(px(6.))
        .px(px(18.))
        .pb(px(10.))
        .child(docs_tab_chip(
            DocsModalTab::Document,
            "文档".to_string(),
            app.docs_tab == DocsModalTab::Document,
            cx,
            &t,
        ))
        .child(docs_tab_chip(
            DocsModalTab::Comments,
            format!("评论 {comment_count}"),
            app.docs_tab == DocsModalTab::Comments,
            cx,
            &t,
        ));

    let mut site_bar = row()
        .items_center()
        .flex_wrap()
        .gap(px(8.))
        .px(px(18.))
        .pb(px(10.))
        .child(normal("端口", 10., t.text_muted))
        .child(div().w(px(64.)).child(docs_input(&app.docs_site_port_input, &t)))
        .child(
            button(
                &t,
                if app.docs_site_https {
                    BtnKind::Primary
                } else {
                    BtnKind::Secondary
                },
                Some(Ic::Lock),
                if app.docs_site_https { "HTTPS 自签" } else { "HTTP" },
                28.,
                true,
            )
            .id("docs-site-https-toggle")
            .on_click(cx.listener(|this, _, _, cx| this.toggle_docs_site_https(cx))),
        )
        .child(
            button(
                &t,
                BtnKind::Secondary,
                Some(Ic::Globe),
                if app.docs_site_url.is_some() {
                    "重新发布文档站"
                } else {
                    "发布本地文档站"
                },
                28.,
                true,
            )
            .id("docs-site-publish")
            .on_click(cx.listener(|this, _, _, cx| this.publish_docs_site(cx))),
        );
    if let Some(url) = &app.docs_site_url {
        site_bar = site_bar
            .child(
                button(&t, BtnKind::Primary, Some(Ic::Link), "打开文档站", 28., true)
                    .id("docs-site-open")
                    .on_click(cx.listener(|this, _, _, cx| this.open_docs_site_in_browser(cx))),
            )
            .child(
                button(&t, BtnKind::DangerSoft, Some(Ic::Stop), "停止", 28., true)
                    .id("docs-site-stop")
                    .on_click(cx.listener(|this, _, _, cx| this.stop_docs_site(cx))),
            )
            .child(
                button(&t, BtnKind::Ghost, Some(Ic::Copy), "复制地址", 28., true)
                    .id("docs-site-copy-url")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_docs_site_url(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.))
                    .overflow_hidden()
                    .child(mono(url.clone(), 10., t.accent_text, FontWeight::NORMAL).truncate()),
            );
    } else {
        site_bar = site_bar.child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                "发布后生成包含全部集合与评论的本地站点（写入数据目录 docs-site/index.html）并启动 127.0.0.1 临时服务器；端口 0=自动，页面内可提交评论并回写 state.json；关闭弹窗会停止服务。",
                10.,
                t.text_faint,
            )),
        );
    }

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

    let scroll: AnyElement = match app.docs_tab {
        DocsModalTab::Document => div()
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
            .child(body)
            .into_any_element(),
        DocsModalTab::Comments => div()
            .id("collection-comments-scroll")
            .flex_1()
            .min_h(px(0.))
            .max_h(px(560.))
            .overflow_y_scroll()
            .px(px(18.))
            .py(px(12.))
            .border_t_1()
            .border_b_1()
            .border_color(t.line)
            .child(comments_pane(
                app,
                collection,
                &collection_comments,
                &t,
                cx,
            ))
            .into_any_element(),
    };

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

    let footer = match app.docs_tab {
        DocsModalTab::Document => row()
            .items_center()
            .gap(px(8.))
            .px(px(18.))
            .pt(px(10.))
            .pb(px(14.))
            .child(div().flex_1().min_w(px(0.)).child(feedback))
            .child(
                button(&t, BtnKind::Ghost, Some(Ic::Copy), "复制 Markdown", 32., true)
                    .id("docs-copy-md")
                    .on_click(
                        cx.listener(|this, _, _, cx| this.copy_collection_docs_markdown(cx)),
                    ),
            )
            .child(
                button(
                    &t,
                    BtnKind::Secondary,
                    Some(Ic::Download),
                    "导出 Markdown",
                    32.,
                    true,
                )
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
            ),
        DocsModalTab::Comments => row()
            .items_center()
            .gap(px(8.))
            .px(px(18.))
            .pt(px(10.))
            .pb(px(14.))
            .child(div().flex_1().min_w(px(0.)).child(feedback))
            .child(
                button(&t, BtnKind::Ghost, None, "关闭", 32., true)
                    .id("docs-close")
                    .on_click(cx.listener(|this, _, _, cx| this.close_collection_docs(cx))),
            ),
    };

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
        .child(tab_row)
        .child(site_bar)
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
