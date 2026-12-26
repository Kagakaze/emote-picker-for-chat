use std::path::PathBuf;

use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

use crate::config::{available_keys, AppConfig};
use crate::platform;
use crate::theme::Theme;

pub fn run_settings_window(config: AppConfig, theme: Theme) -> eframe::Result {
    let options = eframe::NativeOptions {
        centered: true,
        viewport: egui::ViewportBuilder::default()
            .with_app_id("react-picker-settings")
            .with_title("React Picker — Settings")
            .with_inner_size([460.0, 290.0])
            .with_min_inner_size([400.0, 260.0])
            .with_always_on_top()
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "React Picker — Settings",
        options,
        Box::new(move |cc| Ok(Box::new(SettingsApp::new(cc, config, theme)))),
    )
}

struct SettingsApp {
    media_dir_text: String,
    auto_paste: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    key: String,
    keys: Vec<String>,
    theme: Theme,
    error: Option<String>,
}

impl SettingsApp {
    fn new(cc: &eframe::CreationContext<'_>, config: AppConfig, theme: Theme) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = theme.bg_main;
        visuals.panel_fill = theme.bg_main;
        visuals.selection.bg_fill = theme.accent;
        visuals.override_text_color = Some(theme.text_primary);
        cc.egui_ctx.set_visuals(visuals);

        Self {
            media_dir_text: config.media_dir.to_string_lossy().into_owned(),
            auto_paste: config.auto_paste,
            ctrl: config.hotkey.ctrl,
            alt: config.hotkey.alt,
            shift: config.hotkey.shift,
            win: config.hotkey.win,
            key: config.hotkey.key,
            keys: available_keys(),
            theme,
            error: None,
        }
    }

    fn current_hotkey_preview(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.win {
            parts.push("Win");
        }
        parts.push(self.key.as_str());
        parts.join(" + ")
    }

    fn save(&mut self, ctx: &egui::Context) {
        let trimmed = self.media_dir_text.trim();
        if trimmed.is_empty() {
            self.error = Some("Please enter a valid media folder.".to_string());
            return;
        }

        let cfg = AppConfig {
            media_dir: PathBuf::from(trimmed),
            auto_paste: self.auto_paste,
            hotkey: crate::config::Hotkey {
                ctrl: self.ctrl,
                alt: self.alt,
                shift: self.shift,
                win: self.win,
                key: self.key.clone(),
            },
        };

        if !cfg.media_dir.exists() {
            if let Err(err) = std::fs::create_dir_all(&cfg.media_dir) {
                self.error = Some(format!("Unable to create this folder: {err}"));
                return;
            }
        }

        match cfg.save() {
            Ok(_) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(err) => {
                self.error = Some(err);
            }
        }
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let esc_pressed = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                || i.key_pressed(egui::Key::Escape)
        });
        if esc_pressed {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
            return;
        }

        let theme = self.theme;
        let frame = egui::Frame::default()
            .fill(theme.bg_main)
            .inner_margin(Margin::same(16));

        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            ui.label(
                RichText::new("React Picker Settings")
                    .size(16.0)
                    .strong()
                    .color(theme.text_primary),
            );
            ui.add_space(14.0);

            // Media folder
            ui.label(
                RichText::new("Media folder (React)")
                    .size(12.5)
                    .color(theme.text_muted),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let input_w = (ui.available_width() - 96.0).max(160.0);
                let box_frame = egui::Frame::default()
                    .fill(theme.bg_surface)
                    .inner_margin(Margin::symmetric(8, 6))
                    .corner_radius(CornerRadius::same(6))
                    .stroke(Stroke::new(1.0_f32, theme.border));

                box_frame.show(ui, |ui| {
                    ui.add_sized(
                        [input_w - 16.0, 18.0],
                        egui::TextEdit::singleline(&mut self.media_dir_text)
                            .frame(false)
                            .text_color(theme.text_primary),
                    );
                });

                if ui.add_sized([88.0, 30.0], egui::Button::new("Browse…")).clicked() {
                    let initial = PathBuf::from(self.media_dir_text.trim());
                    if let Some(chosen) = platform::pick_folder(&initial) {
                        self.media_dir_text = chosen.to_string_lossy().into_owned();
                        self.error = None;
                    }
                }
            });

            ui.add_space(14.0);

            // Hotkey
            ui.label(
                RichText::new("Global shortcut to open the picker")
                    .size(12.5)
                    .color(theme.text_muted),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.ctrl, "Ctrl");
                ui.checkbox(&mut self.alt, "Alt");
                ui.checkbox(&mut self.shift, "Shift");
                ui.checkbox(&mut self.win, "Win");
                ui.add_space(8.0);
                egui::ComboBox::from_id_salt("hotkey_key_combo")
                    .selected_text(&self.key)
                    .width(74.0)
                    .show_ui(ui, |ui| {
                        for k in &self.keys {
                            ui.selectable_value(&mut self.key, k.clone(), k);
                        }
                    });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("Active shortcut: {}", self.current_hotkey_preview()))
                    .size(12.0)
                    .color(theme.accent),
            );

            ui.add_space(12.0);
            ui.checkbox(
                &mut self.auto_paste,
                "Auto-paste (send Ctrl+V after selection)",
            );

            if let Some(err) = &self.error {
                ui.add_space(8.0);
                ui.label(RichText::new(err).size(11.5).color(theme.text_error));
            }

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if let Some(path) = AppConfig::config_path() {
                    ui.label(
                        RichText::new(path.file_name().unwrap_or_default().to_string_lossy())
                            .size(10.5)
                            .color(theme.text_muted),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let save_btn = egui::Button::new(
                        RichText::new("Save").color(theme.on_accent).strong(),
                    )
                    .fill(theme.accent)
                    .corner_radius(CornerRadius::same(6));
                    if ui.add_sized([104.0, 30.0], save_btn).clicked() {
                        self.save(ctx);
                    }
                    ui.add_space(6.0);
                    if ui.add_sized([84.0, 30.0], egui::Button::new("Cancel")).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        });
    }
}
