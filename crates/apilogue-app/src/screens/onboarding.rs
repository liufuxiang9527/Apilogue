//! UX-22 首次启动引导：欢迎页、示例集合、导入入口与基础快捷键提示。
//!
//! 首次启动（`state.json` 不存在或 `onboarding_completed=false` 且未通过
//! `APILOGUE_START` 直达页面）时显示；关闭后写入 `onboarding_completed=true`。
//! 可在「关于 Apilogue」页重新打开。

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;
use crate::scale::px;

/// Built-in shortcut reference shown by the onboarding guide (tested).
/// Primary-modifier shortcuts use the platform label (`Ctrl` / `Cmd`).
pub fn onboarding_shortcuts() -> Vec<(String, &'static str)> {
    use crate::shortcuts::ShortcutAction;
    vec![
        (
            ShortcutAction::GlobalSearch.default_binding().label(),
            "全局搜索与命令面板",
        ),
        (
            ShortcutAction::SendRequest.default_binding().label(),
            "发送当前请求",
        ),
        (
            ShortcutAction::SaveRequest.default_binding().label(),
            "保存当前请求",
        ),
        (
            ShortcutAction::NewRequest.default_binding().label(),
            "新建请求",
        ),
        (
            ShortcutAction::FindReplace.default_binding().label(),
            "跨集合查找与替换",
        ),
        ("Esc".to_string(), "关闭弹窗 / 浮层"),
    ]
}

/// UX-06: the onboarding guide reflects the user's current (possibly
/// customized) shortcut bindings instead of the defaults.
pub fn onboarding_shortcuts_for(app: &ApilogueApp) -> Vec<(String, &'static str)> {
    use crate::shortcuts::ShortcutAction;
    vec![
        (
            app.shortcut_display(ShortcutAction::GlobalSearch),
            "全局搜索与命令面板",
        ),
        (
            app.shortcut_display(ShortcutAction::SendRequest),
            "发送当前请求",
        ),
        (
            app.shortcut_display(ShortcutAction::SaveRequest),
            "保存当前请求",
        ),
        (
            app.shortcut_display(ShortcutAction::NewRequest),
            "新建请求",
        ),
        (
            app.shortcut_display(ShortcutAction::FindReplace),
            "跨集合查找与替换",
        ),
        ("Esc".to_string(), "关闭弹窗 / 浮层"),
    ]
}

