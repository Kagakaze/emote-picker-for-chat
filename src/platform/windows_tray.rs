use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;

use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use windows_sys::Win32::UI::Shell::{
    SHBrowseForFolderW, SHGetPathFromIDListW, Shell_NotifyIconW, BIF_NEWDIALOGSTYLE,
    BIF_RETURNONLYFSDIRS, BROWSEINFOW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO,
    NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW,
    PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, TrackPopupMenu,
    TranslateMessage, HICON, ICONINFO, MF_SEPARATOR, MF_STRING, MSG, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};

use crate::config::{AppConfig, Hotkey};

const HOTKEY_ID: i32 = 1;
const TRAY_UID: u32 = 1;

const WM_TRAYICON: u32 = WM_APP + 1;
const WM_RELOAD_CONFIG: u32 = WM_APP + 2;

const IDM_OPEN: usize = 1001;
const IDM_SETTINGS: usize = 1002;
const IDM_EXIT: usize = 1003;

static POPUP_RUNNING: AtomicBool = AtomicBool::new(false);
static SETTINGS_RUNNING: AtomicBool = AtomicBool::new(false);
static CURRENT_HOTKEY_LABEL: OnceLock<std::sync::Mutex<String>> = OnceLock::new();

pub fn run_tray_daemon() -> Result<(), String> {
    unsafe {
        let mutex_name = wide("Local\\react-picker-tray-singleton");
        let _mutex = CreateMutexW(null(), 0, mutex_name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Already running silently in the tray — just pop the picker immediately.
            spawn_popup(capture_fg());
            return Ok(());
        }

        let hinstance = GetModuleHandleW(null());
        let class_name = wide("ReactPickerTrayWindow");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide("React Picker Tray").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return Err("Unable to create hidden tray window".to_string());
        }

        let icon = create_tray_icon();
        let cfg = AppConfig::load();
        add_tray_icon(hwnd, icon, &tray_tooltip(&cfg.hotkey));

        if let Err(err) = register_configured_hotkey(hwnd, &cfg.hotkey) {
            show_balloon(hwnd, "React Picker", &err, true);
        } else {
            let msg = format!(
                "Running in background. Shortcut: {}",
                cfg.hotkey.display()
            );
            show_balloon(hwnd, "React Picker", &msg, false);
        }

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }

        let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
        remove_tray_icon(hwnd);
        if !icon.is_null() {
            DestroyIcon(icon);
        }
    }

    Ok(())
}

/// Opens the native Windows folder selection dialog.
pub fn pick_folder(initial_dir: &Path) -> Option<PathBuf> {
    let _ = initial_dir;
    unsafe {
        let com_init = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let title = wide("Choose your reactions folder (images, GIFs, videos)");
        let mut display_name = [0u16; 260];

        let bi = BROWSEINFOW {
            hwndOwner: null_mut(),
            pidlRoot: null_mut(),
            pszDisplayName: display_name.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            lpfn: None,
            lParam: 0,
            iImage: 0,
        };

        let pidl = SHBrowseForFolderW(&bi);
        let result = if !pidl.is_null() {
            let mut path_buf = [0u16; 32768];
            let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
            CoTaskMemFree(pidl as *const _);
            if ok != 0 {
                let len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
                Some(PathBuf::from(OsString::from_wide(&path_buf[..len])))
            } else {
                None
            }
        } else {
            None
        };

        if com_init >= 0 {
            CoUninitialize();
        }
        result
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            if wparam as i32 == HOTKEY_ID {
                spawn_popup(capture_fg());
            }
            0
        }
        WM_TRAYICON => {
            let event = (lparam & 0xFFFF) as u32;
            match event {
                WM_RBUTTONUP => {
                    show_context_menu(hwnd);
                }
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    spawn_popup(capture_fg());
                }
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                IDM_OPEN => spawn_popup(capture_fg()),
                IDM_SETTINGS => spawn_settings(hwnd),
                IDM_EXIT => PostQuitMessage(0),
                _ => {}
            }
            0
        }
        WM_RELOAD_CONFIG => {
            let cfg = AppConfig::load();
            update_tray_tooltip(hwnd, &tray_tooltip(&cfg.hotkey));
            if let Err(err) = register_configured_hotkey(hwnd, &cfg.hotkey) {
                show_balloon(hwnd, "React Picker — Invalid shortcut", &err, true);
            } else {
                let msg = format!("Settings saved • Shortcut: {}", cfg.hotkey.display());
                show_balloon(hwnd, "React Picker", &msg, false);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_context_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }

    let hk_label = CURRENT_HOTKEY_LABEL
        .get()
        .and_then(|m| m.lock().ok())
        .map(|s| s.clone())
        .unwrap_or_else(|| Hotkey::default().display());

    let open_label = format!("Open picker ({hk_label})");
    AppendMenuW(menu, MF_STRING, IDM_OPEN, wide(&open_label).as_ptr());
    AppendMenuW(menu, MF_STRING, IDM_SETTINGS, wide("Settings…").as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, IDM_EXIT, wide("Quit").as_ptr());

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    // Required by Win32 so clicking outside dismisses the tray popup menu.
    SetForegroundWindow(hwnd);
    TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
}

