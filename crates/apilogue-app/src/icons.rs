//! Inline SVG icon set, mirroring `docs/design/mockups/icons.js`.
//! Icons are rendered through gpui-component's `Icon` with embedded SVG bytes,
//! so no asset registration is required for the app's own glyphs.
#![allow(dead_code)]

use gpui_kit::component::{Icon, Sizable};
use gpui_kit::*;
use crate::scale::px;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ic {
    Search,
    ChevDown,
    ChevUp,
    ChevRight,
    Plus,
    Folder,
    More,
    Clock,
    Settings,
    Globe,
    Min,
    Max,
    Close,
    Send,
    Play,
    Pause,
    Stop,
    Save,
    Copy,
    Check,
    Lock,
    Eye,
    EyeOff,
    Cloud,
    Refresh,
    Zap,
    Braces,
    Code,
    Wifi,
    Upload,
    Download,
    Shield,
    Alert,
    Info,
    File,
    Terminal,
    ArrowRight,
    History,
    Layers,
    Command,
    Package,
    Link,
    Database,
    Cookie,
    Sun,
    Pencil,
    Trash,
    Reload,
    Star,
    Camera,
    Diff,
    Swap,
    SplitRows,
    SplitColumns,
    Clipboard,
    Plug,
    Rss,
    LogoA,
}

