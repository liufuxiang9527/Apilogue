//! Shared visual primitives for the static UI pages.
//! Every style value maps back to docs/design/DESIGN.md tokens.
#![allow(dead_code)]

use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use gpui_kit::*;
use crate::scale::px;

pub const UI_FONT: &str = crate::fonts::UI_FONT_FAMILY;
pub use crate::fonts::{mono_family, mono_text_font, ui_text_font};

pub fn row() -> Div {
    div().flex().flex_row().items_center()
}

pub fn col() -> Div {
    div().flex().flex_col()
}

/// Shared checkbox square used in toggle rows (checked shows the primary check).
pub fn checkbox_box(checked: bool, t: &Tokens) -> AnyElement {
    if checked {
        div()
            .flex_none()
            .size(px(16.))
            .rounded(px(4.))
            .bg(t.accent)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::Check, t.on_accent, 10.))
            .into_any_element()
    } else {
        div()
            .flex_none()
            .size(px(16.))
            .rounded(px(4.))
            .bg(t.input)
            .border_1()
            .border_color(t.line_3)
            .into_any_element()
    }
}

pub fn card(t: &Tokens) -> Div {
    col()
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .rounded(px(12.))
        .overflow_hidden()
}

/// Translate a static UI source string through the locale resources when a
/// non-Chinese UI language is active. Strings without a translation (including
/// user content) pass through unchanged.
fn localize_ui_text(s: impl Into<SharedString>) -> SharedString {
    let shared: SharedString = s.into();
    if crate::i18n::current_language() == crate::i18n::Language::ZhCn {
        return shared;
    }
    let text = shared.as_ref();
    if !text
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    {
        return shared;
    }
    SharedString::from(crate::i18n::tr(text))
}

/// Raw text primitives for user-authored content (collection / request /
/// workspace / variable names, values, responses). Unlike `txt` / `normal`
/// these never consult the locale resources (I18N-08).
pub fn raw_txt(s: impl Into<SharedString>, size: f32, color: Rgba, weight: FontWeight) -> Div {
    div()
        .child(s.into())
        .font(ui_text_font())
        .text_size(px(size))
        .text_color(color)
        .font_weight(weight)
        .whitespace_nowrap()
        .line_height(relative(1.35))
}

pub fn raw_normal(s: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    raw_txt(s, size, color, FontWeight::NORMAL)
}

pub fn raw_semibold(s: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    raw_txt(s, size, color, FontWeight::SEMIBOLD)
}

pub fn raw_bold(s: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    raw_txt(s, size, color, FontWeight::BOLD)
}

/// Single-line, non-wrapping text.
pub fn txt(s: impl Into<SharedString>, size: f32, color: Rgba, weight: FontWeight) -> Div {
    div()
        .child(localize_ui_text(s))
        .font(ui_text_font())
        .text_size(px(size))
        .text_color(color)
        .font_weight(weight)
        .whitespace_nowrap()
        .line_height(relative(1.35))
}

pub fn mono(s: impl Into<SharedString>, size: f32, color: Rgba, weight: FontWeight) -> Div {
    txt(s, size, color, weight)
        .font(mono_text_font())
        .font_weight(weight)
}

/// Wrapping paragraph text (for descriptions and notes).
pub fn paragraph(s: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    div()
        .child(localize_ui_text(s))
        .font(ui_text_font())
        .text_size(px(size))
        .text_color(color)
        .font_weight(FontWeight::NORMAL)
        .line_height(relative(1.55))
}

pub fn paragraph_muted(s: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    div()
        .child(localize_ui_text(s))
        .font(ui_text_font())
        .text_size(px(size))
        .text_color(color)
        .font_weight(FontWeight::MEDIUM)
        .line_height(relative(1.55))
}

pub fn normal(s: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    txt(s, size, color, FontWeight::NORMAL)
}

pub fn semibold(s: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    txt(s, size, color, FontWeight::SEMIBOLD)
}

pub fn bold(s: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    txt(s, size, color, FontWeight::BOLD)
}

pub fn dot(size: f32, color: Rgba) -> Div {
    div().flex_none().size(px(size)).rounded(px(size / 2.0)).bg(color)
}

pub fn hline(t: &Tokens) -> Div {
    div().w_full().h(px(1.)).flex_none().bg(t.line)
}

pub fn icon_box(ic: Ic, color: Rgba, ic_size: f32, box_size: f32, radius: f32, bg: Rgba) -> Div {
    div()
        .flex_none()
        .size(px(box_size))
        .rounded(px(radius))
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .child(icon(ic, color, ic_size))
}

/// Icon-only button with hover background.
pub fn icon_btn(ic: Ic, color: Rgba, ic_size: f32, box_size: f32, hover_bg: Rgba) -> Div {
    div()
        .flex_none()
        .size(px(box_size))
        .rounded(px(7.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(color)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(icon(ic, color, ic_size))
}

/* ---------------- methods ---------------- */

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Del,
    Ws,
}

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Del => "DEL",
            Method::Ws => "WS",
        }
    }

    pub fn colors(self, t: &Tokens) -> (Rgba, Rgba) {
        match self {
            Method::Get => (t.m_get, t.m_get_bg),
            Method::Post => (t.m_post, t.m_post_bg),
            Method::Put => (t.m_put, t.m_put_bg),
            Method::Patch => (t.m_patch, t.m_patch_bg),
            Method::Del => (t.m_del, t.m_del_bg),
            Method::Ws => (t.m_ws, t.m_ws_bg),
        }
    }
}

