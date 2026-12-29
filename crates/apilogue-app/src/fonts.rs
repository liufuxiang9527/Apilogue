//! UX-17 font handling: explicit CJK fallback chains for UI / monospace text
//! and the selectable monospace font family.
//!
//! GPUI resolves missing glyphs through the `FontFallbacks` list attached to
//! the style. Windows' DirectWrite fallback is automatic in many cases, but
//! spelling out CJK families makes Chinese rendering and code-area alignment
//! deterministic across systems (Windows Microsoft YaHei, macOS PingFang,
//! Linux Noto CJK).

use std::cell::Cell;

use gpui_kit::{Font, FontFallbacks};

/// Primary UI text family (kept as before for visual regression stability).
pub const UI_FONT_FAMILY: &str = "Microsoft YaHei UI";

/// CJK-aware fallback chain for UI text.
pub const UI_FALLBACK_FAMILIES: &[&str] = &[
    "Microsoft YaHei UI",
    "Microsoft YaHei",
    "Segoe UI",
    "PingFang SC",
    "Noto Sans CJK SC",
    "SimSun",
];

/// CJK-aware fallback chain for monospace / code text. A monospace CJK font
/// (Sarasa Mono SC / NSimSun) is preferred first so 2-column Chinese glyphs
/// line up with ASCII columns in code blocks and logs.
pub const MONO_FALLBACK_FAMILIES: &[&str] = &[
    "Sarasa Mono SC",
    "NSimSun",
    "SimSun",
    "Microsoft YaHei UI",
    "PingFang SC",
    "Noto Sans Mono CJK SC",
];

/// Selectable monospace font families (Appearance → 显示与语言 → 等宽字体).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonoFont {
    Consolas,
    CascadiaCode,
    JetBrainsMono,
    CourierNew,
}

impl MonoFont {
    pub const ALL: [MonoFont; 4] = [
        MonoFont::Consolas,
        MonoFont::CascadiaCode,
        MonoFont::JetBrainsMono,
        MonoFont::CourierNew,
    ];

    pub fn id(self) -> &'static str {
        match self {
            MonoFont::Consolas => "consolas",
            MonoFont::CascadiaCode => "cascadia_code",
            MonoFont::JetBrainsMono => "jetbrains_mono",
            MonoFont::CourierNew => "courier_new",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MonoFont::Consolas => "Consolas",
            MonoFont::CascadiaCode => "Cascadia Code",
            MonoFont::JetBrainsMono => "JetBrains Mono",
            MonoFont::CourierNew => "Courier New",
        }
    }

    pub fn family(self) -> &'static str {
        match self {
            MonoFont::Consolas => "Consolas",
            MonoFont::CascadiaCode => "Cascadia Code",
            MonoFont::JetBrainsMono => "JetBrains Mono",
            MonoFont::CourierNew => "Courier New",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "cascadia_code" | "cascadia" => MonoFont::CascadiaCode,
            "jetbrains_mono" | "jetbrains" => MonoFont::JetBrainsMono,
            "courier_new" | "courier" => MonoFont::CourierNew,
            _ => MonoFont::Consolas,
        }
    }
}

thread_local! {
    static ACTIVE_MONO_FONT: Cell<MonoFont> = const { Cell::new(MonoFont::Consolas) };
}

/// Apply the user's monospace font choice before rendering the UI.
pub fn set_mono_font(font: MonoFont) {
    ACTIVE_MONO_FONT.with(|cell| cell.set(font));
}

pub fn active_mono_font() -> MonoFont {
    ACTIVE_MONO_FONT.with(|cell| cell.get())
}

/// Active monospace family name (`&'static str` so it can be used anywhere a
/// constant font name was previously substituted).
pub fn mono_family() -> &'static str {
    active_mono_font().family()
}

pub fn ui_fallbacks() -> FontFallbacks {
    FontFallbacks::from_fonts(UI_FALLBACK_FAMILIES.iter().map(|s| (*s).to_string()).collect())
}

pub fn mono_fallbacks() -> FontFallbacks {
    FontFallbacks::from_fonts(
        MONO_FALLBACK_FAMILIES
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    )
}

/// GPUI font description for UI text with CJK fallbacks.
pub fn ui_text_font() -> Font {
    Font {
        family: UI_FONT_FAMILY.into(),
        fallbacks: Some(ui_fallbacks()),
        ..Default::default()
    }
}

/// GPUI font description for monospace text using the active family plus the
/// CJK monospace fallback chain.
pub fn mono_text_font() -> Font {
    Font {
        family: mono_family().into(),
        fallbacks: Some(mono_fallbacks()),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        active_mono_font, mono_fallbacks, mono_family, mono_text_font, set_mono_font, ui_fallbacks,
        ui_text_font, MonoFont, MONO_FALLBACK_FAMILIES, UI_FALLBACK_FAMILIES,
    };

    #[test]
    fn mono_font_registry_roundtrips_and_fallbacks_cover_cjk() {
        for font in MonoFont::ALL {
            assert_eq!(MonoFont::from_id(font.id()), font);
            assert!(!font.label().is_empty());
            assert!(!font.family().is_empty());
        }
        assert_eq!(MonoFont::from_id("unknown"), MonoFont::Consolas);
        assert_eq!(MonoFont::from_id("CASCADIA"), MonoFont::CascadiaCode);

        let original = active_mono_font();
        set_mono_font(MonoFont::JetBrainsMono);
        assert_eq!(active_mono_font(), MonoFont::JetBrainsMono);
        assert_eq!(mono_family(), "JetBrains Mono");
        assert_eq!(mono_text_font().family.as_ref(), "JetBrains Mono");
        set_mono_font(original);

        assert!(UI_FALLBACK_FAMILIES.contains(&"Microsoft YaHei UI"));
        assert!(MONO_FALLBACK_FAMILIES.contains(&"NSimSun"));
        assert!(ui_fallbacks()
            .fallback_list()
            .iter()
            .any(|name| name == "PingFang SC"));
        assert!(mono_fallbacks()
            .fallback_list()
            .iter()
            .any(|name| name == "Noto Sans Mono CJK SC"));
        assert_eq!(
            ui_text_font().fallbacks.as_ref().unwrap().fallback_list().len(),
            UI_FALLBACK_FAMILIES.len()
        );
        assert!(mono_text_font().fallbacks.is_some());
    }
}
