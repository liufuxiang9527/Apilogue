//! Right-click context menu for the collection tree (COL-05).

use crate::app::{ApilogueApp, ContextMenuTarget, RenameTarget, ResponseState, ToastTone};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;
use crate::scale::px;

#[derive(Clone, Debug)]
enum MenuAction {
    AddRequest {
        collection_id: String,
        folder_id: Option<String>,
    },
    AddFolder {
        collection_id: String,
        parent_id: Option<String>,
    },
    OpenCollectionScripts(String),
    OpenCollectionDocs(String),
    OpenFolderScripts(String),
    ToggleFavorite(ContextMenuTarget),
    ExportCollection(String),
    RenameCollection(String),
    RenameFolder(String),
    RenameRequest(String),
    DeleteCollection(String),
    DeleteFolder(String),
    OpenRequest(String),
    DuplicateRequest(String),
    SaveAsRequest(String),
    CopyRequestCurl(String),
    DeleteRequest(String),
    CloseTab(String),
    CloseOtherTabs(String),
    CloseAllTabs,
    RestoreHistory(usize),
    SaveHistoryAsRequest(usize),
    CopyHistoryUrl(String),
    DeleteHistory(usize),
    CopyResponse,
    CopyResponseHeaders,
    SaveResponseFile,
    SaveResponseSnapshot,
}

struct MenuItem {
    ic: Ic,
    label: &'static str,
    action: MenuAction,
    danger: bool,
}

