//! Shared destructive-action confirmation modal (UX-11).
//!
//! Used by delete / clear / permanently-delete actions across the workspace
//! so every irreversible (or recycle-bin-bound) action asks once before it runs.

use crate::app::ApilogueApp;
use crate::icons::Ic;
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;
use crate::scale::px;

pub fn confirm_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(dialog) = app.confirm_dialog.as_ref() else {
        return div().into_any_element();
    };

    let header = row()
        .gap(px(10.))
        .px(px(16.))
        .pt(px(14.))
        .pb(px(8.))
        .child(icon_box(
            Ic::Alert,
            t.danger_text,
            16.,
            32.,
            9.,
            t.danger_soft,
        ))
        .child(
            col()
                .gap(px(2.))
                .child(bold(dialog.title.clone(), 14., t.text))
                .child(normal("此操作需要确认", 10.5, t.text_faint)),
        );

    let body = div()
        .px(px(16.))
        .pb(px(12.))
        .child(paragraph(dialog.message.clone(), 12., t.text_2));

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
                normal(
                    "按 Esc 取消；确认后立即执行。",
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
                    button(&t, BtnKind::Secondary, None, "取消", 32., false)
                        .id("confirm-cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.close_confirm(cx))),
                )
                .child(
                    button(
                        &t,
                        BtnKind::DangerSoft,
                        Some(Ic::Trash),
                        &dialog.confirm_label,
                        32.,
                        false,
                    )
                    .id("confirm-accept")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.confirm_accept(window, cx)
                    })),
                ),
        );

    let panel = col()
        .id("confirm-panel")
        .role(Role::AlertDialog)
        .aria_label(crate::i18n::tr("确认操作"))
        .w(px(460.))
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
        .id("confirm-backdrop")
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
                this.close_confirm(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_confirm(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}
