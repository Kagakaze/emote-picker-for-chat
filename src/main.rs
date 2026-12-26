mod app;
mod platform;
mod search;
mod theme;
mod thumbnails;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui;

struct Config {
    media_dir: PathBuf,
    theme_path: Option<PathBuf>,
    auto_paste: bool,
}

fn parse_args() -> Result<Option<Config>, String> {
    let mut media_dir = platform::default_media_dir();
    let mut theme_path = None;
    let mut auto_paste = true;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "react-picker — sélecteur léger de réactions (images, GIFs, vidéos)\n\
                     \n\
                     USAGE:\n\
                     \treact-picker [OPTIONS]\n\
                     \n\
                     OPTIONS:\n\
                     \t--dir <DOSSIER>   Dossier de médias (défaut : <Images>/React)\n\
                     \t--theme <JSON>    Fichier de thème Noctalia JSON\n\
                     \t--no-paste        Copie seulement dans le presse-papier sans Ctrl+V\n\
                     \t-h, --help        Affiche cette aide"
                );
                return Ok(None);
            }
            "--no-paste" => {
                auto_paste = false;
            }
            "--dir" => {
                let value = args
                    .next()
                    .ok_or_else(|| "L'option --dir attend un chemin de dossier".to_string())?;
                media_dir = PathBuf::from(value);
            }
            "--theme" => {
                let value = args
                    .next()
                    .ok_or_else(|| "L'option --theme attend un chemin de fichier JSON".to_string())?;
                theme_path = Some(PathBuf::from(value));
            }
            other => {
                return Err(format!("Option inconnue : {other} (utilise --help)"));
            }
        }
    }

    Ok(Some(Config {
        media_dir,
        theme_path,
        auto_paste,
    }))
}

fn main() -> eframe::Result {
    let config = match parse_args() {
        Ok(Some(cfg)) => cfg,
        Ok(None) => return Ok(()),
        Err(err) => {
            eprintln!("Erreur : {err}");
            std::process::exit(2);
        }
    };

    if !config.media_dir.exists() {
        let _ = fs::create_dir_all(&config.media_dir);
    }

    let theme = theme::Theme::load(config.theme_path.as_deref());

    // Tracks the most recently focused external window so switching to another app
    // (like Discord) while the picker is open pastes into that app instead of the launcher.
    let focus_tracker = platform::FocusTracker::start();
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

    let media_dir = config.media_dir;
    let auto_paste = config.auto_paste;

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