fn build_items(target: &ContextMenuTarget, app: &ApilogueApp) -> Vec<MenuItem> {
    let context_target = target.clone();
    let item = |ic, label, action, danger| MenuItem {
        ic,
        label,
        action,
        danger,
    };
    let favorite_label = if app.favorite_of(target) {
        "取消收藏"
    } else {
        "收藏置顶"
    };
    match target {
        ContextMenuTarget::Collection(cid) => vec![
            item(
                Ic::Plus,
                "新建请求",
                MenuAction::AddRequest {
                    collection_id: cid.clone(),
                    folder_id: None,
                },
                false,
            ),
            item(
                Ic::Folder,
                "新建文件夹",
                MenuAction::AddFolder {
                    collection_id: cid.clone(),
                    parent_id: None,
                },
                false,
            ),
            item(
                Ic::Layers,
                "集合配置",
                MenuAction::OpenCollectionScripts(cid.clone()),
                false,
            ),
            item(
                Ic::File,
                "查看集合文档",
                MenuAction::OpenCollectionDocs(cid.clone()),
                false,
            ),
            item(
                Ic::Star,
                favorite_label,
                MenuAction::ToggleFavorite(context_target.clone()),
                false,
            ),
            item(
                Ic::Pencil,
                "重命名",
                MenuAction::RenameCollection(cid.clone()),
                false,
            ),
            item(
                Ic::Download,
                "导出为 Postman JSON",
                MenuAction::ExportCollection(cid.clone()),
                false,
            ),
            item(
                Ic::Trash,
                "删除集合",
                MenuAction::DeleteCollection(cid.clone()),
                true,
            ),
        ],
        ContextMenuTarget::Folder(fid) => {
            let Some(cid) = app
                .collections
                .iter()
                .find(|c| c.folders.iter().any(|f| &f.id == fid))
                .map(|c| c.id.clone())
            else {
                return Vec::new();
            };
            vec![
                item(
                    Ic::Plus,
                    "新建请求",
                    MenuAction::AddRequest {
                        collection_id: cid.clone(),
                        folder_id: Some(fid.clone()),
                    },
                    false,
                ),
                item(
                    Ic::Folder,
                    "新建子文件夹",
                    MenuAction::AddFolder {
                        collection_id: cid,
                        parent_id: Some(fid.clone()),
                    },
                    false,
                ),
                item(
                    Ic::Terminal,
                    "文件夹配置",
                    MenuAction::OpenFolderScripts(fid.clone()),
                    false,
                ),
                item(
                    Ic::Star,
                    favorite_label,
                    MenuAction::ToggleFavorite(context_target.clone()),
                    false,
                ),
                item(
                    Ic::Pencil,
                    "重命名",
                    MenuAction::RenameFolder(fid.clone()),
                    false,
                ),
                item(
                    Ic::Trash,
                    "删除文件夹",
                    MenuAction::DeleteFolder(fid.clone()),
                    true,
                ),
            ]
        }
        ContextMenuTarget::Request(rid) => vec![
            item(
                Ic::ArrowRight,
                "打开请求",
                MenuAction::OpenRequest(rid.clone()),
                false,
            ),
            item(
                Ic::Copy,
                "复制请求",
                MenuAction::DuplicateRequest(rid.clone()),
                false,
            ),
            item(
                Ic::Save,
                "另存为…",
                MenuAction::SaveAsRequest(rid.clone()),
                false,
            ),
            item(
                Ic::Terminal,
                "复制为 cURL",
                MenuAction::CopyRequestCurl(rid.clone()),
                false,
            ),
            item(
                Ic::Star,
                favorite_label,
                MenuAction::ToggleFavorite(context_target.clone()),
                false,
            ),
            item(
                Ic::Pencil,
                "重命名",
                MenuAction::RenameRequest(rid.clone()),
                false,
            ),
            item(
                Ic::Trash,
                "删除请求",
                MenuAction::DeleteRequest(rid.clone()),
                true,
            ),
        ],
        ContextMenuTarget::Tab(rid) => {
            let exists = app
                .collections
                .iter()
                .any(|c| c.requests.iter().any(|r| &r.id == rid));
            if !exists {
                return Vec::new();
            }
            vec![
                item(
                    Ic::Close,
                    "关闭标签",
                    MenuAction::CloseTab(rid.clone()),
                    false,
                ),
                item(
                    Ic::Terminal,
                    "复制为 cURL",
                    MenuAction::CopyRequestCurl(rid.clone()),
                    false,
                ),
                item(
                    Ic::Layers,
                    "关闭其他标签",
                    MenuAction::CloseOtherTabs(rid.clone()),
                    false,
                ),
                item(
                    Ic::Trash,
                    "关闭全部标签",
                    MenuAction::CloseAllTabs,
                    true,
                ),
            ]
        }
        ContextMenuTarget::History(index) => {
            let Some(entry) = app.history.get(*index) else {
                return Vec::new();
            };
            let url = entry.url.clone();
            vec![
                item(
                    Ic::ArrowRight,
                    "恢复到编辑器",
                    MenuAction::RestoreHistory(*index),
                    false,
                ),
                item(
                    Ic::Save,
                    "另存为请求",
                    MenuAction::SaveHistoryAsRequest(*index),
                    false,
                ),
                item(
                    Ic::Link,
                    "复制 URL",
                    MenuAction::CopyHistoryUrl(url),
                    false,
                ),
                item(
                    Ic::Trash,
                    "删除记录",
                    MenuAction::DeleteHistory(*index),
                    true,
                ),
            ]
        }
        ContextMenuTarget::Response => {
            if !matches!(app.response, ResponseState::Success(_)) {
                return Vec::new();
            }
            vec![
                item(Ic::Copy, "复制响应体", MenuAction::CopyResponse, false),
                item(
                    Ic::Terminal,
                    "复制原始响应头",
                    MenuAction::CopyResponseHeaders,
                    false,
                ),
                item(
                    Ic::Save,
                    "保存响应体到文件…",
                    MenuAction::SaveResponseFile,
                    false,
                ),
                item(
                    Ic::Camera,
                    "保存请求 / 响应快照",
                    MenuAction::SaveResponseSnapshot,
                    false,
                ),
            ]
        }
    }
}