unsafe fn register_configured_hotkey(hwnd: HWND, hotkey: &Hotkey) -> Result<(), String> {
    let _ = UnregisterHotKey(hwnd, HOTKEY_ID);

    let vk = hotkey
        .to_vk()
        .ok_or_else(|| format!("Unsupported key: {}", hotkey.key))?;

    let mut mods = MOD_NOREPEAT;
    if hotkey.ctrl {
        mods |= MOD_CONTROL;
    }
    if hotkey.alt {
        mods |= MOD_ALT;
    }
    if hotkey.shift {
        mods |= MOD_SHIFT;
    }
    if hotkey.win {
        mods |= MOD_WIN;
    }

    let ok = RegisterHotKey(hwnd, HOTKEY_ID, mods, vk);
    if ok == 0 {
        return Err(format!(
            "Could not register {} (may already be in use by another app).",
            hotkey.display()
        ));
    }

    let lock = CURRENT_HOTKEY_LABEL.get_or_init(|| std::sync::Mutex::new(hotkey.display()));
    if let Ok(mut guard) = lock.lock() {
        *guard = hotkey.display();
    }
    Ok(())
}

fn capture_fg() -> Option<isize> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        None
    } else {
        Some(hwnd as isize)
    }
}

fn spawn_popup(target_hwnd: Option<isize>) {
    if POPUP_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => {
            POPUP_RUNNING.store(false, Ordering::SeqCst);
            return;
        }
    };

    thread::spawn(move || {
        let mut cmd = Command::new(exe);
        cmd.arg("--popup");
        if let Some(hwnd) = target_hwnd {
            cmd.arg("--target-hwnd").arg(hwnd.to_string());
        }
        if let Ok(mut child) = cmd.spawn() {
            let _ = child.wait();
        }
        POPUP_RUNNING.store(false, Ordering::SeqCst);
    });
}

fn spawn_settings(tray_hwnd: HWND) {
    if SETTINGS_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => {
            SETTINGS_RUNNING.store(false, Ordering::SeqCst);
            return;
        }
    };

    let tray_hwnd_val = tray_hwnd as isize;
    thread::spawn(move || {
        if let Ok(mut child) = Command::new(exe).arg("--settings").spawn() {
            let _ = child.wait();
        }
        SETTINGS_RUNNING.store(false, Ordering::SeqCst);
        unsafe {
            PostMessageW(tray_hwnd_val as HWND, WM_RELOAD_CONFIG, 0, 0);
        }
    });
}

fn tray_tooltip(hotkey: &Hotkey) -> String {
    format!("React Picker — {}", hotkey.display())
}

