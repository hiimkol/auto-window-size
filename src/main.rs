#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::mem::size_of;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, COLORREF, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT,
    WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateBitmap, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect,
    HBITMAP, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, VK_LBUTTON,
};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIIF_INFO, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowLongW, GetWindowPlacement,
    GetWindowThreadProcessId, GetWindowRect, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    KillTimer, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetLayeredWindowAttributes,
    SetTimer, SetWindowPlacement, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage,
    EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GWL_STYLE, HICON, HWND_TOPMOST, ICONINFO, LWA_ALPHA,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SM_CMONITORS,
    SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_MAXIMIZE,
    SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WINDOWPLACEMENT, WM_APP, WM_COMMAND, WM_DESTROY, WM_HOTKEY,
    WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_MAXIMIZEBOX, WS_POPUP,
};

const WM_TRAYICON: u32 = WM_APP + 1;
const ID_TOGGLE_PAUSE: usize = 1001;
const ID_AUTOSTART: usize = 1002;
const ID_EXIT: usize = 1003;
const ID_EXPORT_DEBUG: usize = 1004;
const ID_TOGGLE_FLASH_BORDER: usize = 1005;
const HOTKEY_PAUSE: i32 = 1;
const HOTKEY_TOGGLE_APP: i32 = 2;
const TIMER_DEFERRED_MAXIMIZE: usize = 1;
const TIMER_FLASH_BORDER: usize = 2;
const FLASH_DURATION_MS: u32 = 480;
const FLASH_TICK_MS: u32 = 30;
const FLASH_PEAK_ALPHA: u8 = 45; // ~18% opacity
const FLASH_TINT_COLOR: u32 = 0x00D47800; // BGR for #0078D4 (Windows Blue)
const APP_NAME: PCWSTR = w!("AutoWindowSize");
const RUN_KEY_PATH: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

struct AppState {
    paused: bool,
    managed_windows: HashMap<isize, WINDOWPLACEMENT>,
    disabled_apps: HashSet<String>,
    tray_hwnd: HWND,
    flash_hwnd: HWND,
    flash_border_enabled: bool,
    flash_step: u32,
    active_icon: HICON,
    paused_icon: HICON,
    app_disabled_icon: HICON,
    pending_maximize_hwnd: Option<isize>,
}

fn get_logs_dir() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent() {
            let local_logs = parent.join("logs");
            if fs::create_dir_all(&local_logs).is_ok() {
                let test_file = local_logs.join("debug.log");
                if OpenOptions::new().create(true).append(true).open(&test_file).is_ok() {
                    return local_logs;
                }
            }
        }
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let fallback = base.join("AutoWindowSize").join("logs");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

fn log_event(msg: &str) {
    let log_path = get_logs_dir().join("debug.log");
    if let Ok(meta) = fs::metadata(&log_path) {
        if meta.len() > 1_000_000 {
            let old_path = log_path.with_file_name("debug.log.old");
            let _ = fs::remove_file(&old_path);
            let _ = fs::rename(&log_path, &old_path);
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(file, "[{secs}] {msg}");
    }
}

fn read_reg_string(hkey: HKEY, name: PCWSTR) -> String {
    unsafe {
        let mut buf = [0u16; 256];
        let mut size = (buf.len() * 2) as u32;
        if RegQueryValueExW(
            hkey,
            name,
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            let len = (size as usize / 2).saturating_sub(1);
            String::from_utf16_lossy(&buf[..len])
        } else {
            String::new()
        }
    }
}

fn get_windows_version_string() -> String {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_ok()
        {
            let product = read_reg_string(hkey, w!("ProductName"));
            let display = read_reg_string(hkey, w!("DisplayVersion"));
            let build = read_reg_string(hkey, w!("CurrentBuildNumber"));
            let _ = RegCloseKey(hkey);
            format!("{product} {display} (Build {build})").trim().to_string()
        } else {
            "Windows (unknown)".to_string()
        }
    }
}

