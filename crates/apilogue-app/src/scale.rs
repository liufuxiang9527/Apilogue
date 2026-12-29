//! UX-10 interface scaling.
//!
//! All UI code builds layouts with `px(...)` in design pixels. When the user
//! picks a non-100% interface zoom we want the whole UI — text, spacing, icons,
//! panels and modals — to scale together. Instead of touching thousands of
//! layout literals, UI modules import [`px`] from this module (shadowing the
//! glob-imported `gpui_kit::px`), and [`ApilogueApp::render`] sets the active
//! factor before building the element tree.
//!
//! The window itself keeps its logical size; the scale factor is applied on the
//! main (UI) thread only, so the thread-local cell is safe and cheap.

use std::cell::Cell;

use gpui_kit::{px as raw_px, Pixels};

/// Interface zoom choices offered in Settings → 外观与语言 (UX-10).
pub const UI_SCALE_OPTIONS: [u32; 4] = [90, 100, 110, 125];

/// Default interface scale (percent).
pub const DEFAULT_UI_SCALE: u32 = 100;

/// Default code font size in pixels (UX-10).
pub const DEFAULT_CODE_FONT_SIZE: u32 = 13;

/// Minimum / maximum code font size in pixels.
pub const CODE_FONT_SIZE_MIN: u32 = 10;
pub const CODE_FONT_SIZE_MAX: u32 = 18;

thread_local! {
    static UI_SCALE_PERCENT: Cell<u32> = const { Cell::new(DEFAULT_UI_SCALE) };
}

/// Only the four designed zoom levels are valid; anything else falls back to 100%.
pub fn normalize_ui_scale(percent: u32) -> u32 {
    if UI_SCALE_OPTIONS.contains(&percent) {
        percent
    } else {
        DEFAULT_UI_SCALE
    }
}

/// Normalize the persisted code font size into 10–18 px (fallback 13 px).
pub fn normalize_code_font_size(size: u32) -> u32 {
    if (CODE_FONT_SIZE_MIN..=CODE_FONT_SIZE_MAX).contains(&size) {
        size
    } else {
        DEFAULT_CODE_FONT_SIZE
    }
}

/// Step the code font size by `delta`, clamping to 10–18 px.
pub fn stepped_code_font_size(current: u32, delta: i32) -> u32 {
    let base = normalize_code_font_size(current) as i32;
    (base + delta).clamp(CODE_FONT_SIZE_MIN as i32, CODE_FONT_SIZE_MAX as i32) as u32
}

/// Apply an interface scale percentage for subsequent element construction.
pub fn set_ui_scale(percent: u32) {
    UI_SCALE_PERCENT.with(|cell| cell.set(normalize_ui_scale(percent)));
}

/// Current interface scale percentage (90 / 100 / 110 / 125).
pub fn ui_scale_percent() -> u32 {
    UI_SCALE_PERCENT.with(|cell| cell.get())
}

/// Current interface scale factor (0.9 / 1.0 / 1.1 / 1.25).
pub fn ui_scale_factor() -> f32 {
    ui_scale_percent() as f32 / 100.0
}

/// Design pixels → physical logical pixels, honoring the active UI scale.
pub fn px(v: f32) -> Pixels {
    raw_px(v * ui_scale_factor())
}

/// Convert a window-local coordinate (raw logical pixels from pointer events)
/// back into design pixels so click / drag math matches the scaled layout.
pub fn to_logical(v: f32) -> f32 {
    v / ui_scale_factor()
}

/// Inverse of [`to_logical`]: design pixels → window-local pixels.
pub fn to_window(v: f32) -> f32 {
    v * ui_scale_factor()
}

/// Available logical window width for a nominal 1568px design window at the
/// current scale (used to estimate code wrap columns / clamp popovers).
pub fn logical_viewport_width() -> f32 {
    1568.0 / ui_scale_factor()
}

/// Available logical window height for a nominal 968px design window.
pub fn logical_viewport_height() -> f32 {
    968.0 / ui_scale_factor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_scale_and_code_font_size_helpers_normalize_and_scale() {
        assert_eq!(normalize_ui_scale(90), 90);
        assert_eq!(normalize_ui_scale(125), 125);
        assert_eq!(normalize_ui_scale(95), 100);
        assert_eq!(normalize_ui_scale(0), 100);

        assert_eq!(normalize_code_font_size(13), 13);
        assert_eq!(normalize_code_font_size(10), 10);
        assert_eq!(normalize_code_font_size(18), 18);
        assert_eq!(normalize_code_font_size(9), 13);
        assert_eq!(normalize_code_font_size(99), 13);
        assert_eq!(stepped_code_font_size(13, 1), 14);
        assert_eq!(stepped_code_font_size(18, 1), 18);
        assert_eq!(stepped_code_font_size(10, -1), 10);

        set_ui_scale(125);
        assert_eq!(ui_scale_percent(), 125);
        assert!((ui_scale_factor() - 1.25).abs() < 0.001);
        assert!((to_logical(125.0) - 100.0).abs() < 0.001);
        assert!((to_window(100.0) - 125.0).abs() < 0.001);
        assert_eq!(px(100.0), raw_px(125.0));
        assert!((logical_viewport_width() - 1254.4).abs() < 0.1);

        set_ui_scale(100);
        assert_eq!(px(100.0), raw_px(100.0));
        set_ui_scale(999);
        assert_eq!(ui_scale_percent(), 100);
    }
}
