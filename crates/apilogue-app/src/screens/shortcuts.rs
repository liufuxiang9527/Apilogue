//! UX-06 快捷键自定义：查看并修改工作区与全局快捷键绑定。

use crate::app::{ApilogueApp, SettingsTab};
use crate::icons::{icon, Ic};
use crate::scale::px;
use crate::screens::settings_common::{page_head, settings_page};
use crate::shortcuts::ShortcutAction;
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;

const GROUPS: [(&str, &str, &[ShortcutAction]); 2] = [
    (
        "全局快捷键",
        "在任意页面均可触发；修改后立即生效，录制期间与打开弹窗时不会误触发其他动作。",
        &[ShortcutAction::GlobalSearch, ShortcutAction::FindReplace],
    ),
    (
        "工作区快捷键",
        "仅在工作区且没有弹窗 / 浮层遮挡时生效；可随时替换为自己顺手的组合键。",
        &[
            ShortcutAction::SendRequest,
            ShortcutAction::SaveRequest,
            ShortcutAction::NewRequest,
        ],
    ),
];

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let custom_count = app.customized_shortcut_count();

    let reset_all = button(
        &t,
        BtnKind::Secondary,
        Some(Ic::Reload),
        "恢复全部默认",
        28.,
        true,
    )
    .id("shortcuts-reset-all")
    .on_click(cx.listener(|this, _, _, cx| this.reset_all_shortcuts(cx)));
    let reset_all = if custom_count == 0 {
        reset_all.opacity(0.45)
    } else {
        reset_all
    };
    let header_right = row()
        .gap(px(8.))
        .items_center()
        .child(pill(
            &t,
            if custom_count > 0 {
                Tone::Ok
            } else {
                Tone::Neutral
            },
            Some(Ic::Command),
            format!("已自定义 {custom_count} / {}", ShortcutAction::ALL.len()),
        ))
        .child(reset_all)
        .into_any_element();

    let mut main = col()
        .id("shortcuts-main-scroll")
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .overflow_y_scroll()
        .pt(px(16.))
        .px(px(24.))
        .pb(px(18.))
        .child(page_head(
            &t,
            "快捷键",
            "查看与修改工作区与全局快捷键；修改后立即生效并保存在本机 state.json，不随数据包或 WebDAV 同步",
            Some(header_right),
        ));

    if let Some((ok, message)) = &app.shortcut_feedback {
        main = main.child(feedback_bar(&t, *ok, message));
    }

    for (title, subtitle, actions) in GROUPS {
        main = main.child(group_card(app, &t, title, subtitle, actions, cx));
    }

    main = main.child(rules_card(&t));
    settings_page(&t, SettingsTab::Shortcuts, main.into_any_element(), cx)
}

