//! UX-21 platform shortcut conventions + application menu bar.
//!
//! Windows / Linux use Ctrl as the primary modifier, macOS uses Cmd. GPUI's
//! `Modifiers::secondary(cx)` already resolves the platform primary modifier
//! for key events; this module centralizes the matching **display labels**
//! ("Ctrl+K" / "Cmd+K") and the native application menu definitions.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

use gpui_kit::*;

actions!(
    apilogue,
    [
        MenuOpenSearch,
        MenuOpenFindReplace,
        MenuSaveRequest,
        MenuNewRequest,
        MenuSendRequest,
        MenuToggleTheme,
        MenuOpenImport,
        MenuOpenRunner,
        MenuOpenEnvironment,
        MenuOpenWebdav,
        MenuOpenData,
        MenuOpenAppearance,
        MenuOpenAbout,
        MenuCheckUpdate,
        MenuOpenWebSocket,
        MenuOpenSse,
        MenuQuit,
    ]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformKind {
    Windows,
    Linux,
    MacOs,
}

impl PlatformKind {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            PlatformKind::MacOs
        } else if cfg!(target_os = "windows") {
            PlatformKind::Windows
        } else {
            PlatformKind::Linux
        }
    }

    /// Textual label of the primary shortcut modifier.
    pub fn primary_label(self) -> &'static str {
        match self {
            PlatformKind::MacOs => "Cmd",
            PlatformKind::Windows | PlatformKind::Linux => "Ctrl",
        }
    }
}

pub fn primary_label() -> &'static str {
    PlatformKind::current().primary_label()
}

/// Format `primary+suffix` for a platform, e.g. `Ctrl+Shift+F` / `Cmd+Shift+F`.
pub fn shortcut_label_for(platform: PlatformKind, suffix: &str) -> String {
    let suffix = suffix.trim();
    if suffix.is_empty() {
        platform.primary_label().to_string()
    } else {
        format!("{}+{}", platform.primary_label(), suffix)
    }
}

/// Format a shortcut for the running platform.
pub fn shortcut_label(suffix: &str) -> String {
    shortcut_label_for(PlatformKind::current(), suffix)
}

/// UX-06: customizable keyboard actions exposed in the Shortcuts settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ShortcutAction {
    GlobalSearch,
    FindReplace,
    SendRequest,
    SaveRequest,
    NewRequest,
}

impl ShortcutAction {
    pub const ALL: [ShortcutAction; 5] = [
        ShortcutAction::GlobalSearch,
        ShortcutAction::FindReplace,
        ShortcutAction::SendRequest,
        ShortcutAction::SaveRequest,
        ShortcutAction::NewRequest,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ShortcutAction::GlobalSearch => "global_search",
            ShortcutAction::FindReplace => "find_replace",
            ShortcutAction::SendRequest => "send_request",
            ShortcutAction::SaveRequest => "save_request",
            ShortcutAction::NewRequest => "new_request",
        }
    }

    pub fn from_id(id: &str) -> Option<ShortcutAction> {
        ShortcutAction::ALL.into_iter().find(|action| action.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            ShortcutAction::GlobalSearch => "全局搜索与命令面板",
            ShortcutAction::FindReplace => "跨集合查找与替换",
            ShortcutAction::SendRequest => "发送当前请求",
            ShortcutAction::SaveRequest => "保存当前请求",
            ShortcutAction::NewRequest => "新建请求",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ShortcutAction::GlobalSearch => "打开全局搜索 / 命令面板，在任意页面可用",
            ShortcutAction::FindReplace => "打开跨集合查找与替换弹窗，在任意页面可用",
            ShortcutAction::SendRequest => "在工作区发送当前标签页的请求",
            ShortcutAction::SaveRequest => "保存当前请求与工作区并清除草稿",
            ShortcutAction::NewRequest => "在当前集合新建并打开一个请求",
        }
    }

    pub fn default_binding(self) -> KeyBinding {
        let (key, shift) = match self {
            ShortcutAction::GlobalSearch => ("k", false),
            ShortcutAction::FindReplace => ("f", true),
            ShortcutAction::SendRequest => ("enter", false),
            ShortcutAction::SaveRequest => ("s", false),
            ShortcutAction::NewRequest => ("n", false),
        };
        KeyBinding {
            key: key.to_string(),
            primary: true,
            shift,
            alt: false,
        }
    }
}