fn export_debug_info(hwnd: HWND) {
    let logs_dir = get_logs_dir();
    let export_path = logs_dir.join("auto-window-size-debug.md");
    let log_path = logs_dir.join("debug.log");

    let (paused, managed_count, mut disabled_list) = STATE.with(|cell| {
        let borrow = cell.borrow();
        if let Some(state) = borrow.as_ref() {
            let list: Vec<String> = state.disabled_apps.iter().cloned().collect();
            (state.paused, state.managed_windows.len(), list)
        } else {
            (false, 0, Vec::new())
        }
    });
    disabled_list.sort();

    let (monitors, screen_w, screen_h) = unsafe {
        (
            GetSystemMetrics(SM_CMONITORS),
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
        )
    };

    let recent_logs = fs::read_to_string(&log_path)
        .map(|content| {
            let lines: Vec<&str> = content.lines().collect();
            let start = lines.len().saturating_sub(200);
            lines[start..].join("\n")
        })
        .unwrap_or_else(|_| "(no logs yet)".to_string());

    let report = format!(
        "# Auto Window Size - Debug Info\n\n\
        - **App Version:** {}\n\
        - **OS:** {}\n\
        - **Monitors:** {} (Primary: {}x{})\n\
        - **Paused:** {}\n\
        - **Managed Windows:** {}\n\
        - **Disabled Apps:** {}\n\n\
        ## Recent Logs (last 200 lines)\n\n\
        ```text\n{}\n```\n",
        env!("CARGO_PKG_VERSION"),
        get_windows_version_string(),
        monitors,
        screen_w,
        screen_h,
        paused,
        managed_count,
        if disabled_list.is_empty() {
            "(none)".to_string()
        } else {
            disabled_list.join(", ")
        },
        recent_logs
    );

    if fs::write(&export_path, report).is_ok() {
        let wide_path: Vec<u16> = export_path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide_path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
        show_tray_balloon(hwnd, "Auto Window Size", "Debug info exported.");
    }
}

fn disabled_apps_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("AutoWindowSize").join("disabled_apps.txt")
}

fn load_disabled_apps() -> HashSet<String> {
    let path = disabled_apps_path();
    let Ok(content) = fs::read_to_string(path) else {
        return HashSet::new();
    };
    content
        .lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .filter(|l| !l.is_empty())
        .collect()
}

fn save_disabled_apps(apps: &HashSet<String>) {
    let path = disabled_apps_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut list: Vec<&str> = apps.iter().map(|s| s.as_str()).collect();
    list.sort_unstable();
    let _ = fs::write(path, list.join("\r\n"));
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn get_process_exe_name(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return None;
        };
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || size == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buf[..size as usize]);
        PathBuf::from(full_path)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
    }
}

fn is_system_shell_window(hwnd: HWND) -> bool {
    let mut class_buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
    matches!(
        class_name.as_str(),
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Progman"
            | "WorkerW"
            | "Windows.UI.Core.CoreWindow"
            | "TaskListThumbnailWnd"
    )
}

fn is_eligible_window(hwnd: HWND, disabled_apps: &HashSet<String>) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        if IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() {
            return false;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if (style & WS_MAXIMIZEBOX.0) == 0 {
            return false;
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }

        if is_system_shell_window(hwnd) {
            return false;
        }
    }

    if let Some(exe_name) = get_process_exe_name(hwnd) {
        if disabled_apps.contains(&exe_name.to_ascii_lowercase()) {
            return false;
        }
    }

    true
}

fn restore_windows_except(state: &mut AppState, keep_hwnd: Option<HWND>) {
    let keys_to_restore: Vec<isize> = state
        .managed_windows
        .keys()
        .copied()
        .filter(|&k| Some(k) != keep_hwnd.map(|h| h.0 as isize))
        .collect();

    if !keys_to_restore.is_empty() {
        log_event(&format!("RESTORE count={}", keys_to_restore.len()));
    }
    for key in keys_to_restore {
        if let Some(wp) = state.managed_windows.remove(&key) {
            let hwnd = HWND(key as *mut core::ffi::c_void);
            unsafe {
                if IsWindow(hwnd).as_bool()
                    && !IsIconic(hwnd).as_bool()
                    && IsZoomed(hwnd).as_bool()
                {
                    let _ = SetWindowPlacement(hwnd, &wp);
                }
            }
        }
    }
}

