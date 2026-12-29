//! Transient toast notifications shown in the top-right corner (UX-11).

use crate::app::{ApilogueApp, ToastTone};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;
use crate::scale::px;

pub fn toast_overlay(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    if app.toasts.is_empty() {
        return div().into_any_element();
    }
    let mut layer = col()
        .id("toast-layer")
        .absolute()
        .top(px(56.))
        .right(px(18.))
        .w(px(360.))
        .gap(px(8.));
    for toast in &app.toasts {
        let (fg, border, ic) = match toast.tone {
            ToastTone::Success => (t.ok_text, alpha_hex(0x34d399, 0.42), Ic::Check),
            ToastTone::Info => (t.accent_text, t.accent_line, Ic::Info),
            ToastTone::Error => (t.danger_text, alpha_hex(0xf87171, 0.46), Ic::Alert),
        };
        let dismiss_id = toast.id.clone();
        layer = layer.child(
            row()
                .id(SharedString::from(format!("toast-{}", toast.id)))
                .w_full()
                .min_h(px(42.))
                .px(px(10.))
                .py(px(8.))
                .gap(px(8.))
                .rounded(px(10.))
                .bg(t.panel)
                .border_1()
                .border_color(border)
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.dismiss_toast(&dismiss_id, cx)
                }))
                .child(icon(ic, fg, 14.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(toast.message.clone(), 11.5, t.text_2)),
                )
                .child(icon(Ic::Close, t.text_faint, 11.)),
        );
    }
    layer.into_any_element()
}