fn keycap(t: &Tokens, label: &str) -> Div {
    div()
        .flex_none()
        .h(px(22.))
        .px(px(7.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(mono(label.to_string(), 10., t.text_2, FontWeight::SEMIBOLD))
}

fn section_title(t: &Tokens, ic: Ic, title: &'static str) -> AnyElement {
    row()
        .gap(px(7.))
        .items_center()
        .child(icon_box(ic, t.accent_text, 13., 24., 7., t.accent_soft))
        .child(bold(title, 12.5, t.text))
        .into_any_element()
}

fn bullet_row(t: &Tokens, text: String) -> AnyElement {
    row()
        .items_start()
        .gap(px(6.))
        .child(icon(Ic::Check, t.accent_text, 11.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(paragraph(text, 10.5, t.text_muted)),
        )
        .into_any_element()
}

pub fn onboarding_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let total_requests: usize = app.collections.iter().map(|c| c.requests.len()).sum();
    let sample_names = app
        .collections
        .iter()
        .take(3)
        .map(|c| c.name.clone())
        .collect::<Vec<_>>()
        .join(" / ");
    let samples_text = if app.collections.is_empty() {
        "暂无集合：可在工作区侧栏点击「+」新建集合与请求，或通过导入功能迁移现有 API 定义。".to_string()
    } else {
        format!(
            "已为你准备 {} 个示例集合（{}，共 {} 个示例请求），可直接打开体验发送、响应查看与脚本断言；也可随时在侧栏新建或删除集合。",
            app.collections.len().min(3),
            sample_names,
            total_requests
        )
    };

    let header = row()
        .items_start()
        .gap(px(12.))
        .px(px(20.))
        .pt(px(18.))
        .pb(px(12.))
        .child(div().flex_none().size(px(42.)).rounded(px(12.)).bg(t.panel_2).border_1().border_color(t.line_2).flex().items_center().justify_center().child(icon(Ic::Prompt, t.accent, 22.)))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(3.))
                .child(bold("欢迎使用 Apilogue", 18., t.text))
                .child(normal(
                    "本地优先的 API 调试工作台 · 首次启动引导",
                    11.5,
                    t.text_muted,
                )),
        )
        .child(
            div()
                .id("onboarding-close-x")
                .flex_none()
                .p(px(4.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(|this, _, _, cx| this.finish_onboarding(cx)))
                .child(icon(Ic::Close, t.text_muted, 14.)),
        );

    let hero = row()
        .items_start()
        .gap(px(10.))
        .p(px(13.))
        .rounded(px(11.))
        .bg(t.accent_soft)
        .border_1()
        .border_color(t.accent_line)
        .child(icon(Ic::Shield, t.accent_text, 16.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(5.))
                .child(
                    row()
                        .gap(px(6.))
                        .child(pill(&t, Tone::Ok, Some(Ic::Check), "本地优先 · 无云端账号"))
                        .child(normal("数据仅保存在本机", 10.5, t.text_faint)),
                )
                .child(paragraph(samples_text, 11.5, t.text_2)),
        );

    // Quick-start card: sample collections.
    let samples_card = col()
        .gap(px(8.))
        .p(px(13.))
        .rounded(px(11.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .child(section_title(&t, Ic::Layers, "示例集合"))
        .child(paragraph(
            "内置「创建用户 / 获取用户 / 订单 / 登录」等示例请求，覆盖变量、Headers、JSON Body、脚本与断言，适合快速熟悉界面。",
            10.5,
            t.text_muted,
        ))
        .child(
            row()
                .gap(px(8.))
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::ArrowRight),
                        "打开示例集合",
                        30.,
                        true,
                    )
                    .id("onboarding-open-workspace")
                    .on_click(cx.listener(|this, _, _, cx| this.onboarding_open_workspace(cx))),
                ),
        );

    let import_card = col()
        .gap(px(8.))
        .p(px(13.))
        .rounded(px(11.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .child(section_title(&t, Ic::Upload, "导入已有数据"))
        .child(paragraph(
            "支持 Postman Collection v2.0 / v2.1、OpenAPI 3.x / Swagger 2.0、Postman Environment，以及 cURL / HTTP 报文 / URL 智能粘贴识别。",
            10.5,
            t.text_muted,
        ))
        .child(
            row()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::File),
                        "导入 Postman / OpenAPI",
                        30.,
                        true,
                    )
                    .id("onboarding-import")
                    .on_click(cx.listener(|this, _, _, cx| this.onboarding_open_import(cx))),
                )
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::Clipboard),
                        "粘贴 cURL / URL",
                        30.,
                        true,
                    )
                    .id("onboarding-curl")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.onboarding_open_curl(window, cx)
                    })),
                ),
        );

    let shortcuts_card = col()
        .gap(px(7.))
        .p(px(13.))
        .rounded(px(11.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .child(section_title(&t, Ic::Command, "基础快捷键"))
        .child({
            let mut list = col().gap(px(6.));
            for (key, desc) in onboarding_shortcuts_for(app) {
                list = list.child(
                    row()
                        .gap(px(8.))
                        .items_center()
                        .child(keycap(&t, &key))
                        .child(normal(desc, 10.5, t.text_muted)),
                );
            }
            list
        });

    let privacy_card = col()
        .gap(px(8.))
        .p(px(13.))
        .rounded(px(11.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .child(section_title(&t, Ic::Shield, "数据与隐私"))
        .child(bullet_row(
            &t,
            "无账号、无云同步：集合、环境、历史与设置只写入本机数据目录。".into(),
        ))
        .child(bullet_row(
            &t,
            "凭据保护：Auth Token / 密码 / API Key / Secret 变量 / Cookie 等保存时加密（Windows DPAPI，其他平台 AES-256-GCM）。".into(),
        ))
        .child(bullet_row(
            &t,
            "数据与备份：清理策略、自动备份、便携模式与整目录迁移；本地 Mock 服务与 CLI Runner 可用于联调与 CI。".into(),
        ));

    let body = col()
        .id("onboarding-scroll")
        .w_full()
        .max_h(px(520.))
        .overflow_y_scroll()
        .px(px(20.))
        .pb(px(14.))
        .gap(px(12.))
        .child(hero)
        .child(
            row()
                .items_start()
                .gap(px(12.))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(12.))
                        .child(samples_card)
                        .child(import_card),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(12.))
                        .child(shortcuts_card)
                        .child(privacy_card),
                ),
        );

    let footer = row()
        .justify_between()
        .gap(px(12.))
        .px(px(20.))
        .py(px(12.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(normal(
                    "可在「关于 Apilogue」重新查看本引导 · 按 Esc 关闭",
                    10.5,
                    t.text_faint,
                )),
        )
        .child(
            row()
                .flex_none()
                .gap(px(8.))
                .child(
                    button(&t, BtnKind::Secondary, None, "跳过引导", 32., false)
                        .id("onboarding-skip")
                        .on_click(cx.listener(|this, _, _, cx| this.finish_onboarding(cx))),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Check), "开始使用", 32., false)
                        .id("onboarding-start")
                        .on_click(cx.listener(|this, _, _, cx| this.finish_onboarding(cx))),
                ),
        );

    let panel = col()
        .id("onboarding-panel")
        .role(Role::Dialog)
        .aria_label(crate::i18n::tr("欢迎使用 Apilogue"))
        .w(px(780.))
        .max_w(px(780.))
        .rounded(px(16.))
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
        .id("onboarding-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912b8))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.finish_onboarding(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.finish_onboarding(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}
