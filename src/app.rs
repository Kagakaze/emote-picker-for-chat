use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke, StrokeKind, Vec2};

use crate::platform;
use crate::search::{MediaIndex, MediaKind};
use crate::theme::Theme;
use crate::thumbnails::ThumbnailCache;

const CARD_WIDTH: f32 = 100.0;
const CARD_HEIGHT: f32 = 104.0;
const CARD_GAP: f32 = 8.0;

pub struct ReactPickerApp {
    media_dir: PathBuf,
    auto_paste_default: bool,
    theme: Theme,
    index: MediaIndex,
    query: String,
    filtered: Vec<usize>,
    selected: usize,
    scroll_to_selected: bool,
    first_frame: bool,
    thumbnails: ThumbnailCache,
    status_error: Option<String>,
    pending_paste: Arc<Mutex<bool>>,
    stop_focus_tracking: Arc<AtomicBool>,
}

impl ReactPickerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        media_dir: PathBuf,
        auto_paste_default: bool,
        theme: Theme,
        pending_paste: Arc<Mutex<bool>>,
        stop_focus_tracking: Arc<AtomicBool>,
    ) -> Self {
        configure_theme(&cc.egui_ctx, &theme);
        let mut index = MediaIndex::scan(&media_dir);
        let filtered = index.search("");
        let thumbnails = ThumbnailCache::new(cc.egui_ctx.clone());

        Self {
            media_dir,
            auto_paste_default,
            theme,
            index,
            query: String::new(),
            filtered,
            selected: 0,
            scroll_to_selected: false,
            first_frame: true,
            thumbnails,
            status_error: None,
            pending_paste,
            stop_focus_tracking,
        }
    }

    fn refilter(&mut self) {
        self.filtered = self.index.search(&self.query);
        self.selected = 0;
        self.scroll_to_selected = true;
    }

    fn pick_item(&mut self, ctx: &egui::Context, filtered_pos: usize, should_paste: bool) {
        let Some(&item_idx) = self.filtered.get(filtered_pos) else {
            return;
        };
        let path = self.index.items[item_idx].path.clone();

        match platform::copy_file_to_clipboard(&path) {
            Ok(()) => {
                // Freeze the target window before teardown triggers OS focus churn.
                self.stop_focus_tracking.store(true, Ordering::Relaxed);
                if should_paste {
                    if let Ok(mut flag) = self.pending_paste.lock() {
                        *flag = true;
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(err) => {
                self.status_error = Some(err);
            }
        }
    }

    fn close_without_paste(&mut self, ctx: &egui::Context) {
        self.stop_focus_tracking.store(true, Ordering::Relaxed);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        ctx.request_repaint();
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, columns: usize) {
        let esc_pressed = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                || i.key_pressed(egui::Key::Escape)
        });
        if esc_pressed {
            self.close_without_paste(ctx);
            return;
        }

        let count = self.filtered.len();
        if count == 0 {
            return;
        }

        let shift_held = ctx.input(|i| i.modifiers.shift);
        let mut move_by: isize = 0;

        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
            move_by += columns as isize;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
            move_by -= columns as isize;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
            move_by += 1;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab)) {
            move_by -= 1;
        }

        if self.query.is_empty() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)) {
                move_by += 1;
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
                move_by -= 1;
            }
        }

        if move_by != 0 {
            let next = (self.selected as isize + move_by).clamp(0, count as isize - 1) as usize;
            if next != self.selected {
                self.selected = next;
                self.scroll_to_selected = true;
            }
        }

        let enter_pressed = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
        });
        if enter_pressed {
            // Shift+Enter copies only; Enter follows the default auto-paste mode.
            let should_paste = if shift_held {
                false
            } else {
                self.auto_paste_default
            };
            self.pick_item(ctx, self.selected, should_paste);
        }
    }
}