impl Ic {
    pub fn body(self) -> &'static str {
        match self {
            Ic::Search => r#"<circle cx="11" cy="11" r="7.5"/><path d="m21 21-4.2-4.2"/>"#,
            Ic::ChevDown => r#"<path d="m6 9 6 6 6-6"/>"#,
            Ic::ChevUp => r#"<path d="m18 15-6-6-6 6"/>"#,
            Ic::ChevRight => r#"<path d="m9 18 6-6-6-6"/>"#,
            Ic::Plus => r#"<path d="M12 5v14M5 12h14"/>"#,
            Ic::Folder => r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>"#,
            Ic::More => r#"<circle cx="5" cy="12" r="1.6" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.6" fill="currentColor" stroke="none"/><circle cx="19" cy="12" r="1.6" fill="currentColor" stroke="none"/>"#,
            Ic::Clock => r#"<circle cx="12" cy="12" r="9.5"/><path d="M12 6.5V12l3.6 2.2"/>"#,
            Ic::Settings => r#"<path d="M4 21v-6M4 11V3M12 21v-8M12 9V3M20 21v-4M20 13V3M1.5 15h5M9.5 9h5M17.5 17h5"/>"#,
            Ic::Globe => r#"<circle cx="12" cy="12" r="9.5"/><path d="M2.5 12h19M12 2.5a14.3 14.3 0 0 0 0 19M12 2.5a14.3 14.3 0 0 1 0 19"/>"#,
            Ic::Min => r#"<path d="M5 12h14"/>"#,
            Ic::Max => r#"<rect x="5" y="5" width="14" height="14" rx="1.5"/>"#,
            Ic::Close => r#"<path d="M18 6 6 18M6 6l12 12"/>"#,
            Ic::Send => r#"<path d="M22 2 11 13M22 2l-7 20-4-9-9-4Z"/>"#,
            Ic::Play => r#"<path d="M7 4.5v15l12-7.5Z" fill="currentColor" stroke="none"/>"#,
            Ic::Pause => r#"<rect x="6" y="4" width="4.2" height="16" rx="1.2" fill="currentColor" stroke="none"/><rect x="13.8" y="4" width="4.2" height="16" rx="1.2" fill="currentColor" stroke="none"/>"#,
            Ic::Stop => r#"<rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor" stroke="none"/>"#,
            Ic::Save => r#"<path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><path d="M17 21v-8H7v8M7 3v5h8"/>"#,
            Ic::Copy => r#"<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>"#,
            Ic::Check => r#"<path d="m20 6-11 11-5-5"/>"#,
            Ic::Lock => r#"<rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7.5a4 4 0 0 1 8 0V11"/>"#,
            Ic::Eye => r#"<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/>"#,
            Ic::EyeOff => r#"<path d="M9.9 4.24A9.1 9.1 0 0 1 12 4c6.5 0 10 8 10 8a18.5 18.5 0 0 1-2.16 3.19M6.61 6.61A18.3 18.3 0 0 0 2 12s3.5 8 10 8a9.74 9.74 0 0 0 5.39-1.61"/><path d="M14.12 14.12a3 3 0 1 1-4.24-4.24M2 2l20 20"/>"#,
            Ic::Cloud => r#"<path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"/><path d="m9 12.5 2.2 2.2 4-4.2"/>"#,
            Ic::Refresh => r#"<path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><path d="M16 16h5v5"/>"#,
            Ic::Zap => r#"<path d="M13 2 3 14h9l-1 8 10-12h-9l1-8Z"/>"#,
            Ic::Braces => r#"<path d="M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1"/>"#,
            Ic::Code => r#"<path d="m16 18 6-6-6-6M8 6l-6 6 6 6"/>"#,
            Ic::Wifi => r#"<path d="M5 12.55a11 11 0 0 1 14.08 0M1.42 9a16 16 0 0 1 21.16 0M8.53 16.11a6 6 0 0 1 6.95 0M12 20h.01"/>"#,
            Ic::Upload => r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M17 8l-5-5-5 5M12 3v12"/>"#,
            Ic::Download => r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3"/>"#,
            Ic::Shield => r#"<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 11.5 2 2 4-4"/>"#,
            Ic::Alert => r#"<path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0zM12 9v4M12 17h.01"/>"#,
            Ic::Info => r#"<circle cx="12" cy="12" r="9.5"/><path d="M12 16v-4M12 8h.01"/>"#,
            Ic::File => r#"<path d="M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z"/><path d="M14 2v6h6M16 13H8M16 17H8M10 9H8"/>"#,
            Ic::Terminal => r#"<path d="m4 17 6-6-6-6M12 19h8"/>"#,
            Ic::Clipboard => r#"<rect x="8" y="2" width="8" height="4" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>"#,
            Ic::ArrowRight => r#"<path d="M5 12h14M12 5l7 7-7 7"/>"#,
            Ic::History => r#"<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5M12 7v5l3.5 2"/>"#,
            Ic::Layers => r#"<path d="m12 2 10 5-10 5L2 7Z"/><path d="m2 17 10 5 10-5M2 12l10 5 10-5"/>"#,
            Ic::Command => r#"<path d="M18 3a3 3 0 0 0-3 3v12a3 3 0 0 0 3 3 3 3 0 0 0 3-3 3 3 0 0 0-3-3H6a3 3 0 0 0-3 3 3 3 0 0 0 3 3 3 3 0 0 0 3-3V6a3 3 0 0 0-3-3 3 3 0 0 0-3 3 3 3 0 0 0 3 3h12a3 3 0 0 0 3-3 3 3 0 0 0-3-3z"/>"#,
            Ic::Package => r#"<path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><path d="M3.27 6.96 12 12.01l8.73-5.05M12 22.08V12"/>"#,
            Ic::Link => r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>"#,
            Ic::Database => r#"<ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5M3 12c0 1.66 4 3 9 3s9-1.34 9-3"/>"#,
            Ic::Cookie => r#"<path d="M12 2a10 10 0 1 0 10 10 4 4 0 0 1-5-5 4 4 0 0 1-5-5"/><path d="M8.5 8.5h.01M15.5 15.5h.01M12 12h.01M11 17h.01M7 14h.01"/>"#,
            Ic::Sun => r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41"/>"#,
            Ic::Pencil => r#"<path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/><path d="m15 5 4 4"/>"#,
            Ic::Trash => r#"<path d="M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#,
            Ic::Reload => r#"<path d="M3 12a9 9 0 1 0 2.64-6.36L3 8"/><path d="M3 3v5h5"/>"#,
            Ic::Star => r#"<path d="m12 2.6 3.09 6.26 6.91 1-5 4.87 1.18 6.88L12 18.39l-6.18 3.22L7 14.73l-5-4.87 6.91-1Z"/>"#,
            Ic::Camera => r#"<path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3Z"/><circle cx="12" cy="13" r="3"/>"#,
            Ic::Diff => r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/><path d="M6 10h3M6 14h3M15 10h3M15 14h3"/>"#,
            Ic::Swap => r#"<path d="m16 3 4 4-4 4"/><path d="M20 7H4"/><path d="m8 21-4-4 4-4"/><path d="M4 17h16"/>"#,
            Ic::SplitRows => r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 12h18"/>"#,
            Ic::SplitColumns => r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/>"#,
            Ic::Plug => r#"<path d="M9 2v6M15 2v6M7 8h10v4a5 5 0 0 1-5 5 5 5 0 0 1-5-5V8ZM12 17v5"/>"#,
            Ic::Rss => r#"<path d="M4 11a9 9 0 0 1 9 9M4 4a16 16 0 0 1 16 16M5 19h.01"/><circle cx="5" cy="19" r="1"/>"#,
            Ic::LogoA => r#"<path d="M5 19.5 12 4.5l7 15M8.1 13.6h7.8" stroke-width="2.6"/>"#,
        }
    }
}

/// Render an icon at `size` logical pixels with the given color.
pub fn icon(ic: Ic, color: Rgba, size: f32) -> Icon {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
        ic.body()
    );
    Icon::default()
        .data(svg.as_bytes())
        .text_color(color)
        .with_size(px(size))
}