/// UX-06: structured, platform-neutral key combination (`primary` is Ctrl on
/// Windows / Linux and Cmd on macOS). Persisted as a canonical string such as
/// `primary+shift+f` or `primary+enter`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyBinding {
    pub key: String,
    pub primary: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Normalize a key name coming from a GPUI keystroke or saved binding.
pub fn normalize_shortcut_key(raw: &str) -> Option<String> {
    let lowered = raw.trim().to_ascii_lowercase();
    let key = if lowered == "return" {
        "enter".to_string()
    } else {
        lowered
    };
    if key.is_empty() {
        return None;
    }
    let is_symbol = key.len() == 1
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-=[]\\;',./`".contains(c));
    let is_function = key.starts_with('f')
        && key.len() >= 2
        && key.len() <= 3
        && key[1..].chars().all(|c| c.is_ascii_digit())
        && key[1..]
            .parse::<u8>()
            .map(|n| (1..=12).contains(&n))
            .unwrap_or(false);
    if key == "enter" || is_symbol || is_function {
        Some(key)
    } else {
        None
    }
}

fn display_key(key: &str) -> String {
    if key == "enter" {
        return "Enter".to_string();
    }
    if key.len() == 1 {
        return key.to_ascii_uppercase();
    }
    key.to_ascii_uppercase()
}

impl KeyBinding {
    pub fn new(key: &str, primary: bool, shift: bool, alt: bool) -> Result<Self, String> {
        let Some(normalized) = normalize_shortcut_key(key) else {
            return Err(format!(
                "不支持的按键「{}」：请使用字母、数字、Enter 或 F1–F12",
                key.trim()
            ));
        };
        if !primary {
            return Err(
                "快捷键必须包含主修饰键（Windows / Linux 为 Ctrl，macOS 为 Cmd）".to_string(),
            );
        }
        Ok(Self {
            key: normalized,
            primary,
            shift,
            alt,
        })
    }

    /// Platform-neutral canonical serialization (e.g. `primary+shift+f`).
    pub fn canonical(&self) -> String {
        let mut parts = vec!["primary".to_string()];
        if self.shift {
            parts.push("shift".to_string());
        }
        if self.alt {
            parts.push("alt".to_string());
        }
        parts.push(self.key.clone());
        parts.join("+")
    }

    /// Parse a canonical string; `ctrl`/`cmd` are accepted as aliases for
    /// `primary` so bindings remain readable. Invalid or modifier-less values
    /// return `None`.
    pub fn parse_canonical(raw: &str) -> Option<Self> {
        let mut primary = false;
        let mut shift = false;
        let mut alt = false;
        let mut key_part: Option<String> = None;
        for token in raw
            .split('+')
            .map(|part| part.trim().to_ascii_lowercase())
            .filter(|part| !part.is_empty())
        {
            match token.as_str() {
                "primary" | "ctrl" | "control" | "cmd" => primary = true,
                "shift" => shift = true,
                "alt" | "option" => alt = true,
                _ => {
                    if key_part.is_some() {
                        return None;
                    }
                    key_part = Some(token);
                }
            }
        }
        KeyBinding::new(&key_part?, primary, shift, alt).ok()
    }

    /// Human-readable label for a platform, e.g. `Ctrl+Shift+F` / `Cmd+Enter`.
    pub fn label_for(&self, platform: PlatformKind) -> String {
        let mut parts = vec![platform.primary_label().to_string()];
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        parts.push(display_key(&self.key));
        parts.join("+")
    }

    pub fn label(&self) -> String {
        self.label_for(PlatformKind::current())
    }

    /// Exact modifier match against a key-down event (key names are normalized).
    pub fn matches(&self, key: &str, primary: bool, shift: bool, alt: bool) -> bool {
        if self.primary != primary || self.shift != shift || self.alt != alt {
            return false;
        }
        let normalized = if key.eq_ignore_ascii_case("return") {
            "enter".to_string()
        } else {
            key.to_ascii_lowercase()
        };
        self.key == normalized
    }
}

/// UX-06: find another action already using `binding` (taking into account the
/// current overrides map of canonical bindings keyed by action id).
pub fn find_binding_conflict(
    action: ShortcutAction,
    binding: &KeyBinding,
    overrides: &BTreeMap<String, String>,
) -> Option<ShortcutAction> {
    let target = binding.canonical();
    for other in ShortcutAction::ALL {
        if other == action {
            continue;
        }
        let other_binding = overrides
            .get(other.id())
            .and_then(|raw| KeyBinding::parse_canonical(raw))
            .unwrap_or_else(|| other.default_binding());
        if other_binding.canonical() == target {
            return Some(other);
        }
    }
    None
}