fn try_maximize_window(state: &mut AppState, hwnd: HWND) {
    let exe = get_process_exe_name(hwnd).unwrap_or_else(|| "unknown".to_string());
    if is_eligible_window(hwnd, &state.disabled_apps) {
        unsafe {
            let mut wp = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(hwnd, &mut wp).is_ok() {
                state.managed_windows.insert(hwnd.0 as isize, wp);
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                log_event(&format!("MAXIMIZE exe={exe}"));
            }
        }
    } else {
        log_event(&format!("SKIP_MAXIMIZE exe={exe}"));
    }
}

fn flash_border_config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("AutoWindowSize").join("flash_border.txt")
}

fn load_flash_border_enabled() -> bool {
    match fs::read_to_string(flash_border_config_path()) {
        Ok(content) => !matches!(
            content.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "off"
        ),
        Err(_) => true,
    }
}

fn save_flash_border_enabled(enabled: bool) {
    let path = flash_border_config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, if enabled { "true\n" } else { "false\n" });
}

unsafe extern "system" fn flash_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_invalid() {
                let mut rect = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rect);
                let tint_brush = CreateSolidBrush(COLORREF(FLASH_TINT_COLOR));
                FillRect(hdc, &rect, tint_brush);
                let _ = DeleteObject(tint_brush);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn hide_flash_border(state: &AppState) {
    unsafe {
        let _ = KillTimer(state.tray_hwnd, TIMER_FLASH_BORDER);
        let _ = ShowWindow(state.flash_hwnd, SW_HIDE);
    }
}