impl eframe::App for ReactPickerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.thumbnails.poll(ctx);

        // Close immediately on Escape regardless of widget focus or modifiers.
        let esc_pressed = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                || i.key_pressed(egui::Key::Escape)
        });
        if esc_pressed {
            self.close_without_paste(ctx);
            return;
        }

        let theme = self.theme;
        let panel_frame = egui::Frame::default()
            .fill(theme.bg_main)
            .inner_margin(Margin::same(12))
            .stroke(Stroke::new(1.0_f32, theme.border))
            .corner_radius(CornerRadius::same(10));

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ctx, |ui| {
                let avail_w = ui.available_width();
                let columns = ((avail_w + CARD_GAP) / (CARD_WIDTH + CARD_GAP))
                    .floor()
                    .max(1.0) as usize;

                self.handle_shortcuts(ctx, columns);

                // Search bar
                let search_id = egui::Id::new("react_search_input");
                let search_frame = egui::Frame::default()
                    .fill(theme.bg_surface)
                    .inner_margin(Margin::symmetric(10, 8))
                    .corner_radius(CornerRadius::same(8))
                    .stroke(Stroke::new(1.0_f32, theme.border));

                search_frame.show(ui, |ui| {
                    let response = ui.add_sized(
                        [ui.available_width(), 20.0],
                        egui::TextEdit::singleline(&mut self.query)
                            .id(search_id)
                            .frame(false)
                            .text_color(theme.text_primary)
                            .hint_text(
                                RichText::new("Search an image, GIF, or video…")
                                    .color(theme.text_muted),
                            ),
                    );
                    if self.first_frame {
                        response.request_focus();
                        self.first_frame = false;
                    }
                    if response.changed() {
                        self.refilter();
                    }
                });

                ui.add_space(10.0);

                // Results area
                let footer_height = 24.0;
                let scroll_height = (ui.available_height() - footer_height).max(80.0);

                egui::ScrollArea::vertical()
                    .max_height(scroll_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.index.items.is_empty() {
                            ui.vertical_centered(|ui| {
                                ui.add_space(56.0);
                                ui.label(
                                    RichText::new("No media found")
                                        .size(15.0)
                                        .color(theme.text_primary),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Add your images, GIFs, or videos to:\n{}",
                                        self.media_dir.display()
                                    ))
                                    .size(12.0)
                                    .color(theme.text_muted),
                                );
                            });
                            return;
                        }

                        if self.filtered.is_empty() {
                            ui.vertical_centered(|ui| {
                                ui.add_space(56.0);
                                ui.label(
                                    RichText::new(format!("No results for \"{}\"", self.query))
                                        .size(13.0)
                                        .color(theme.text_muted),
                                );
                            });
                            return;
                        }

                        let mut clicked: Option<(usize, bool)> = None;
                        let total_card_w = columns as f32 * CARD_WIDTH
                            + (columns.saturating_sub(1)) as f32 * CARD_GAP;
                        let side_pad = ((ui.available_width() - total_card_w) * 0.5).max(0.0);

                        let rows = self.filtered.len().div_ceil(columns);
                        for row in 0..rows {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = CARD_GAP;
                                if side_pad > 0.0 {
                                    ui.add_space(side_pad);
                                }

                                for col in 0..columns {
                                    let pos = row * columns + col;
                                    let Some(&item_idx) = self.filtered.get(pos) else {
                                        break;
                                    };
                                    let item = &self.index.items[item_idx];
                                    let is_selected = pos == self.selected;

                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(CARD_WIDTH, CARD_HEIGHT),
                                        egui::Sense::click(),
                                    );

                                    if is_selected && self.scroll_to_selected {
                                        ui.scroll_to_rect(rect, None);
                                        self.scroll_to_selected = false;
                                    }

                                    let hovered = resp.hovered();
                                    let fill = if is_selected {
                                        theme.bg_card_selected
                                    } else if hovered {
                                        theme.bg_card_hover
                                    } else {
                                        theme.bg_card
                                    };
                                    let stroke = if is_selected {
                                        Stroke::new(2.0_f32, theme.accent)
                                    } else {
                                        Stroke::NONE
                                    };

                                    let painter = ui.painter();
                                    painter.rect_filled(rect, CornerRadius::same(8), fill);
                                    if stroke != Stroke::NONE {
                                        painter.rect_stroke(
                                            rect,
                                            CornerRadius::same(8),
                                            stroke,
                                            StrokeKind::Inside,
                                        );
                                    }

                                    // Thumbnail box
                                    let thumb_rect = egui::Rect::from_min_max(
                                        rect.min + Vec2::new(6.0, 6.0),
                                        egui::pos2(rect.max.x - 6.0, rect.max.y - 24.0),
                                    );

                                    if let Some(tex) =
                                        self.thumbnails.get_or_request(&item.path, item.kind)
                                    {
                                        let sized = egui::load::SizedTexture::new(
                                            tex.id(),
                                            tex.size_vec2(),
                                        );
                                        let img_size = fit_size(tex.size_vec2(), thumb_rect.size());
                                        let img_rect =
                                            egui::Rect::from_center_size(thumb_rect.center(), img_size);
                                        egui::Image::from_texture(sized)
                                            .corner_radius(CornerRadius::same(5))
                                            .paint_at(ui, img_rect);
                                    } else {
                                        painter.rect_filled(
                                            thumb_rect,
                                            CornerRadius::same(5),
                                            theme.thumb_bg,
                                        );
                                        let placeholder = match item.kind {
                                            MediaKind::Video => item.ext.to_ascii_uppercase(),
                                            MediaKind::Gif => "GIF".to_string(),
                                            MediaKind::Image => "IMG".to_string(),
                                        };
                                        painter.text(
                                            thumb_rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            placeholder,
                                            egui::FontId::proportional(13.0),
                                            theme.text_muted,
                                        );
                                    }

                                    // Badge for GIF / Video
                                    let badge = item.kind.badge(&item.ext);
                                    if !badge.is_empty() {
                                        let (badge_bg, badge_fg) = match item.kind {
                                            MediaKind::Gif => (theme.badge_gif, theme.on_badge_gif),
                                            MediaKind::Video => {
                                                (theme.badge_video, theme.on_badge_video)
                                            }
                                            MediaKind::Image => (theme.accent, theme.on_accent),
                                        };
                                        let galley = painter.layout_no_wrap(
                                            badge,
                                            egui::FontId::proportional(9.5),
                                            badge_fg,
                                        );
                                        let pad = Vec2::new(4.0, 2.0);
                                        let b_size = galley.size() + pad * 2.0;
                                        let b_rect = egui::Rect::from_min_size(
                                            thumb_rect.min + Vec2::new(3.0, 3.0),
                                            b_size,
                                        );
                                        painter.rect_filled(
                                            b_rect,
                                            CornerRadius::same(3),
                                            badge_bg,
                                        );
                                        painter.galley(b_rect.min + pad, galley, badge_fg);
                                    }

                                    // Truncated file label
                                    let label = truncate_label(&item.display_name, 14);
                                    let label_pos =
                                        egui::pos2(rect.center().x, rect.max.y - 12.0);
                                    painter.text(
                                        label_pos,
                                        egui::Align2::CENTER_CENTER,
                                        label,
                                        egui::FontId::proportional(11.0),
                                        if is_selected {
                                            theme.text_primary
                                        } else {
                                            theme.text_muted
                                        },
                                    );

                                    if resp.clicked() {
                                        let shift = ui.input(|i| i.modifiers.shift);
                                        let should_paste = if shift {
                                            false
                                        } else {
                                            self.auto_paste_default
                                        };
                                        clicked = Some((pos, should_paste));
                                    }
                                    resp.on_hover_text(&item.search_key);
                                }
                            });
                            ui.add_space(CARD_GAP);
                        }

                        if let Some((pos, should_paste)) = clicked {
                            self.selected = pos;
                            self.pick_item(ctx, pos, should_paste);
                        }
                    });

                // Footer
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if let Some(err) = &self.status_error {
                        ui.label(RichText::new(err).size(11.0).color(theme.text_error));
                    } else {
                        let count = self.filtered.len();
                        let hint = if self.auto_paste_default {
                            "Enter: paste  •  Shift+Enter: copy  •  Esc: close"
                        } else {
                            "Enter: copy  •  Esc: close"
                        };
                        ui.label(
                            RichText::new(format!(
                                "{count} item{}  •  {hint}",
                                if count > 1 { "s" } else { "" }
                            ))
                            .size(11.0)
                            .color(theme.text_muted),
                        );
                    }
                });
            });
    }
}

fn configure_theme(ctx: &egui::Context, theme: &Theme) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = theme.bg_main;
    visuals.panel_fill = theme.bg_main;
    visuals.selection.bg_fill = theme.accent;
    visuals.override_text_color = Some(theme.text_primary);
    ctx.set_visuals(visuals);
}

fn fit_size(src: Vec2, bounds: Vec2) -> Vec2 {
    if src.x <= 0.0 || src.y <= 0.0 || bounds.x <= 0.0 || bounds.y <= 0.0 {
        return bounds;
    }
    let scale = (bounds.x / src.x).min(bounds.y / src.y);
    Vec2::new(src.x * scale, src.y * scale)
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