fn feedback_bar(t: &Tokens, ok: bool, message: &str) -> AnyElement {
    let (fg, bg, border, ic) = if ok {
        (t.ok_text, t.ok_soft, t.accent_line, Ic::Check)
    } else {
        (t.danger_text, t.danger_soft, t.danger, Ic::Alert)
    };
    row()
        .w_full()
        .mb(px(12.))
        .px(px(12.))
        .py(px(8.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(bg)
        .border_1()
        .border_color(border)
        .child(icon(ic, fg, 13.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(paragraph(message.to_string(), 11.5, fg)),
        )
        .into_any_element()
}

fn group_card(
    app: &ApilogueApp,
    t: &Tokens,
    title: &'static str,
    subtitle: &'static str,
    actions: &[ShortcutAction],
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let mut el = card(t)
        .flex()
        .flex_col()
        .w_full()
        .mb(px(12.))
        .p(px(14.))
        .child(
            row()
                .justify_between()
                .gap(px(10.))
                .pb(px(8.))
                .child(
                    col()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(semibold(title, 13., t.text))
                        .child(paragraph(subtitle.to_string(), 11., t.text_muted)),
                )
                .child(tag(
                    t,
                    t.text_muted,
                    t.panel_2,
                    format!("{} 个动作", actions.len()),
                )),
        );
    for (idx, action) in actions.iter().copied().enumerate() {
        if idx > 0 {
            el = el.child(hline(t));
        }
        el = el.child(action_row(app, t, action, cx));
    }
    el.into_any_element()
}

fn action_row(
    app: &ApilogueApp,
    t: &Tokens,
    action: ShortcutAction,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let recording = app.shortcut_recording == Some(action);
    let customized = app.shortcut_is_customized(action);
    let binding_label = app.shortcut_display(action);

    let mut row_el = row()
        .id(format!("shortcut-row-{}", action.id()))
        .items_center()
        .gap(px(12.))
        .py(px(10.))
        .px(px(8.))
        .rounded(px(8.));
    if recording {
        row_el = row_el
            .bg(t.accent_soft)
            .border_1()
            .border_color(t.accent_line);
    }

    let badge = if customized {
        tag(t, t.accent_text, t.accent_soft, "已自定义").into_any_element()
    } else {
        tag(t, t.text_muted, t.panel_2, "默认").into_any_element()
    };
    let left = col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(3.))
        .child(
            row()
                .gap(px(6.))
                .items_center()
                .child(semibold(
                    action.label(),
                    12.5,
                    if recording { t.accent_text } else { t.text },
                ))
                .child(badge),
        )
        .child(paragraph(action.description().to_string(), 11., t.text_muted));

    let mut key_area = row().flex_none().gap(px(8.)).items_center();
    if recording {
        key_area = key_area
            .child(icon(Ic::Command, t.accent_text, 14.))
            .child(semibold("请按下新快捷键…", 11.5, t.accent_text));
    } else {
        key_area = key_area.child(keycaps(t, &binding_label));
    }
    let edit_btn = button(
        t,
        if recording {
            BtnKind::Primary
        } else {
            BtnKind::Secondary
        },
        Some(if recording { Ic::Close } else { Ic::Pencil }),
        if recording { "取消" } else { "修改" },
        26.,
        true,
    )
    .id(format!("shortcut-edit-{}", action.id()))
    .on_click(cx.listener(move |this, _, window, cx| {
        if this.shortcut_recording == Some(action) {
            this.cancel_shortcut_recording(cx);
        } else {
            this.start_shortcut_recording(action, window, cx);
        }
    }));
    key_area = key_area.child(edit_btn);
    if customized && !recording {
        let reset_btn = button(t, BtnKind::Ghost, Some(Ic::Reload), "恢复默认", 26., true)
            .id(format!("shortcut-reset-{}", action.id()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.reset_shortcut_binding(action, cx)
            }));
        key_area = key_area.child(reset_btn);
    }

    row_el.child(left).child(key_area).into_any_element()
}

/// Render a label such as `Ctrl+Shift+F` as separate keycaps.
fn keycaps(t: &Tokens, label: &str) -> AnyElement {
    let parts: Vec<&str> = label.split('+').collect();
    let last_idx = parts.len().saturating_sub(1);
    let mut el = row().flex_none().gap(px(4.)).items_center();
    for (idx, part) in parts.iter().enumerate() {
        let is_last = idx == last_idx;
        el = el.child(
            row()
                .h(px(24.))
                .min_w(px(if is_last { 26. } else { 0. }))
                .px(px(7.))
                .justify_center()
                .rounded(px(6.))
                .bg(if is_last { t.accent_soft } else { t.panel_2 })
                .border_1()
                .border_color(if is_last { t.accent_line } else { t.line_2 })
                .child(mono(
                    part.to_string(),
                    11.,
                    if is_last { t.accent_text } else { t.text_2 },
                    FontWeight::SEMIBOLD,
                )),
        );
        if !is_last {
            el = el.child(normal("+", 10., t.text_faint));
        }
    }
    el.into_any_element()
}

fn rule_line(t: &Tokens, label: &'static str, text: &'static str) -> AnyElement {
    row()
        .items_start()
        .gap(px(8.))
        .child(
            div()
                .flex_none()
                .w(px(124.))
                .child(paragraph(label, 11., t.text_2)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(paragraph(text.to_string(), 11., t.text_muted)),
        )
        .into_any_element()
}

fn rules_card(t: &Tokens) -> AnyElement {
    card(t)
        .flex()
        .flex_col()
        .w_full()
        .gap(px(8.))
        .p(px(14.))
        .child(
            row()
                .gap(px(7.))
                .items_center()
                .child(icon(Ic::Info, t.accent_text, 13.))
                .child(semibold("绑定规则与生效范围", 12.5, t.text)),
        )
        .child(rule_line(
            t,
            "主修饰键",
            "绑定必须包含主修饰键：Windows / Linux 为 Ctrl，macOS 为 Cmd；可叠加 Shift / Alt，支持字母、数字、Enter 与 F1–F12。",
        ))
        .child(rule_line(
            t,
            "立即生效",
            "保存后新的绑定立即替代原快捷键，无需重启；发送 / 保存 / 新建仅在未打开弹窗的工作区生效，全局搜索与查找替换在所有页面可用。",
        ))
        .child(rule_line(
            t,
            "冲突检测",
            "录制到已被其他动作使用的组合时会被拒绝并提示冲突动作，原绑定保持不变；录回默认组合会清除该项自定义。",
        ))
        .child(rule_line(
            t,
            "存储位置",
            "自定义仅保存在本机 state.json（shortcut_bindings），不进入 .apilogue 数据包、WebDAV 同步或 Git 镜像；恢复全部默认会立即清除全部自定义。",
        ))
        .into_any_element()
}
