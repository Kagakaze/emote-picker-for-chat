#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod config;
mod platform;
mod search;
mod settings_ui;
mod theme;
mod thumbnails;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui;

enum RunMode {
    /// On Windows: silent tray icon + global hotkey. On Linux: one-shot popup.
    Default,
    /// Explicitly show the picker popup once and exit.
    Popup,
    /// Show the settings window once and exit.
    Settings,
}

struct CliArgs {
    mode: RunMode,
    media_dir_override: Option<PathBuf>,
    theme_path: Option<PathBuf>,
    no_paste_override: bool,
    target_hwnd: Option<isize>,
}

fn parse_args() -> Result<Option<CliArgs>, String> {
    let mut mode = RunMode::Default;
    let mut media_dir_override = None;
    let mut theme_path = None;
    let mut no_paste_override = false;
    let mut target_hwnd = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "react-picker — lightweight reaction picker (images, GIFs, videos)\n\
                     \n\
                     USAGE:\n\
                     \treact-picker [OPTIONS]\n\
                     \n\
                     OPTIONS:\n\
                     \t--popup               Open the picker popup directly and exit\n\
                     \t--settings            Open the settings window\n\
                     \t--dir <DIR>           Override media folder (default: <Pictures>/React)\n\
                     \t--theme <JSON>        Load a Noctalia / Matugen JSON theme file\n\
                     \t--no-paste            Copy to clipboard only without sending Ctrl+V\n\
                     \t--target-hwnd <HWND>  (Windows internal) Window to paste into\n\
                     \t-h, --help            Show this help message"
                );
                return Ok(None);
            }
            "--popup" => {
                mode = RunMode::Popup;
            }
            "--settings" => {
                mode = RunMode::Settings;
            }
            "--no-paste" => {
                no_paste_override = true;
            }
            "--dir" => {
                let value = args
                    .next()
                    .ok_or_else(|| "Option --dir requires a folder path".to_string())?;
                media_dir_override = Some(PathBuf::from(value));
            }
            "--theme" => {
                let value = args
                    .next()
                    .ok_or_else(|| "Option --theme requires a JSON file path".to_string())?;
                theme_path = Some(PathBuf::from(value));
            }
            "--target-hwnd" => {
                let value = args
                    .next()
                    .ok_or_else(|| "Option --target-hwnd requires a window handle".to_string())?;
                target_hwnd = value.parse::<isize>().ok();
            }
            other => {
                return Err(format!("Unknown option: {other} (try --help)"));
            }
        }
    }

    Ok(Some(CliArgs {
        mode,
        media_dir_override,
        theme_path,
        no_paste_override,
        target_hwnd,
    }))
}

fn main() -> eframe::Result {
    let cli = match parse_args() {
        Ok(Some(c)) => c,
        Ok(None) => return Ok(()),
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(2);
        }
    };

    let mut cfg = config::AppConfig::load();
    if let Some(dir) = cli.media_dir_override {
        cfg.media_dir = dir;
    }
    if cli.no_paste_override {
        cfg.auto_paste = false;
    }

    let theme = theme::Theme::load(cli.theme_path.as_deref());

    match cli.mode {
        RunMode::Settings => settings_ui::run_settings_window(cfg, theme),
        RunMode::Default => {
            #[cfg(target_os = "windows")]
            {
                if let Err(err) = platform::run_tray_daemon() {
                    eprintln!("react-picker tray error: {err}");
                    std::process::exit(1);
                }
                Ok(())
            }
            #[cfg(not(target_os = "windows"))]
            {
                run_popup(cfg, theme, cli.target_hwnd)
            }
        }
        RunMode::Popup => run_popup(cfg, theme, cli.target_hwnd),
    }
}

fn run_popup(
    cfg: config::AppConfig,
    theme: theme::Theme,
    target_hwnd: Option<isize>,
) -> eframe::Result {
    if !cfg.media_dir.exists() {
        let _ = fs::create_dir_all(&cfg.media_dir);
    }

    // Seed with the handle captured before spawning (from the tray hotkey) if available,
    // and keep tracking in case the user switches chat windows while the popup is open.
    let focus_tracker = platform::FocusTracker::start_with_initial(target_hwnd);
    let stop_focus_tracking = focus_tracker.stop_handle();
    let pending_paste = Arc::new(Mutex::new(false));
    let pending_paste_for_app = Arc::clone(&pending_paste);

    let options = eframe::NativeOptions {
        centered: true,
        viewport: egui::ViewportBuilder::default()
            .with_app_id("react-picker")
            .with_title("React Picker")
            .with_inner_size([464.0, 420.0])
            .with_min_inner_size([320.0, 260.0])
            .with_decorations(false)
            .with_always_on_top()
            .with_resizable(true),
        ..Default::default()
    };

    let media_dir = cfg.media_dir;
    let auto_paste = cfg.auto_paste;

    eframe::run_native(
        "React Picker",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::ReactPickerApp::new(
                cc,
                media_dir,
                auto_paste,
                theme,
                pending_paste_for_app,
                stop_focus_tracking,
            )))
        }),
    )?;

    let prev_window = focus_tracker.last_external_window();
    drop(focus_tracker);

    let should_paste = pending_paste.lock().map(|v| *v).unwrap_or(false);
    if should_paste {
        // Give Hyprland / Windows a brief moment to return focus to the chat window.
        thread::sleep(Duration::from_millis(80));
        if let Err(err) = platform::paste_into_previous_window(prev_window) {
            eprintln!("react-picker: {err}");
        }
    }

    Ok(())
}
