//! CLI human-readable output language selection (`--lang` / `APILOGUE_LANG`).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CliLang {
    #[default]
    ZhCn,
    EnUs,
}

impl CliLang {
    pub fn id(self) -> &'static str {
        match self {
            CliLang::ZhCn => "zh-CN",
            CliLang::EnUs => "en-US",
        }
    }

    pub fn from_id(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_lowercase().replace('_', "-");
        match normalized.as_str() {
            "zh" | "zh-cn" | "zh-hans" | "cn" => Some(CliLang::ZhCn),
            "en" | "en-us" | "en-gb" => Some(CliLang::EnUs),
            _ => None,
        }
    }

    pub fn detect(env_value: Option<&str>) -> Self {
        env_value
            .and_then(Self::from_id)
            .unwrap_or(CliLang::ZhCn)
    }

    pub fn is_en(self) -> bool {
        matches!(self, CliLang::EnUs)
    }

    /// Pick Chinese or English text for the selected language.
    pub fn m(self, zh: impl Into<String>, en: impl Into<String>) -> String {
        match self {
            CliLang::ZhCn => zh.into(),
            CliLang::EnUs => en.into(),
        }
    }
}
