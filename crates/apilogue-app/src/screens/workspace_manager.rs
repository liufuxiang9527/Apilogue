//! COL-01 local workspace manager modal: create / rename / switch / delete.

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use crate::scale::px;

pub fn workspace_manager_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let renaming = app.workspace_rename_target.is_some();
    let active_name = app.active_workspace_name();

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(
                    Ic::Layers,
                    t.accent_text,
                    16.,
                    32.,
                    9.,
                    t.accent_soft,
                ))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("工作区管理", 14., t.text))
                        .child(normal(
                            format!(
                                "当前：{} · 本地多工作区（新建 / 重命名 / 切换 / 删除）",
                                active_name
                            ),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("workspace-manager-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_workspace_manager(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let name_field = row()
        .flex_1()
        .min_w(px(0.))
        .h(px(34.))
        .px(px(9.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(if renaming { t.accent_line } else { t.line })
        .child(
            div().flex_1().min_w(px(0.)).child(
                Input::new(&app.workspace_name_input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .h(px(24.))
                    .w_full()
                    .text_size(px(12.))
                    .text_color(t.text),
            ),
        );

    let mut create_row = row().gap(px(8.)).items_center().child(name_field).child(
        button(
            &t,
            BtnKind::Primary,
            Some(if renaming { Ic::Save } else { Ic::Plus }),
            if renaming {
                "保存重命名"
            } else {
                "新建工作区"
            },
            34.,
            false,
        )
        .id("workspace-name-submit")
        .on_click(cx.listener(|this, _, window, cx| {
            this.submit_workspace_name(window, cx)
        })),
    );
    if renaming {
        create_row = create_row.child(
            button(&t, BtnKind::Secondary, None, "取消重命名", 34., false)
                .id("workspace-rename-cancel")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.cancel_workspace_rename(window, cx)
                })),
        );
    }

    let feedback: Option<AnyElement> = app
        .workspace_manager_feedback
        .as_ref()
        .map(|(ok, message)| {
            let (fg, bg, border, ic) = if *ok {
                (t.ok_text, t.ok_soft, t.accent_line, Ic::Check)
            } else {
                (t.danger_text, t.danger_soft, t.danger, Ic::Alert)
            };
            row()
                .w_full()
                .px(px(9.))
                .py(px(6.))
                .gap(px(6.))
                .items_center()
                .rounded(px(7.))
                .bg(bg)
                .border_1()
                .border_color(border)
                .child(icon(ic, fg, 11.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(normal(message.clone(), 10.5, fg)),
                )
                .into_any_element()
        });

    let mut list = col().gap(px(6.)).w_full();
    for (idx, workspace) in app.workspaces.iter().enumerate() {
        let active = workspace.id == app.active_workspace_id;
        let requests: usize = workspace
            .collections
            .iter()
            .map(|collection| collection.requests.len())
            .sum();
        let stats = format!(
            "{} 个集合 · {} 个请求 · {} 个环境 · {} 条历史",
            workspace.collections.len(),
            requests,
            workspace.environments.len(),
            workspace.history.len()
        );
        let confirming = app.workspace_delete_confirm.as_deref() == Some(workspace.id.as_str());
        let ws_id = workspace.id.clone();
        let mut actions = row().flex_none().gap(px(5.)).items_center();
        if !active {
            let switch_id = ws_id.clone();
            actions = actions.child(
                button(&t, BtnKind::Soft, Some(Ic::Swap), "切换", 26., true)
                    .id(SharedString::from(format!("workspace-switch-{idx}")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.switch_workspace(switch_id.clone(), window, cx)
                    })),
            );
        }
        let rename_id = ws_id.clone();
        actions = actions.child(
            button(&t, BtnKind::Secondary, Some(Ic::Pencil), "重命名", 26., true)
                .id(SharedString::from(format!("workspace-rename-{idx}")))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.begin_rename_workspace(rename_id.clone(), window, cx)
                })),
        );
        let delete_id = ws_id.clone();
        actions = actions.child(
            button(&t, BtnKind::DangerSoft, Some(Ic::Trash), "删除", 26., true)
                .id(SharedString::from(format!("workspace-delete-{idx}")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.request_delete_workspace(delete_id.clone(), cx)
                })),
        );

        let mut item = col()
            .id(SharedString::from(format!("workspace-row-{idx}")))
            .w_full()
            .px(px(10.))
            .py(px(8.))
            .gap(px(6.))
            .rounded(px(9.))
            .bg(if active { t.accent_soft } else { t.panel_2 })
            .border_1()
            .border_color(if active { t.accent_line } else { t.line })
            .child(
                row()
                    .items_center()
                    .gap(px(8.))
                    .child(icon_box(
                        if active { Ic::Check } else { Ic::Layers },
                        if active { t.accent_text } else { t.text_muted },
                        13.,
                        28.,
                        8.,
                        if active { t.accent_soft } else { t.panel },
                    ))
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.))
                            .child(
                                row()
                                    .gap(px(6.))
                                    .items_center()
                                    .child(
                                        div().min_w(px(0.)).overflow_hidden().child(
                                            raw_semibold(
                                                workspace.name.clone(),
                                                12.5,
                                                if active { t.accent_text } else { t.text },
                                            )
                                            .truncate(),
                                        ),
                                    )
                                    .child(if active {
                                        tag(&t, t.ok_text, t.ok_soft, "当前")
                                    } else {
                                        div()
                                    }),
                            )
                            .child(
                                div()
                                    .overflow_hidden()
                                    .child(normal(stats, 10., t.text_faint).truncate()),
                            ),
                    )
                    .child(actions),
            );

        if confirming {
            item = item.child(
                col()
                    .w_full()
                    .px(px(9.))
                    .py(px(7.))
                    .gap(px(6.))
                    .rounded(px(8.))
                    .bg(t.danger_soft)
                    .border_1()
                    .border_color(t.danger)
                    .child(
                        row()
                            .items_start()
                            .gap(px(6.))
                            .child(div().mt(px(2.)).child(icon(
                                Ic::Alert,
                                t.danger_text,
                                12.,
                            )))
                            .child(
                                div().flex_1().min_w(px(0.)).child(paragraph(
                                    format!(
                                        "确定删除工作区「{}」？其集合、环境、全局变量、历史、回收站、快照与版本历史将一并移除，且无法恢复。",
                                        workspace.name
                                    ),
                                    10.5,
                                    t.danger_text,
                                )),
                            ),
                    )
                    .child(
                        row()
                            .justify_end()
                            .gap(px(6.))
                            .child(
                                button(&t, BtnKind::Secondary, None, "取消", 26., true)
                                    .id("workspace-delete-cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_delete_workspace(cx)
                                    })),
                            )
                            .child(
                                button(
                                    &t,
                                    BtnKind::DangerSoft,
                                    Some(Ic::Trash),
                                    "确认删除",
                                    26.,
                                    true,
                                )
                                .id("workspace-delete-confirm")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm_delete_workspace(window, cx)
                                })),
                            ),
                    ),
            );
        }
        list = list.child(item);
    }

    let body = col()
        .px(px(16.))
        .gap(px(10.))
        .child(create_row)
        .child(
            row()
                .items_start()
                .gap(px(6.))
                .child(icon(Ic::Info, t.text_faint, 11.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "新建工作区会初始化内置示例集合与默认环境；切换前会自动保存当前请求编辑内容，各工作区的集合、环境、全局变量、历史与打开标签互相隔离。",
                        10.5,
                        t.text_faint,
                    )),
                ),
        );
    let mut body = body;
    if let Some(feedback) = feedback {
        body = body.child(feedback);
    }
    body = body.child(
        row()
            .justify_between()
            .items_center()
            .child(
                row()
                    .gap(px(6.))
                    .child(icon(Ic::Layers, t.text_muted, 12.))
                    .child(bold("工作区列表", 12., t.text)),
            )
            .child(normal(
                format!("共 {} 个 · 本机保存", app.workspaces.len()),
                10.5,
                t.text_faint,
            )),
    );
    body = body.child(
        div()
            .id("workspace-list-scroll")
            .w_full()
            .max_h(px(330.))
            .overflow_y_scroll()
            .child(list),
    );

    let footer = row()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div().flex_1().min_w(px(0.)).child(normal(
                "按 Esc 或右上角关闭 · 至少保留一个工作区 · 主题 / 网络 / WebDAV 等应用设置全局共享",
                10.5,
                t.text_faint,
            )),
        )
        .child(
            button(&t, BtnKind::Secondary, None, "关闭", 32., false)
                .id("workspace-manager-close")
                .on_click(cx.listener(|this, _, _, cx| this.close_workspace_manager(cx))),
        );

    div()
        .id("workspace-manager-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, _| {}))
        .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, _| {}))
        .child(
            col()
                .w(px(720.))
                .max_h(px(760.))
                .rounded(px(14.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(header)
                .child(body)
                .child(footer),
        )
        .into_any_element()
}