pub fn method_tag(t: &Tokens, m: Method, h: f32, min_w: f32, font: f32) -> Div {
    let (fg, bg) = m.colors(t);
    div()
        .flex_none()
        .h(px(h))
        .min_w(px(min_w))
        .px(px(4.))
        .rounded(px(4.))
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .child(mono(m.label(), font, fg, FontWeight::BOLD))
}

/* ---------------- pills / badges ---------------- */

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Danger,
    Neutral,
}

pub fn tone_colors(t: &Tokens, tone: Tone) -> (Rgba, Rgba, Rgba) {
    // (foreground, background, border)
    match tone {
        Tone::Ok => (t.ok_text, t.ok_soft, t.accent_line),
        Tone::Warn => (t.warn_text, t.warn_soft, alpha_hex(0xfbbf24, 0.26)),
        Tone::Danger => (t.danger_text, t.danger_soft, alpha_hex(0xf87171, 0.28)),
        Tone::Neutral => (t.text_muted, t.panel, t.line),
    }
}

pub fn alpha_hex(rgb: u32, a: f32) -> Rgba {
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u32;
    rgba(((rgb & 0x00ff_ffff) << 8) | a)
}

pub fn pill(t: &Tokens, tone: Tone, ic: Option<Ic>, label: impl Into<SharedString>) -> Div {
    let (fg, bg, border) = tone_colors(t, tone);
    let mut el = row()
        .flex_none()
        .h(px(22.))
        .px(px(8.))
        .rounded(px(11.))
        .bg(bg)
        .border_1()
        .border_color(border)
        .gap(px(5.))
        .child(txt(label, 11., fg, FontWeight::SEMIBOLD));
    if let Some(ic) = ic {
        el = el.child(icon(ic, fg, 11.));
    }
    el
}

pub fn tag(_t: &Tokens, fg: Rgba, bg: Rgba, label: impl Into<SharedString>) -> Div {
    row()
        .flex_none()
        .h(px(20.))
        .px(px(6.))
        .rounded(px(5.))
        .bg(bg)
        .child(txt(label, 10., fg, FontWeight::SEMIBOLD))
}

/* ---------------- buttons ---------------- */

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Ghost,
    Soft,
    DangerSoft,
}

pub fn button(
    t: &Tokens,
    kind: BtnKind,
    ic: Option<Ic>,
    label: &str,
    height: f32,
    sm: bool,
) -> Div {
    let font_size = if sm { 12. } else { 12.5 };
    let (fg, bg, border) = match kind {
        BtnKind::Primary => (t.on_accent, t.accent, t.accent),
        BtnKind::Secondary => (t.text_2, t.panel, t.line_2),
        BtnKind::Ghost => (t.text_muted, rgba(0x00000000), rgba(0x00000000)),
        BtnKind::Soft => (t.accent_text, t.accent_soft, t.accent_soft),
        BtnKind::DangerSoft => (t.danger_text, t.danger_soft, t.danger_soft),
    };
    let hover_bg = match kind {
        BtnKind::Primary => if t.is_dark { rgb(0x4ae2ae) } else { rgb(0x10a97a) },
        BtnKind::Secondary | BtnKind::Ghost => t.panel_2,
        BtnKind::Soft => alpha_hex(0x34d399, 0.20),
        BtnKind::DangerSoft => alpha_hex(0xf87171, 0.18),
    };
    let weight = if kind == BtnKind::Primary { FontWeight::BOLD } else { FontWeight::MEDIUM };
    let mut el = row()
        .flex_none()
        .h(px(height))
        .px(px(if sm { 10. } else { 13. }))
        .gap(px(6.))
        .rounded(px(if sm { 7. } else { 8. }))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg));
    if let Some(ic) = ic {
        el = el.child(icon(ic, fg, 13.));
    }
    el.child(txt(label, font_size, fg, weight))
}

/* ---------------- misc ---------------- */

pub fn section_label(label: &str, color: Rgba) -> Div {
    div()
        .child(crate::i18n::tr(label))
        .text_size(px(10.5))
        .text_color(color)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
}

/// Empty space of given size.
pub fn spacer(w: f32, h: f32) -> Div {
    div().flex_none().w(px(w)).h(px(h))
}

/// A 1px vertical divider.
pub fn vline(t: &Tokens, h: f32) -> Div {
    div().flex_none().w(px(1.)).h(px(h)).bg(t.line_2)
}

/// Small `kbd` keycap.
pub fn kbd(t: &Tokens, label: &str) -> Div {
    div()
        .px(px(5.))
        .h(px(16.))
        .rounded(px(4.))
        .border_1()
        .border_color(t.line_2)
        .bg(t.panel)
        .flex()
        .items_center()
        .child(mono(label, 10., t.text_muted, FontWeight::SEMIBOLD))
}