fn trigger_flash_border(state: &mut AppState, target_hwnd: HWND) {
    if !state.flash_border_enabled
        || target_hwnd.0.is_null()
        || target_hwnd == state.flash_hwnd
        || target_hwnd == state.tray_hwnd
    {
        return;
    }

    unsafe {
        if !IsWindow(target_hwnd).as_bool()
            || !IsWindowVisible(target_hwnd).as_bool()
            || IsIconic(target_hwnd).as_bool()
            || is_system_shell_window(target_hwnd)
        {
            return;
        }
        let ex_style = GetWindowLongW(target_hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return;
        }
        let mut rect = RECT::default();
        let dwm_ok = DwmGetWindowAttribute(
            target_hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut core::ffi::c_void,
            size_of::<RECT>() as u32,
        )
        .is_ok();
        if !dwm_ok && GetWindowRect(target_hwnd, &mut rect).is_err() {
            return;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return;
        }

        state.flash_step = 0;
        let _ = SetLayeredWindowAttributes(
            state.flash_hwnd,
            COLORREF(0),
            FLASH_PEAK_ALPHA / 2,
            LWA_ALPHA,
        );
        let _ = SetWindowPos(
            state.flash_hwnd,
            HWND_TOPMOST,
            rect.left,
            rect.top,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = InvalidateRect(state.flash_hwnd, None, true);
        SetTimer(state.tray_hwnd, TIMER_FLASH_BORDER, FLASH_TICK_MS, None);
    }
}

fn handle_foreground_change(hwnd: HWND) {
    STATE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if state.paused {
            return;
        }

        let is_shell_or_tool = unsafe {
            is_system_shell_window(hwnd)
                || ((GetWindowLongW(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW.0) != 0
        };
        if !is_shell_or_tool {
            hide_flash_border(state);
        }

        if state.pending_maximize_hwnd.take().is_some() {
            unsafe {
                let _ = KillTimer(state.tray_hwnd, TIMER_DEFERRED_MAXIMIZE);
            }
        }

        restore_windows_except(state, Some(hwnd));

        let key = hwnd.0 as isize;
        if state.managed_windows.contains_key(&key) {
            return;
        }

        let fg_disabled = get_process_exe_name(hwnd)
            .map(|n| state.disabled_apps.contains(&n.to_ascii_lowercase()))
            .unwrap_or(false);
        update_tray_appearance(state, fg_disabled);

        if fg_disabled {
            trigger_flash_border(state, hwnd);
        }

        let lbutton_down = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
        let exe = get_process_exe_name(hwnd).unwrap_or_else(|| "unknown".to_string());
        log_event(&format!("FG_CHANGE exe={exe} lbutton={lbutton_down}"));
        if lbutton_down {
            state.pending_maximize_hwnd = Some(key);
            unsafe {
                SetTimer(state.tray_hwnd, TIMER_DEFERRED_MAXIMIZE, 150, None);
            }
        } else {
            try_maximize_window(state, hwnd);
        }
    });
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && id_object == 0 && id_child == 0 {
        handle_foreground_change(hwnd);
    }
}

fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let exists = RegQueryValueExW(hkey, APP_NAME, None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

fn set_autostart(enable: bool) {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, 0, KEY_WRITE, &mut hkey).is_err() {
            return;
        }
        if enable {
            if let Ok(exe_path) = std::env::current_exe() {
                let wide: Vec<u16> = format!("\"{}\"", exe_path.display())
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * size_of::<u16>(),
                );
                let _ = RegSetValueExW(hkey, APP_NAME, 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(hkey, APP_NAME);
        }
        let _ = RegCloseKey(hkey);
    }
}

fn create_tray_icon(bg: u32) -> HICON {
    const SIZE: i32 = 16;
    let mut pixels = [0u32; (SIZE * SIZE) as usize];
    let fg = 0xFFFFFFFFu32; // White

    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) as usize;
            let is_border = x == 0 || x == SIZE - 1 || y == 0 || y == SIZE - 1;
            let is_inner_box = (x >= 3 && x <= 12 && (y == 4 || y == 12))
                || (y >= 4 && y <= 12 && (x == 3 || x == 12))
                || (y == 5 && x >= 3 && x <= 12);
            if is_border {
                pixels[idx] = 0x00000000;
            } else if is_inner_box {
                pixels[idx] = fg;
            } else {
                pixels[idx] = bg;
            }
        }
    }

    unsafe {
        let color_bmp: HBITMAP = CreateBitmap(
            SIZE,
            SIZE,
            1,
            32,
            Some(pixels.as_ptr() as *const core::ffi::c_void),
        );
        let mask_bits = [0u8; 32];
        let mask_bmp: HBITMAP = CreateBitmap(
            SIZE,
            SIZE,
            1,
            1,
            Some(mask_bits.as_ptr() as *const core::ffi::c_void),
        );
        let ii = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let icon = CreateIconIndirect(&ii).unwrap_or_default();
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        icon
    }
}

fn update_tray_appearance(state: &AppState, fg_disabled: bool) {
    let (tip_text, icon) = if state.paused {
        ("Auto Window Size (Paused - Ctrl+Alt+P)", state.paused_icon)
    } else if fg_disabled {
        ("Auto Window Size (OFF for this app - Ctrl+Alt+B)", state.app_disabled_icon)
    } else {
        ("Auto Window Size (Active - Ctrl+Alt+P)", state.active_icon)
    };
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: state.tray_hwnd,
        uID: 1,
        uFlags: NIF_TIP | NIF_ICON,
        hIcon: icon,
        ..Default::default()
    };
    for (i, ch) in tip_text.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = ch;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn show_tray_balloon(hwnd: HWND, title: &str, msg: &str) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO,
        ..Default::default()
    };
    for (i, ch) in title.encode_utf16().take(63).enumerate() {
        nid.szInfoTitle[i] = ch;
    }
    for (i, ch) in msg.encode_utf16().take(255).enumerate() {
        nid.szInfo[i] = ch;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn toggle_pause() {
    STATE.with(|cell| {
        if let Some(state) = cell.borrow_mut().as_mut() {
            state.paused = !state.paused;
            if state.paused {
                restore_windows_except(state, None);
            }
            update_tray_appearance(state, false);
        }
    });
}

fn toggle_foreground_app() {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return;
        }
        let Some(exe_name) = get_process_exe_name(fg) else {
            return;
        };
        let lower = exe_name.to_ascii_lowercase();
        STATE.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                let now_disabled = if state.disabled_apps.contains(&lower) {
                    state.disabled_apps.remove(&lower);
                    false
                } else {
                    state.disabled_apps.insert(lower);
                    true
                };
                save_disabled_apps(&state.disabled_apps);

                let key = fg.0 as isize;
                if now_disabled {
                    if let Some(wp) = state.managed_windows.remove(&key) {
                        if IsWindow(fg).as_bool()
                            && !IsIconic(fg).as_bool()
                            && IsZoomed(fg).as_bool()
                        {
                            let _ = SetWindowPlacement(fg, &wp);
                        }
                    }
                    show_tray_balloon(
                        state.tray_hwnd,
                        "Auto Window Size",
                        &format!("OFF for {}", exe_name),
                    );
                } else {
                    if !state.paused && is_eligible_window(fg, &state.disabled_apps) {
                        let mut wp = WINDOWPLACEMENT {
                            length: size_of::<WINDOWPLACEMENT>() as u32,
                            ..Default::default()
                        };
                        if GetWindowPlacement(fg, &mut wp).is_ok() {
                            state.managed_windows.insert(key, wp);
                            let _ = ShowWindow(fg, SW_MAXIMIZE);
                        }
                    }
                    show_tray_balloon(
                        state.tray_hwnd,
                        "Auto Window Size",
                        &format!("ON for {}", exe_name),
                    );
                }
                update_tray_appearance(state, now_disabled);
            }
        });
    }
}

