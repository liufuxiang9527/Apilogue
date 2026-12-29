//! UX-09 desktop window state: persist size / position / maximized state in
//! `layout.json`, restore safely on startup and keep at least part of the
//! window reachable when a saved position falls outside current displays.
//!
//! NOTE: this module deliberately uses raw `gpui_kit::px` (OS window logical
//! pixels), never the UX-10 UI-scale `scale::px`, because window bounds are
//! not affected by in-app interface zoom.

use apilogue_storage::WindowStateData;
use gpui_kit::*;

/// Default fresh-launch placement (matches the original fixed window).
pub const DEFAULT_WINDOW_X: f32 = 24.0;
pub const DEFAULT_WINDOW_Y: f32 = 24.0;
pub const DEFAULT_WINDOW_WIDTH: f32 = 1568.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 968.0;
/// Visible horizontal strip required to keep an off-edge window where it is.
const KEEP_VISIBLE_X: f32 = 160.0;
/// Visible vertical strip (title bar) required at the top of the window.
const KEEP_VISIBLE_Y: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowPlacement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for WindowPlacement {
    fn default() -> Self {
        default_placement()
    }
}

pub fn default_placement() -> WindowPlacement {
    WindowPlacement {
        x: DEFAULT_WINDOW_X,
        y: DEFAULT_WINDOW_Y,
        width: DEFAULT_WINDOW_WIDTH,
        height: DEFAULT_WINDOW_HEIGHT,
        maximized: false,
    }
}

impl WindowPlacement {
    pub fn to_state(&self) -> WindowStateData {
        WindowStateData {
            x: self.x.round() as i32,
            y: self.y.round() as i32,
            width: self.width.round().max(1.0) as u32,
            height: self.height.round().max(1.0) as u32,
            maximized: self.maximized,
        }
        .normalized()
    }

    pub fn from_state(state: &WindowStateData) -> Self {
        let state = state.clone().normalized();
        Self {
            x: state.x as f32,
            y: state.y as f32,
            width: state.width as f32,
            height: state.height as f32,
            maximized: state.maximized,
        }
    }
}

/// Convert the current GPUI window bounds into a persisted placement. For
/// maximized / fullscreen windows GPUI reports the restore bounds, which is
/// exactly what we want to remember for the next windowed session.
pub fn placement_from_window_bounds(bounds: &WindowBounds) -> WindowPlacement {
    let (b, maximized) = match bounds {
        WindowBounds::Windowed(b) => (b, false),
        WindowBounds::Maximized(b) => (b, true),
        WindowBounds::Fullscreen(b) => (b, true),
    };
    WindowPlacement {
        x: f32::from(b.origin.x),
        y: f32::from(b.origin.y),
        width: f32::from(b.size.width).max(1.0),
        height: f32::from(b.size.height).max(1.0),
        maximized,
    }
}

/// Logical minimum window size shared by `WindowOptions::window_min_size` and
/// restore clamping (UX-18). GPUI converts logical pixels to physical pixels
/// using the current monitor DPI scale (150% / 200% etc.).
pub fn window_min_size() -> Size<Pixels> {
    size(
        px(WindowStateData::MIN_WIDTH as f32),
        px(WindowStateData::MIN_HEIGHT as f32),
    )
}

/// Human-readable system DPI / display scale percentage (100 / 125 / 150 / 200).
pub fn display_scale_percent(scale_factor: f32) -> u32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        (scale_factor * 100.0).round() as u32
    } else {
        100
    }
}

/// Build GPUI window bounds for `WindowOptions` / restore.
pub fn window_bounds_for_restore(placement: &WindowPlacement) -> WindowBounds {
    let b = Bounds::new(
        point(px(placement.x), px(placement.y)),
        size(px(placement.width), px(placement.height)),
    );
    if placement.maximized {
        WindowBounds::Maximized(b)
    } else {
        WindowBounds::Windowed(b)
    }
}

