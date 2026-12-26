use std::env;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use super::file_to_uri;

fn is_wayland() -> bool {
    env::var_os("WAYLAND_DISPLAY").is_some()
}

fn is_hyprland() -> bool {
    env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
}

pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    let uri = format!("{}\r\n", file_to_uri(path));

    if is_wayland() {
        if run_with_stdin("wl-copy", &["--type", "text/uri-list"], uri.as_bytes()).is_ok() {
            return Ok(());
        }
        return Err(
            "Impossible d'exécuter wl-copy (installe wl-clipboard)".to_string(),
        );
    }

    if run_with_stdin(
        "xclip",
        &["-selection", "clipboard", "-t", "text/uri-list"],
        uri.as_bytes(),
    )
    .is_ok()
    {
        return Ok(());
    }

    Err("Impossible de copier : installe wl-clipboard (Wayland) ou xclip (X11)".to_string())
}

pub fn paste_into_previous_window() -> Result<(), String> {
    if is_wayland() {
        if is_hyprland()
            && run_cmd("hyprctl", &["dispatch", "sendshortcut", "CTRL, V, activewindow"])
        {
            return Ok(());
        }
        if run_cmd("wtype", &["-M", "ctrl", "-k", "v", "-m", "ctrl"]) {
            return Ok(());
        }
        return Err(
            "Collage auto impossible : vérifie hyprctl (Hyprland) ou installe wtype".to_string(),
        );
    }

    if run_cmd("xdotool", &["key", "--clearmodifiers", "ctrl+v"]) {
        return Ok(());
    }

    Err("Collage auto impossible sous X11 (installe xdotool)".to_string())
}

fn run_with_stdin(program: &str, args: &[&str], payload: &[u8]) -> Result<(), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(payload)
            .map_err(|e| format!("{program} stdin: {e}"))?;
    }

    let status = child.wait().map_err(|e| format!("{program} wait: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with {status}"))
    }
}

fn run_cmd(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
