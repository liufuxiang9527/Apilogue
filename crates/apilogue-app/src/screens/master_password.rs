//! SEC-01 optional master password modal and application lock screen.

use crate::app::{ApilogueApp, MasterPasswordMode};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use crate::scale::px;

fn input_box(t: &Tokens, id: &'static str, input: AnyElement) -> AnyElement {
    col()
        .gap(px(5.))
        .child(
            div()
                .id(id)
                .h(px(34.))
                .px(px(9.))
                .rounded(px(8.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(input),
                ),
        )
        .into_any_element()
}

fn feedback_box(t: &Tokens, feedback: &Option<(bool, String)>) -> Option<AnyElement> {
    feedback.as_ref().map(|(ok, message)| {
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
    })
}

pub fn master_password_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let mode = app.master_password_mode;
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(
                    Ic::Lock,
                    t.accent_text,
                    16.,
                    32.,
                    9.,
                    t.accent_soft,
                ))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold(mode.title(), 14., t.text))
                        .child(normal(mode.subtitle(), 11., t.text_muted)),
                ),
        )
        .child(
            div()
                .id("master-password-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_master_password_modal(window, cx)
                }))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let current_input = Input::new(&app.master_current_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(24.))
        .w_full()
        .text_size(px(12.))
        .text_color(t.text);
    let new_input = Input::new(&app.master_new_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(24.))
        .w_full()
        .text_size(px(12.))
        .text_color(t.text);
    let confirm_input = Input::new(&app.master_confirm_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(24.))
        .w_full()
        .text_size(px(12.))
        .text_color(t.text);

    let mut body = col().px(px(16.)).gap(px(10.)).child({
        let mut fields = col().gap(px(9.));
        if mode != MasterPasswordMode::Enable {
            fields = fields.child(input_box(
                &t,
                "master-current-field",
                row()
                    .gap(px(7.))
                    .items_center()
                    .child(icon(Ic::Lock, t.text_faint, 12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(current_input),
                    )
                    .into_any_element(),
            ));
        }
        if mode != MasterPasswordMode::Disable {
            fields = fields
                .child(input_box(
                    &t,
                    "master-new-field",
                    row()
                        .gap(px(7.))
                        .items_center()
                        .child(icon(Ic::Lock, t.text_faint, 12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(new_input),
                        )
                        .into_any_element(),
                ))
                .child(input_box(
                    &t,
                    "master-confirm-field",
                    row()
                        .gap(px(7.))
                        .items_center()
                        .child(icon(Ic::Lock, t.text_faint, 12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(confirm_input),
                        )
                        .into_any_element(),
                ));
        }
        fields
    });
    body = body.child(
        row()
            .items_start()
            .gap(px(6.))
            .child(icon(Ic::Shield, t.text_faint, 11.))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    "主密码至少 8 个字符，仅保存随机盐与 PBKDF2-HMAC-SHA256 校验值（100,000 次迭代），不以明文落盘；凭据仍由系统凭据保护加密（Windows DPAPI / 其他平台 AES-256-GCM）。",
                    10.,
                    t.text_faint,
                )),
            ),
    );
    if let Some(feedback) = feedback_box(&t, &app.master_password_feedback) {
        body = body.child(feedback);
    }

    let (btn_kind, btn_icon) = match mode {
        MasterPasswordMode::Enable => (BtnKind::Primary, Ic::Lock),
        MasterPasswordMode::Change => (BtnKind::Primary, Ic::Save),
        MasterPasswordMode::Disable => (BtnKind::DangerSoft, Ic::Trash),
    };
    let footer = row()
        .justify_end()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(14.))
        .pb(px(14.))
        .child(
            button(&t, BtnKind::Secondary, None, "取消", 32., false)
                .id("master-password-cancel")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_master_password_modal(window, cx)
                })),
        )
        .child(
            button(&t, btn_kind, Some(btn_icon), mode.confirm_label(), 32., false)
                .id("master-password-submit")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.submit_master_password(window, cx)
                })),
        );

    div()
        .id("master-password-backdrop")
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
                .w(px(520.))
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

pub fn lock_screen(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let lock_input = Input::new(&app.master_lock_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(28.))
        .w_full()
        .text_size(px(13.))
        .text_color(t.text);
    let mut panel = col()
        .w(px(440.))
        .p(px(24.))
        .gap(px(12.))
        .items_center()
        .rounded(px(16.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(icon_box(
            Ic::Lock,
            t.accent_text,
            24.,
            52.,
            14.,
            t.accent_soft,
        ))
        .child(bold("Apilogue 已锁定", 18., t.text))
        .child(normal(
            "请输入主密码解锁 · 主密码仅保存 PBKDF2 校验值",
            11.5,
            t.text_muted,
        ))
        .child(
            row()
                .w_full()
                .h(px(38.))
                .px(px(10.))
                .gap(px(8.))
                .rounded(px(9.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .child(icon(Ic::Lock, t.text_faint, 13.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(lock_input),
                ),
        );
    if let Some(feedback) = feedback_box(&t, &app.master_lock_feedback) {
        panel = panel.child(feedback);
    }
    panel = panel.child(
        row()
            .w_full()
            .gap(px(8.))
            .child(
                button(&t, BtnKind::Secondary, None, "退出应用", 34., false)
                    .id("lock-quit")
                    .on_click(cx.listener(|_, _, _, cx| cx.quit())),
            )
            .child(
                button(&t, BtnKind::Primary, Some(Ic::Lock), "解锁", 34., false)
                    .id("lock-unlock")
                    .on_click(cx.listener(|this, _, window, cx| this.unlock_app(window, cx))),
            ),
    );
    panel = panel.child(
        div()
            .w_full()
            .pt(px(4.))
            .child(normal(
                "按 Enter 解锁 · 锁定期间不运行定时监控与自动更新检查",
                10.,
                t.text_faint,
            )),
    );
    div()
        .id("app-lock-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.bg)
        .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, _| {}))
        .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, _| {}))
        .child(panel)
        .into_any_element()
}