/// UX-06: sanitize persisted shortcut overrides. Unknown action ids, invalid
/// bindings, bindings equal to the action default, and bindings that collide
/// with another action's default / accepted override are dropped so the
/// default remains effective.
pub fn normalize_saved_bindings(saved: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut overrides: BTreeMap<String, String> = BTreeMap::new();
    for action in ShortcutAction::ALL {
        let Some(raw) = saved.get(action.id()) else {
            continue;
        };
        let Some(binding) = KeyBinding::parse_canonical(raw) else {
            continue;
        };
        if binding == action.default_binding() {
            continue;
        }
        if find_binding_conflict(action, &binding, &overrides).is_some() {
            continue;
        }
        overrides.insert(action.id().to_string(), binding.canonical());
    }
    overrides
}

/// High-level command produced by the native menu bar and consumed on the UI
/// thread by the Apilogue view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCommand {
    OpenSearch,
    OpenFindReplace,
    SaveRequest,
    NewRequest,
    SendRequest,
    ToggleTheme,
    OpenImport,
    OpenRunner,
    OpenEnvironment,
    OpenWebdav,
    OpenData,
    OpenAppearance,
    OpenAbout,
    CheckUpdate,
    OpenWebSocket,
    OpenSse,
    Quit,
}

static MENU_COMMANDS: Mutex<VecDeque<MenuCommand>> = Mutex::new(VecDeque::new());

pub fn push_menu_command(command: MenuCommand) {
    if let Ok(mut queue) = MENU_COMMANDS.lock() {
        queue.push_back(command);
        if queue.len() > 32 {
            queue.pop_front();
        }
    }
}

pub fn take_menu_command() -> Option<MenuCommand> {
    MENU_COMMANDS.lock().ok().and_then(|mut queue| queue.pop_front())
}

/// Register App-level action handlers invoked by native menu items.
pub fn register_global_menu_handlers(cx: &mut App) {
    macro_rules! register {
        ($action:ty, $command:expr) => {
            cx.on_action::<$action>(|_, cx| {
                push_menu_command($command);
                cx.refresh_windows();
            });
        };
    }
    register!(MenuOpenSearch, MenuCommand::OpenSearch);
    register!(MenuOpenFindReplace, MenuCommand::OpenFindReplace);
    register!(MenuSaveRequest, MenuCommand::SaveRequest);
    register!(MenuNewRequest, MenuCommand::NewRequest);
    register!(MenuSendRequest, MenuCommand::SendRequest);
    register!(MenuToggleTheme, MenuCommand::ToggleTheme);
    register!(MenuOpenImport, MenuCommand::OpenImport);
    register!(MenuOpenRunner, MenuCommand::OpenRunner);
    register!(MenuOpenEnvironment, MenuCommand::OpenEnvironment);
    register!(MenuOpenWebdav, MenuCommand::OpenWebdav);
    register!(MenuOpenData, MenuCommand::OpenData);
    register!(MenuOpenAppearance, MenuCommand::OpenAppearance);
    register!(MenuOpenAbout, MenuCommand::OpenAbout);
    register!(MenuCheckUpdate, MenuCommand::CheckUpdate);
    register!(MenuOpenWebSocket, MenuCommand::OpenWebSocket);
    register!(MenuOpenSse, MenuCommand::OpenSse);
    register!(MenuQuit, MenuCommand::Quit);
}

