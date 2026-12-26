use std::fmt::Write;
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
mod windows_tray;

/// Returns `<Pictures>/React` using XDG (`~/Images/React` or `~/Pictures/React`) on Linux
/// and `%USERPROFILE%\Pictures\React` on Windows.
pub fn default_media_dir() -> PathBuf {
    let pictures = dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Pictures")))
        .unwrap_or_else(|| PathBuf::from("."));
    pictures.join("React")
}

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Tracks the most recently active external window so Windows restores focus to
/// the right app (e.g., if you switched to Discord while the picker was open).
pub struct FocusTracker {
    #[cfg(target_os = "windows")]
    inner: windows::FocusTracker,
    #[cfg(not(target_os = "windows"))]
    dummy_stop: Arc<AtomicBool>,
}

impl FocusTracker {
    pub fn start_with_initial(initial_override: Option<isize>) -> Self {
        let _ = initial_override;
        Self {
            #[cfg(target_os = "windows")]
            inner: windows::FocusTracker::start_with_initial(initial_override),
            #[cfg(not(target_os = "windows"))]
            dummy_stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Returns a flag that can be set to `true` right before closing the popup
    /// so focus churn during window teardown cannot overwrite the target window.
    pub fn stop_handle(&self) -> Arc<AtomicBool> {
        #[cfg(target_os = "windows")]
        {
            return self.inner.stop_handle();
        }
        #[cfg(not(target_os = "windows"))]
        {
            Arc::clone(&self.dummy_stop)
        }
    }

    pub fn last_external_window(&self) -> Option<isize> {
        #[cfg(target_os = "windows")]
        {
            return self.inner.last_external_window();
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }
}

/// Places a file reference (not raw decoded pixels) on the clipboard so images,
/// animated GIFs, and videos can all be pasted directly into chat apps.
pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        return linux::copy_file_to_clipboard(path);
    }
    #[cfg(target_os = "windows")]
    {
        return windows::copy_file_to_clipboard(path);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = path;
        Err("Unsupported OS for clipboard".to_string())
    }
}

/// Triggers Ctrl+V in the previously focused window after the picker has closed.
pub fn paste_into_previous_window(prev_window: Option<isize>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let _ = prev_window;
        return linux::paste_into_previous_window();
    }
    #[cfg(target_os = "windows")]
    {
        return windows::paste_into_previous_window(prev_window);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = prev_window;
        Err("Unsupported OS for auto-paste".to_string())
    }
}

/// Starts the silent Windows system tray daemon with global hotkey support.
#[cfg(target_os = "windows")]
pub fn run_tray_daemon() -> Result<(), String> {
    windows_tray::run_tray_daemon()
}

/// Opens a native folder selection dialog (Windows).
pub fn pick_folder(initial_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        return windows_tray::pick_folder(initial_dir);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = initial_dir;
        None
    }
}

/// Encodes a local path as a `file://` URI suitable for `text/uri-list`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn file_to_uri(path: &Path) -> String {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = abs.to_string_lossy();
    let normalized = raw.replace('\\', "/");

    let mut out = String::with_capacity("file://".len() + normalized.len() + 8);
    out.push_str("file://");
    if !normalized.starts_with('/') {
        out.push('/');
    }

    for byte in normalized.bytes() {
        let is_unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/' | b':');
        if is_unreserved {
            out.push(byte as char);
        } else {
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_spaces_and_unicode_in_file_uri() {
        let uri = file_to_uri(Path::new("/home/user/Images/React/mon chat.gif"));
        assert!(uri.starts_with("file:///"));
        assert!(uri.ends_with("mon%20chat.gif"));
    }
}
