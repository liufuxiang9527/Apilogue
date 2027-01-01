#![allow(unsafe_op_in_unsafe_fn)]
//! UX-15 system tray integration (Windows; other platforms are no-ops).
//!
//! When enabled, minimizing the main window hides it to the notification area.
//! Left-clicking / double-clicking the tray icon restores the window; the
//! right-click menu offers "显示主窗口" and "退出 Apilogue".

pub fn set_enabled(enabled: bool) {
    imp::set_enabled(enabled);
}

/// Hide the main window when it has been minimized; returns true when hidden.
pub fn hide_if_minimized(enabled: bool) -> bool {
    imp::hide_if_minimized(enabled)
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::thread;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, EnumWindows, GetCursorPos, GetMessageW, GetWindowThreadProcessId,
        IsIconic, IsWindow, IsWindowVisible, LoadIconW, PostMessageW, PostQuitMessage,
        RegisterClassW, SetForegroundWindow, ShowWindow, TrackPopupMenu, TranslateMessage,
        UnregisterClassW, IDI_APPLICATION, MF_SEPARATOR, MF_STRING, MSG, SW_HIDE, SW_RESTORE,
        SW_SHOW, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY,
        WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    };

    const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
    const WM_TRAY_SYNC: u32 = WM_APP + 2;

    static TRAY_ENABLED: AtomicBool = AtomicBool::new(false);
    static TRAY_STARTED: AtomicBool = AtomicBool::new(false);
    static ICON_ADDED: AtomicBool = AtomicBool::new(false);
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn enum_main_window(hwnd: HWND, _lparam: LPARAM) -> i32 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() && IsWindowVisible(hwnd) != 0 {
            MAIN_HWND.store(hwnd, Ordering::Relaxed);
            return 0;
        }
        1
    }

    fn main_window() -> HWND {
        let cached = MAIN_HWND.load(Ordering::Relaxed);
        if cached != 0 && unsafe { IsWindow(cached) } != 0 {
            return cached;
        }
        MAIN_HWND.store(0, Ordering::Relaxed);
        unsafe {
            EnumWindows(Some(enum_main_window), 0);
        }
        MAIN_HWND.load(Ordering::Relaxed)
    }

    fn restore_main_window() {
        let hwnd = main_window();
        if hwnd == 0 {
            return;
        }
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
    }

    fn quit_app() {
        let hwnd = main_window();
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }

    fn show_tray_menu(tray_hwnd: HWND) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu == 0 {
                return;
            }
            let show_label = wide("显示主窗口");
            let exit_label = wide("退出 Apilogue");
            AppendMenuW(menu, MF_STRING, 1, show_label.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, 2, exit_label.as_ptr());
            let mut pt = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(tray_hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                tray_hwnd,
                std::ptr::null(),
            );
            PostMessageW(tray_hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            match cmd {
                1 => restore_main_window(),
                2 => quit_app(),
                _ => {}
            }
        }
    }

    unsafe fn sync_tray_icon(tray_hwnd: HWND) {
        let want = TRAY_ENABLED.load(Ordering::Relaxed);
        let added = ICON_ADDED.load(Ordering::Relaxed);
        if want == added {
            return;
        }
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = tray_hwnd;
        nid.uID = 1;
        if want {
            let icon = LoadIconW(0, IDI_APPLICATION);
            nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY_CALLBACK;
            nid.hIcon = icon;
            for (slot, unit) in nid
                .szTip
                .iter_mut()
                .zip("Apilogue".encode_utf16().chain(std::iter::once(0)))
            {
                *slot = unit;
            }
            if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
                ICON_ADDED.store(true, Ordering::Relaxed);
            }
        } else if Shell_NotifyIconW(NIM_DELETE, &nid) != 0 {
            ICON_ADDED.store(false, Ordering::Relaxed);
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TRAY_SYNC => {
                sync_tray_icon(hwnd);
                0
            }
            WM_TRAY_CALLBACK => {
                let event = (lparam & 0xFFFF) as u32;
                if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                    restore_main_window();
                } else if event == WM_RBUTTONUP {
                    show_tray_menu(hwnd);
                }
                0
            }
            WM_COMMAND => {
                match wparam & 0xFFFF {
                    1 => restore_main_window(),
                    2 => quit_app(),
                    _ => {}
                }
                0
            }
            WM_DESTROY => {
                if ICON_ADDED.load(Ordering::Relaxed) {
                    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                    nid.hWnd = hwnd;
                    nid.uID = 1;
                    Shell_NotifyIconW(NIM_DELETE, &nid);
                    ICON_ADDED.store(false, Ordering::Relaxed);
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn spawn_tray_thread() {
        thread::spawn(|| unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class_name = wide("ApilogueTrayWindow");
            let window_name = wide("Apilogue Tray");
            let class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(tray_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: LoadIconW(0, IDI_APPLICATION),
                hCursor: 0,
                hbrBackground: 0,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            let _ = RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                window_name.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                0,
                0,
                0,
                0,
                hinstance,
                std::ptr::null::<c_void>(),
            );
            if hwnd == 0 {
                TRAY_STARTED.store(false, Ordering::Relaxed);
                return;
            }
            TRAY_HWND.store(hwnd, Ordering::Relaxed);
            sync_tray_icon(hwnd);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = DestroyWindow(hwnd);
            let _ = UnregisterClassW(class_name.as_ptr(), hinstance);
            TRAY_HWND.store(0, Ordering::Relaxed);
            TRAY_STARTED.store(false, Ordering::Relaxed);
        });
    }

    pub fn set_enabled(enabled: bool) {
        TRAY_ENABLED.store(enabled, Ordering::Relaxed);
        if enabled {
            let _ = main_window();
            if !TRAY_STARTED.swap(true, Ordering::Relaxed) {
                spawn_tray_thread();
                // Give the tray thread a brief moment to create its hidden
                // window so the first sync message is not lost.
                for _ in 0..20 {
                    if TRAY_HWND.load(Ordering::Relaxed) != 0 {
                        break;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }
        }
        let hwnd = TRAY_HWND.load(Ordering::Relaxed);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd, WM_TRAY_SYNC, 0, 0);
            }
        }
    }

    pub fn hide_if_minimized(enabled: bool) -> bool {
        if !enabled {
            return false;
        }
        let hwnd = main_window();
        if hwnd == 0 {
            return false;
        }
        unsafe {
            if IsIconic(hwnd) != 0 && IsWindowVisible(hwnd) != 0 {
                ShowWindow(hwnd, SW_HIDE);
                return true;
            }
        }
        false
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set_enabled(_enabled: bool) {}
    pub fn hide_if_minimized(_enabled: bool) -> bool {
        false
    }
}