/// Native application menu bar (macOS uses the system menu bar; Windows/Linux
/// keep the in-window toolbar and still expose all context menus).
pub fn menus() -> Vec<Menu> {
    vec![
        Menu::new("Apilogue").items([
            MenuItem::action("关于 Apilogue", MenuOpenAbout),
            MenuItem::action("检查更新…", MenuCheckUpdate),
            MenuItem::separator(),
            MenuItem::action("外观与语言", MenuOpenAppearance),
            MenuItem::separator(),
            MenuItem::action("退出 Apilogue", MenuQuit),
        ]),
        Menu::new("文件").items([
            MenuItem::action("新建请求", MenuNewRequest),
            MenuItem::action("保存当前请求", MenuSaveRequest),
            MenuItem::separator(),
            MenuItem::action("导入与迁移", MenuOpenImport),
        ]),
        Menu::new("编辑").items([
            MenuItem::action("全局搜索与命令面板", MenuOpenSearch),
            MenuItem::action("跨集合查找与替换", MenuOpenFindReplace),
        ]),
        Menu::new("视图").items([
            MenuItem::action("发送当前请求", MenuSendRequest),
            MenuItem::action("切换深色 / 亮色主题", MenuToggleTheme),
            MenuItem::separator(),
            MenuItem::action("集合运行器", MenuOpenRunner),
            MenuItem::action("WebSocket 调试", MenuOpenWebSocket),
            MenuItem::action("SSE 事件流调试", MenuOpenSse),
            MenuItem::action("环境与变量", MenuOpenEnvironment),
            MenuItem::action("WebDAV 同步", MenuOpenWebdav),
            MenuItem::action("数据与备份", MenuOpenData),
        ]),
    ]
}

#[cfg(test)]
mod tests {
    use super::{
        find_binding_conflict, menus, normalize_saved_bindings, primary_label,
        push_menu_command, shortcut_label, shortcut_label_for, take_menu_command, KeyBinding,
        MenuCommand, PlatformKind, ShortcutAction,
    };
    use std::collections::BTreeMap;

    #[test]
    fn shortcut_bindings_normalize_format_parse_and_detect_conflicts() {
        // Defaults cover the five UX-06 actions and match the legacy labels.
        assert_eq!(ShortcutAction::ALL.len(), 5);
        for action in ShortcutAction::ALL {
            assert_eq!(
                ShortcutAction::from_id(action.id()),
                Some(action),
                "action id roundtrip"
            );
            assert_eq!(
                KeyBinding::parse_canonical(&action.default_binding().canonical()),
                Some(action.default_binding())
            );
        }
        assert_eq!(
            ShortcutAction::GlobalSearch.default_binding().canonical(),
            "primary+k"
        );
        assert_eq!(
            ShortcutAction::FindReplace.default_binding().canonical(),
            "primary+shift+f"
        );
        assert_eq!(
            ShortcutAction::SendRequest.default_binding().canonical(),
            "primary+enter"
        );
        assert_eq!(
            ShortcutAction::SaveRequest.default_binding().canonical(),
            "primary+s"
        );
        assert_eq!(
            ShortcutAction::NewRequest.default_binding().canonical(),
            "primary+n"
        );
        assert_eq!(
            ShortcutAction::FindReplace.default_binding().label_for(PlatformKind::Windows),
            "Ctrl+Shift+F"
        );
        assert_eq!(
            ShortcutAction::FindReplace.default_binding().label_for(PlatformKind::MacOs),
            "Cmd+Shift+F"
        );
        assert_eq!(
            ShortcutAction::SendRequest.default_binding().label_for(PlatformKind::Linux),
            "Ctrl+Enter"
        );

        // User-recorded key names are normalized (case, Return alias).
        let alt_save = KeyBinding::new("S", true, true, true).unwrap();
        assert_eq!(alt_save.key, "s");
        assert_eq!(alt_save.canonical(), "primary+shift+alt+s");
        assert_eq!(alt_save.label_for(PlatformKind::Windows), "Ctrl+Shift+Alt+S");
        assert_eq!(
            KeyBinding::parse_canonical("ctrl+shift+alt+s"),
            Some(alt_save.clone())
        );
        let enter = KeyBinding::new("Return", true, false, false).unwrap();
        assert_eq!(enter.key, "enter");
        assert_eq!(enter, ShortcutAction::SendRequest.default_binding());
        assert_eq!(
            KeyBinding::new("F5", true, false, false).unwrap().canonical(),
            "primary+f5"
        );

        // Invalid bindings are rejected with readable Chinese errors.
        assert!(KeyBinding::new("s", false, false, false).is_err());
        assert!(KeyBinding::new("escape", true, false, false).is_err());
        assert!(KeyBinding::new("", true, false, false).is_err());
        assert!(KeyBinding::new("a+b", true, false, false).is_err());
        assert_eq!(KeyBinding::parse_canonical("garbage"), None);
        assert_eq!(KeyBinding::parse_canonical("primary+"), None);
        assert_eq!(KeyBinding::parse_canonical("s"), None);

        // Matching requires exact modifiers and supports the Return alias.
        assert!(alt_save.matches("s", true, true, true));
        assert!(!alt_save.matches("s", true, true, false));
        assert!(!alt_save.matches("s", true, false, false));
        assert!(enter.matches("return", true, false, false));
        assert!(!enter.matches("enter", true, true, false));

        // Conflicts consider other actions' defaults and current overrides.
        let empty = BTreeMap::new();
        assert_eq!(
            find_binding_conflict(
                ShortcutAction::SaveRequest,
                &ShortcutAction::FindReplace.default_binding(),
                &empty
            ),
            Some(ShortcutAction::FindReplace)
        );
        assert_eq!(
            find_binding_conflict(ShortcutAction::SaveRequest, &alt_save, &empty),
            None
        );
        let overrides = BTreeMap::from([(
            ShortcutAction::SaveRequest.id().to_string(),
            alt_save.canonical(),
        )]);
        assert_eq!(
            find_binding_conflict(ShortcutAction::NewRequest, &alt_save, &overrides),
            Some(ShortcutAction::SaveRequest)
        );

        // Persisted overrides: unknown / invalid / default / conflicting entries
        // are dropped; valid custom bindings survive.
        let saved = BTreeMap::from([
            ("unknown_action".to_string(), "primary+x".to_string()),
            (
                ShortcutAction::GlobalSearch.id().to_string(),
                "primary+s".to_string(), // collides with SaveRequest default -> dropped
            ),
            (
                ShortcutAction::FindReplace.id().to_string(),
                "not a binding".to_string(), // invalid -> dropped
            ),
            (
                ShortcutAction::SendRequest.id().to_string(),
                "primary+enter".to_string(), // equals default -> not stored
            ),
            (
                ShortcutAction::SaveRequest.id().to_string(),
                "ctrl+shift+s".to_string(), // valid override (canonicalized)
            ),
            (
                ShortcutAction::NewRequest.id().to_string(),
                "primary+shift+s".to_string(), // collides with accepted SaveRequest override -> dropped
            ),
        ]);
        let normalized = normalize_saved_bindings(&saved);
        assert_eq!(
            normalized,
            BTreeMap::from([(
                ShortcutAction::SaveRequest.id().to_string(),
                "primary+shift+s".to_string()
            )])
        );
    }