/// Validate a saved placement against the visible bounds of available
/// displays `(x, y, width, height)`.
///
/// - No saved state → default 24,24 / 1568×968 windowed.
/// - Dimensions are normalized (min 1360×860), then fitted to the target
///   display when larger.
/// - Completely off-screen or mostly hidden windows are re-centered on the
///   best overlapping (or primary) display.
/// - Partially off-edge windows are clamped so a 160px horizontal strip and
///   the 48px title bar stay reachable.
pub fn resolve_window_placement(
    saved: Option<&WindowStateData>,
    displays: &[(f32, f32, f32, f32)],
) -> WindowPlacement {
    let Some(saved) = saved else {
        return default_placement();
    };
    let mut p = WindowPlacement::from_state(saved);
    if displays.is_empty() {
        return p;
    }

    let overlap_area = |d: &(f32, f32, f32, f32), p: &WindowPlacement| -> f32 {
        let (dx, dy, dw, dh) = *d;
        let ox = (p.x + p.width).min(dx + dw) - p.x.max(dx);
        let oy = (p.y + p.height).min(dy + dh) - p.y.max(dy);
        if ox > 0.0 && oy > 0.0 {
            ox * oy
        } else {
            0.0
        }
    };
    let mut best = 0usize;
    let mut best_area = -1.0_f32;
    for (idx, display) in displays.iter().enumerate() {
        let area = overlap_area(display, &p);
        if area > best_area {
            best_area = area;
            best = idx;
        }
    }
    let (dx, dy, dw, dh) = displays[best];
    let min_w = (WindowStateData::MIN_WIDTH as f32).min(dw);
    let min_h = (WindowStateData::MIN_HEIGHT as f32).min(dh);
    let fitted_w = p.width.min(dw).max(min_w);
    let fitted_h = p.height.min(dh).max(min_h);

    if best_area <= 0.0 {
        // Completely outside every display: recenter on the primary display.
        p.width = fitted_w;
        p.height = fitted_h;
        p.x = dx + ((dw - p.width) / 2.0).max(0.0);
        p.y = dy + ((dh - p.height) / 2.0).max(0.0);
        return p;
    }

    p.width = fitted_w;
    p.height = fitted_h;
    let keep_x = KEEP_VISIBLE_X.min(p.width);
    let keep_y = KEEP_VISIBLE_Y.min(p.height);
    let titlebar_reachable = p.x + p.width >= dx + keep_x
        && p.x <= dx + dw - keep_x
        && p.y >= dy
        && p.y <= dy + dh - keep_y;
    if !titlebar_reachable {
        p.x = dx + ((dw - p.width) / 2.0).max(0.0);
        p.y = dy + ((dh - p.height) / 2.0).max(0.0);
    } else {
        p.x = p.x.clamp(dx - p.width + keep_x, dx + dw - keep_x);
        p.y = p.y.clamp(dy, dy + dh - keep_y);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::{
        display_scale_percent, placement_from_window_bounds, resolve_window_placement,
        window_bounds_for_restore, window_min_size, WindowPlacement,
    };
    use apilogue_storage::WindowStateData;
    use gpui_kit::px;

    fn display(x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
        (x, y, w, h)
    }

    #[test]
    fn window_state_restores_clamps_and_recovers_from_offscreen_positions() {
        // Fresh launch keeps the original default bounds.
        assert_eq!(
            resolve_window_placement(None, &[display(0.0, 0.0, 1920.0, 1040.0)]),
            WindowPlacement {
                x: 24.0,
                y: 24.0,
                width: 1568.0,
                height: 968.0,
                maximized: false,
            }
        );

        // Valid saved placement round-trips exactly (including maximized flag).
        let saved = WindowStateData {
            x: 200,
            y: 120,
            width: 1500,
            height: 900,
            maximized: true,
        };
        assert_eq!(
            resolve_window_placement(Some(&saved), &[display(0.0, 0.0, 1920.0, 1040.0)]),
            WindowPlacement {
                x: 200.0,
                y: 120.0,
                width: 1500.0,
                height: 900.0,
                maximized: true,
            }
        );
        assert_eq!(
            placement_from_window_bounds(&window_bounds_for_restore(
                &resolve_window_placement(Some(&saved), &[display(0.0, 0.0, 1920.0, 1040.0)])
            )),
            WindowPlacement {
                x: 200.0,
                y: 120.0,
                width: 1500.0,
                height: 900.0,
                maximized: true,
            }
        );

        // Tiny / absurd sizes are normalized to the minimum window size.
        let tiny = WindowStateData {
            x: 50,
            y: 40,
            width: 100,
            height: 100,
            maximized: false,
        };
        let fixed = resolve_window_placement(Some(&tiny), &[display(0.0, 0.0, 1920.0, 1040.0)]);
        assert_eq!((fixed.width, fixed.height), (1360.0, 860.0));
        assert_eq!((fixed.x, fixed.y), (50.0, 40.0));

        // Completely off-screen positions recenter on the primary display.
        let off = WindowStateData {
            x: 9000,
            y: 8000,
            width: 1500,
            height: 900,
            maximized: false,
        };
        let centered = resolve_window_placement(Some(&off), &[display(0.0, 0.0, 1920.0, 1040.0)]);
        assert_eq!((centered.x, centered.y), (210.0, 70.0));

        // Secondary display to the right is chosen when the saved window is there.
        let on_second = WindowStateData {
            x: 2100,
            y: 80,
            width: 1500,
            height: 900,
            maximized: false,
        };
        let second = resolve_window_placement(
            Some(&on_second),
            &[
                display(0.0, 0.0, 1920.0, 1040.0),
                display(1920.0, 0.0, 2560.0, 1440.0),
            ],
        );
        assert_eq!((second.x, second.y), (2100.0, 80.0));

        // Mostly off the right edge (only 70px visible) recenters safely.
        let right = WindowStateData {
            x: 1850,
            y: 100,
            width: 1568,
            height: 968,
            maximized: false,
        };
        let recentered_right =
            resolve_window_placement(Some(&right), &[display(0.0, 0.0, 1920.0, 1040.0)]);
        assert_eq!(recentered_right.x, 176.0);

        // A comfortably visible left overhang (368px on screen) is preserved.
        let left = WindowStateData {
            x: -1200,
            y: 100,
            width: 1568,
            height: 968,
            maximized: false,
        };
        let kept =
            resolve_window_placement(Some(&left), &[display(0.0, 0.0, 1920.0, 1040.0)]);
        assert_eq!((kept.x, kept.y), (-1200.0, 100.0));

        // Mostly above the display recenters (title bar unreachable).
        let above = WindowStateData {
            x: 100,
            y: -900,
            width: 1568,
            height: 968,
            maximized: false,
        };
        let recentered =
            resolve_window_placement(Some(&above), &[display(0.0, 0.0, 1920.0, 1040.0)]);
        assert!(recentered.y >= 0.0);
        assert_eq!(recentered.x, 176.0);

        // Oversized saved windows are fitted to the display.
        let huge = WindowStateData {
            x: 0,
            y: 0,
            width: 5000,
            height: 3000,
            maximized: false,
        };
        let fitted = resolve_window_placement(Some(&huge), &[display(0.0, 0.0, 1920.0, 1040.0)]);
        assert_eq!((fitted.width, fitted.height), (1920.0, 1040.0));

        // Without display info the normalized saved placement is kept.
        let no_display = resolve_window_placement(Some(&tiny), &[]);
        assert_eq!(
            (
                no_display.x,
                no_display.y,
                no_display.width,
                no_display.height
            ),
            (50.0, 40.0, 1360.0, 860.0)
        );

        // UX-18: mixed-DPI multi-monitor layout. GPUI reports display bounds in
        // logical pixels: a 2560×1440 monitor at 150% appears as 1707×960.
        let mixed = [
            display(0.0, 0.0, 1920.0, 1040.0),
            display(1920.0, 0.0, 1707.0, 960.0),
        ];
        let on_hi_dpi = WindowStateData {
            x: 2200,
            y: 80,
            width: 1500,
            height: 900,
            maximized: false,
        };
        let placed = resolve_window_placement(Some(&on_hi_dpi), &mixed);
        assert_eq!(
            (placed.x, placed.y, placed.width, placed.height),
            (2200.0, 80.0, 1500.0, 900.0)
        );
        // An oversized window on the 150% monitor shrinks to its logical size.
        let huge_hi = WindowStateData {
            x: 2000,
            y: 0,
            width: 4000,
            height: 3000,
            maximized: false,
        };
        let fitted_hi = resolve_window_placement(Some(&huge_hi), &mixed);
        assert_eq!((fitted_hi.width, fitted_hi.height), (1707.0, 960.0));
        // Unplugging the secondary monitor recenters a window that was there.
        let recovered = resolve_window_placement(Some(&on_hi_dpi), &mixed[..1]);
        assert_eq!(recovered.width, 1500.0);
        assert!(recovered.x >= 0.0 && recovered.x + recovered.width <= 1920.0);
        assert_eq!(recovered.y, 70.0);

        assert_eq!(display_scale_percent(1.0), 100);
        assert_eq!(display_scale_percent(1.25), 125);
        assert_eq!(display_scale_percent(1.5), 150);
        assert_eq!(display_scale_percent(2.0), 200);
        assert_eq!(display_scale_percent(0.0), 100);
        assert_eq!(window_min_size().width, px(1360.0));
        assert_eq!(window_min_size().height, px(860.0));
    }
}
