//! UX-21 platform shortcut conventions + application menu bar.
//!
//! Windows / Linux use Ctrl as the primary modifier, macOS uses Cmd. GPUI's
//! `Modifiers::secondary(cx)` already resolves the platform primary modifier
//! for key events; this module centralizes the matching **display labels**
//! ("Ctrl+K" / "Cmd+K") and the native application menu definitions.

use std::collections::VecDeque;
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
        menus, primary_label, push_menu_command, shortcut_label, shortcut_label_for,
        take_menu_command, MenuCommand, PlatformKind,
    };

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