    #[test]
    fn platform_primary_modifier_labels_use_ctrl_except_cmd_on_macos() {
        assert_eq!(PlatformKind::Windows.primary_label(), "Ctrl");
        assert_eq!(PlatformKind::Linux.primary_label(), "Ctrl");
        assert_eq!(PlatformKind::MacOs.primary_label(), "Cmd");
        assert_eq!(
            shortcut_label_for(PlatformKind::Windows, "Shift+F"),
            "Ctrl+Shift+F"
        );
        assert_eq!(
            shortcut_label_for(PlatformKind::Linux, "S"),
            "Ctrl+S"
        );
        assert_eq!(
            shortcut_label_for(PlatformKind::MacOs, "Shift+F"),
            "Cmd+Shift+F"
        );
        assert_eq!(shortcut_label_for(PlatformKind::MacOs, ""), "Cmd");
        assert_eq!(shortcut_label("Enter"), format!("{}+Enter", primary_label()));
        assert_eq!(
            PlatformKind::current(),
            if cfg!(target_os = "macos") {
                PlatformKind::MacOs
            } else if cfg!(target_os = "windows") {
                PlatformKind::Windows
            } else {
                PlatformKind::Linux
            }
        );
        // Menu bar always declares the main groups and actions.
        let bar = menus();
        let names: Vec<String> = bar.iter().map(|menu| menu.name.to_string()).collect();
        assert_eq!(names, vec!["Apilogue", "文件", "编辑", "视图"]);
        let item_count: usize = bar.iter().map(|menu| menu.items.len()).sum();
        assert!(item_count >= 12);

        // Menu actions are converted to queued high-level commands in order.
        while take_menu_command().is_some() {}
        push_menu_command(MenuCommand::OpenSearch);
        push_menu_command(MenuCommand::ToggleTheme);
        assert_eq!(take_menu_command(), Some(MenuCommand::OpenSearch));
        assert_eq!(take_menu_command(), Some(MenuCommand::ToggleTheme));
        assert_eq!(take_menu_command(), None);
    }
}