fn show_context_menu(hwnd: HWND) {
    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };

        let paused = STATE.with(|c| c.borrow().as_ref().map(|s| s.paused).unwrap_or(false));
        let pause_label = if paused { w!("Resume") } else { w!("Pause") };
        let _ = AppendMenuW(hmenu, MF_STRING, ID_TOGGLE_PAUSE, pause_label);

        let flash_enabled = STATE.with(|c| {
            c.borrow()
                .as_ref()
                .map(|s| s.flash_border_enabled)
                .unwrap_or(true)
        });
        let flash_flags = if flash_enabled {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        let _ = AppendMenuW(
            hmenu,
            flash_flags,
            ID_TOGGLE_FLASH_BORDER,
            w!("Flash Active Window"),
        );

        let autostart_flags = if is_autostart_enabled() {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        let _ = AppendMenuW(
            hmenu,
            autostart_flags,
            ID_AUTOSTART,
            w!("Start with Windows"),
        );

        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(hmenu, MF_STRING, ID_EXPORT_DEBUG, w!("Export Debug Info"));
        let _ = AppendMenuW(hmenu, MF_STRING, ID_EXIT, w!("Exit"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            if lparam.0 as u32 == WM_RBUTTONUP {
                show_context_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_PAUSE => toggle_pause(),
                HOTKEY_TOGGLE_APP => toggle_foreground_app(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_DEFERRED_MAXIMIZE {
                unsafe {
                    let _ = KillTimer(hwnd, TIMER_DEFERRED_MAXIMIZE);
                }
                STATE.with(|cell| {
                    let mut borrow = cell.borrow_mut();
                    let Some(state) = borrow.as_mut() else {
                        return;
                    };
                    if state.paused {
                        return;
                    }
                    if let Some(target_key) = state.pending_maximize_hwnd.take() {
                        let target_hwnd = HWND(target_key as *mut core::ffi::c_void);
                        unsafe {
                            if GetForegroundWindow() == target_hwnd {
                                try_maximize_window(state, target_hwnd);
                            }
                        }
                    }
                });
            } else if wparam.0 == TIMER_FLASH_BORDER {
                STATE.with(|cell| {
                    let mut borrow = cell.borrow_mut();
                    let Some(state) = borrow.as_mut() else {
                        return;
                    };
                    state.flash_step += 1;
                    let total_steps = FLASH_DURATION_MS / FLASH_TICK_MS; // 16 steps (~480ms)
                    if state.flash_step >= total_steps {
                        unsafe {
                            let _ = KillTimer(hwnd, TIMER_FLASH_BORDER);
                            let _ = ShowWindow(state.flash_hwnd, SW_HIDE);
                        }
                    } else {
                        // Fast rise (0..2), smooth quadratic ease-out (2..16)
                        let alpha = match state.flash_step {
                            0..=1 => FLASH_PEAK_ALPHA,
                            s => {
                                let fade_steps = (total_steps - 1) as f32;
                                let t = (total_steps - s) as f32 / fade_steps;
                                (FLASH_PEAK_ALPHA as f32 * t * t) as u8
                            }
                        };
                        unsafe {
                            let _ = SetLayeredWindowAttributes(
                                state.flash_hwnd,
                                COLORREF(0),
                                alpha,
                                LWA_ALPHA,
                            );
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                ID_TOGGLE_PAUSE => {
                    toggle_pause();
                }
                ID_TOGGLE_FLASH_BORDER => {
                    STATE.with(|cell| {
                        if let Some(state) = cell.borrow_mut().as_mut() {
                            state.flash_border_enabled = !state.flash_border_enabled;
                            save_flash_border_enabled(state.flash_border_enabled);
                            if !state.flash_border_enabled {
                                unsafe {
                                    let _ = KillTimer(hwnd, TIMER_FLASH_BORDER);
                                    let _ = ShowWindow(state.flash_hwnd, SW_HIDE);
                                }
                            }
                        }
                    });
                }
                ID_AUTOSTART => {
                    let currently_enabled = is_autostart_enabled();
                    set_autostart(!currently_enabled);
                }
                ID_EXPORT_DEBUG => {
                    export_debug_info(hwnd);
                }
                ID_EXIT => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    restore_windows_except(state, None);
                }
            });
            let nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    unsafe {
        let _mutex = CreateMutexW(None, true, w!("Local\\AutoWindowSizeMutex"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }

        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("AutoWindowSizeTrayClass");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            APP_NAME,
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        )
        .expect("Failed to create tray window");

        let flash_class = w!("AutoWindowSizeFlashClass");
        let flash_wc = WNDCLASSW {
            lpfnWndProc: Some(flash_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: flash_class,
            ..Default::default()
        };
        RegisterClassW(&flash_wc);

        let flash_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            flash_class,
            w!("AutoWindowSizeFlash"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        )
        .expect("Failed to create flash overlay window");

        let active_icon = create_tray_icon(0xFF1E88E5); // Blue
        let paused_icon = create_tray_icon(0xFF757575); // Gray
        let app_disabled_icon = create_tray_icon(0xFFFF9800); // Orange

        STATE.with(|cell| {
            *cell.borrow_mut() = Some(AppState {
                paused: false,
                managed_windows: HashMap::new(),
                disabled_apps: load_disabled_apps(),
                tray_hwnd: hwnd,
                flash_hwnd,
                flash_border_enabled: load_flash_border_enabled(),
                flash_step: 0,
                active_icon,
                paused_icon,
                app_disabled_icon,
                pending_maximize_hwnd: None,
            });
        });

        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: active_icon,
            ..Default::default()
        };
        for (i, ch) in "Auto Window Size (Active - Ctrl+Alt+P)"
            .encode_utf16()
            .take(127)
            .enumerate()
        {
            nid.szTip[i] = ch;
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        let _ = RegisterHotKey(hwnd, HOTKEY_PAUSE, MOD_CONTROL | MOD_ALT, b'P' as u32);
        let _ = RegisterHotKey(hwnd, HOTKEY_TOGGLE_APP, MOD_CONTROL | MOD_ALT, b'B' as u32);

        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );

        let fg = GetForegroundWindow();
        if !fg.0.is_null() {
            handle_foreground_change(fg);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnregisterHotKey(hwnd, HOTKEY_PAUSE);
        let _ = UnregisterHotKey(hwnd, HOTKEY_TOGGLE_APP);
        if !hook.is_invalid() {
            let _ = UnhookWinEvent(hook);
        }
        if !active_icon.is_invalid() {
            let _ = DestroyIcon(active_icon);
        }
        if !paused_icon.is_invalid() {
            let _ = DestroyIcon(paused_icon);
        }
        if !app_disabled_icon.is_invalid() {
            let _ = DestroyIcon(app_disabled_icon);
        }
    }
}
