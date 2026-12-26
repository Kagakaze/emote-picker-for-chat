use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use clipboard_win::{raw, Clipboard};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    VK_CONTROL, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetForegroundWindow,
};

pub struct FocusTracker {
    last_hwnd: Arc<AtomicIsize>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl FocusTracker {
    pub fn start_with_initial(initial_override: Option<isize>) -> Self {
        let initial = initial_override
            .filter(|&h| h != 0)
            .or_else(current_external_hwnd)
            .unwrap_or(0);
        let last_hwnd = Arc::new(AtomicIsize::new(initial));
        let stop = Arc::new(AtomicBool::new(false));

        let last_clone = Arc::clone(&last_hwnd);
        let stop_clone = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            while !stop_clone.load(Ordering::Relaxed) {
                if let Some(hwnd) = current_external_hwnd() {
                    last_clone.store(hwnd, Ordering::Relaxed);
                }
                thread::sleep(Duration::from_millis(50));
            }
        });

        Self {
            last_hwnd,
            stop,
            handle: Some(handle),
        }
    }

    pub fn stop_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }

    pub fn last_external_window(&self) -> Option<isize> {
        let val = self.last_hwnd.load(Ordering::Relaxed);
        if val == 0 {
            None
        } else {
            let hwnd: HWND = val as HWND;
            let valid = unsafe { IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 };
            if valid {
                Some(val)
            } else {
                None
            }
        }
    }
}

impl Drop for FocusTracker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn current_external_hwnd() -> Option<isize> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }

    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == std::process::id() {
        return None;
    }

    if unsafe { IsWindowVisible(hwnd) == 0 } {
        return None;
    }

    Some(hwnd as isize)
}

pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let abs_str = abs.to_string_lossy();
    // std::fs::canonicalize on Windows adds the \\?\ verbatim prefix, which some chat apps reject.
    let cleaned = abs_str.strip_prefix(r"\\?\").unwrap_or(&abs_str);

    let _clip = Clipboard::new_attempts(10)
        .map_err(|e| format!("Unable to open Windows clipboard: {e}"))?;
    raw::set_file_list(&[cleaned])
        .map_err(|e| format!("Unable to copy file to clipboard: {e}"))?;

    Ok(())
}

pub fn paste_into_previous_window(prev_window: Option<isize>) -> Result<(), String> {
    if let Some(hwnd_val) = prev_window {
        let hwnd: HWND = hwnd_val as HWND;
        unsafe {
            SetForegroundWindow(hwnd);
        }
        thread::sleep(Duration::from_millis(40));
    }

    let inputs = [
        key_input(VK_CONTROL, false),
        key_input(VK_V, false),
        key_input(VK_V, true),
        key_input(VK_CONTROL, true),
    ];

    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    if sent == inputs.len() as u32 {
        Ok(())
    } else {
        Err("SendInput failed to send Ctrl+V".to_string())
    }
}

fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