fn perform_action(
    app: &mut ApilogueApp,
    action: MenuAction,
    window: &mut Window,
    cx: &mut Context<ApilogueApp>,
) {
    match action {
        MenuAction::AddRequest {
            collection_id,
            folder_id,
        } => match folder_id {
            Some(fid) => app.add_request_in_folder(&collection_id, &fid, window, cx),
            None => app.add_request(&collection_id, window, cx),
        },
        MenuAction::AddFolder {
            collection_id,
            parent_id,
        } => app.add_folder(&collection_id, parent_id.as_deref(), cx),
        MenuAction::OpenCollectionScripts(cid) => {
            app.open_collection_scripts(&cid, window, cx)
        }
        MenuAction::OpenCollectionDocs(cid) => app.open_collection_docs(&cid, cx),
        MenuAction::OpenFolderScripts(fid) => app.open_folder_scripts(&fid, window, cx),
        MenuAction::ToggleFavorite(target) => app.toggle_favorite(target, cx),
        MenuAction::ExportCollection(cid) => app.export_collection_postman(&cid, window, cx),
        MenuAction::RenameCollection(cid) => {
            app.begin_rename(RenameTarget::Collection(cid), window, cx)
        }
        MenuAction::RenameFolder(fid) => {
            app.begin_rename(RenameTarget::Folder(fid), window, cx)
        }
        MenuAction::RenameRequest(rid) => {
            app.begin_rename(RenameTarget::Request(rid), window, cx)
        }
        MenuAction::DeleteCollection(cid) => app.delete_collection(&cid, window, cx),
        MenuAction::DeleteFolder(fid) => app.delete_folder(&fid, window, cx),
        MenuAction::OpenRequest(rid) => app.open_request(rid, window, cx),
        MenuAction::DuplicateRequest(rid) => app.duplicate_request(&rid, window, cx),
        MenuAction::SaveAsRequest(rid) => app.open_save_as_request(&rid, window, cx),
        MenuAction::CopyRequestCurl(rid) => app.copy_request_curl(&rid, window, cx),
        MenuAction::DeleteRequest(rid) => app.delete_request(&rid, window, cx),
        MenuAction::CloseTab(rid) => app.close_tab(&rid, window, cx),
        MenuAction::CloseOtherTabs(rid) => app.close_other_tabs(&rid, window, cx),
        MenuAction::CloseAllTabs => app.close_all_tabs(window, cx),
        MenuAction::RestoreHistory(index) => app.restore_history(index, window, cx),
        MenuAction::SaveHistoryAsRequest(index) => {
            app.save_history_as_request(index, window, cx)
        }
        MenuAction::CopyHistoryUrl(url) => {
            cx.write_to_clipboard(ClipboardItem::new_string(url));
            app.push_toast(ToastTone::Success, "已复制历史 URL", cx);
        }
        MenuAction::DeleteHistory(index) => app.delete_history_entry(index, cx),
        MenuAction::CopyResponse => app.copy_response(cx),
        MenuAction::CopyResponseHeaders => app.copy_response_headers(cx),
        MenuAction::SaveResponseFile => app.save_response_file(window, cx),
        MenuAction::SaveResponseSnapshot => app.save_response_snapshot(cx),
    }
}

pub fn context_menu_overlay(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(menu) = &app.context_menu else {
        return div().into_any_element();
    };
    let items = build_items(&menu.target, app);
    if items.is_empty() {
        return div().into_any_element();
    }
    let height = items.len() as f32 * 31.0 + 12.0;
    let x = menu
        .x
        .min(crate::scale::logical_viewport_width() + 16.0 - 220.0)
        .max(4.0);
    let y = menu
        .y
        .min(crate::scale::logical_viewport_height() + 8.0 - height - 12.0)
        .max(4.0);

    let mut panel = col()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(208.))
        .py(px(5.))
        .rounded(px(10.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                let _ = this;
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_context_menu(cx);
            }),
        );
    for (idx, item) in items.into_iter().enumerate() {
        let action = item.action;
        let color = if item.danger {
            t.danger_text
        } else {
            t.text
        };
        panel = panel.child(
            row()
                .id(SharedString::from(format!("ctx-item-{idx}")))
                .h(px(30.))
                .px(px(10.))
                .gap(px(8.))
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.context_menu = None;
                        perform_action(this, action.clone(), window, cx);
                        cx.notify();
                    }),
                )
                .child(icon(
                    item.ic,
                    if item.danger {
                        t.danger_text
                    } else {
                        t.text_muted
                    },
                    12.,
                ))
                .child(normal(item.label, 11.5, color)),
        );
    }

    div()
        .id("context-menu-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.close_context_menu(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.close_context_menu(cx)),
        )
        .child(panel)
        .into_any_element()
}