unsafe fn add_tray_icon(hwnd: HWND, icon: HICON, tip: &str) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_UID;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAYICON;
    nid.hIcon = icon;
    copy_wide_into(&mut nid.szTip, tip);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn update_tray_tooltip(hwnd: HWND, tip: &str) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_UID;
    nid.uFlags = NIF_TIP;
    copy_wide_into(&mut nid.szTip, tip);
    Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn show_balloon(hwnd: HWND, title: &str, body: &str, is_warning: bool) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_UID;
    nid.uFlags = NIF_INFO;
    nid.dwInfoFlags = if is_warning { NIIF_WARNING } else { NIIF_INFO };
    copy_wide_into(&mut nid.szInfoTitle, title);
    copy_wide_into(&mut nid.szInfo, body);
    Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_UID;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

/// Renders a crisp 32x32 BGRA icon matching the project's indigo smile logo.
unsafe fn create_tray_icon() -> HICON {
    let size: i32 = 32;
    let mut bgra = vec![0u8; (size * size * 4) as usize];

    let set_px = |buf: &mut [u8], x: i32, y: i32, r: u8, g: u8, b: u8, a: u8| {
        if (0..size).contains(&x) && (0..size).contains(&y) {
            let idx = ((y * size + x) * 4) as usize;
            buf[idx] = b;
            buf[idx + 1] = g;
            buf[idx + 2] = r;
            buf[idx + 3] = a;
        }
    };

    for y in 2..30 {
        for x in 2..30 {
            let corner = (x < 7 && y < 7 && (x - 7) * (x - 7) + (y - 7) * (y - 7) > 25)
                || (x > 24 && y < 7 && (x - 24) * (x - 24) + (y - 7) * (y - 7) > 25)
                || (x < 7 && y > 24 && (x - 7) * (x - 7) + (y - 24) * (y - 24) > 25)
                || (x > 24 && y > 24 && (x - 24) * (x - 24) + (y - 24) * (y - 24) > 25);
            if corner {
                continue;
            }
            let border = x <= 3 || x >= 28 || y <= 3 || y >= 28;
            if border {
                set_px(&mut bgra, x, y, 0x58, 0x65, 0xF2, 0xFF);
            } else {
                set_px(&mut bgra, x, y, 0x1E, 0x1F, 0x22, 0xFF);
            }
        }
    }

    // Eyes
    for &(cx, cy) in &[(11, 13), (20, 13)] {
        for dy in -2..=2 {
            for dx in -2..=2 {
                if dx * dx + dy * dy <= 4 {
                    set_px(&mut bgra, cx + dx, cy + dy, 0xF2, 0xF3, 0xF5, 0xFF);
                }
            }
        }
    }

    // Smile arc
    for x in 9..=22 {
        let dx = (x as f32 - 15.5) / 6.5;
        let y = (20.5 + (1.0 - dx * dx).max(0.0).sqrt() * 3.5).round() as i32;
        set_px(&mut bgra, x, y, 0x58, 0x65, 0xF2, 0xFF);
        set_px(&mut bgra, x, y - 1, 0x58, 0x65, 0xF2, 0xFF);
    }

    let hbm_color = CreateBitmap(size, size, 1, 32, bgra.as_ptr() as *const _);
    let mask_bytes = vec![0u8; (size * size / 8) as usize];
    let hbm_mask = CreateBitmap(size, size, 1, 1, mask_bytes.as_ptr() as *const _);

    let ii = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };

    let hicon = CreateIconIndirect(&ii);
    if !hbm_color.is_null() {
        DeleteObject(hbm_color as _);
    }
    if !hbm_mask.is_null() {
        DeleteObject(hbm_mask as _);
    }
    hicon
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_wide_into(dst: &mut [u16], s: &str) {
    let encoded: Vec<u16> = s.encode_utf16().collect();
    let max_len = dst.len().saturating_sub(1);
    let len = encoded.len().min(max_len);
    dst[..len].copy_from_slice(&encoded[..len]);
    dst[len] = 0;
}
