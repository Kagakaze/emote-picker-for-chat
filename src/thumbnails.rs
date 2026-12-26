use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::UNIX_EPOCH;

use eframe::egui;
use image::imageops::FilterType;

use crate::search::MediaKind;

const THUMB_MAX_SIDE: u32 = 160;
const WORKER_THREADS: usize = 2;

struct ThumbRequest {
    path: PathBuf,
    kind: MediaKind,
}

enum ThumbResult {
    Loaded {
        path: PathBuf,
        image: egui::ColorImage,
    },
    Failed {
        path: PathBuf,
    },
}

enum ThumbState {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

pub struct ThumbnailCache {
    entries: HashMap<PathBuf, ThumbState>,
    in_flight: HashSet<PathBuf>,
    req_tx: Sender<ThumbRequest>,
    res_rx: Receiver<ThumbResult>,
}

impl ThumbnailCache {
    pub fn new(ctx: egui::Context) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<ThumbRequest>();
        let (res_tx, res_rx) = mpsc::channel::<ThumbResult>();
        let shared_rx = std::sync::Arc::new(std::sync::Mutex::new(req_rx));

        for _ in 0..WORKER_THREADS {
            let rx = std::sync::Arc::clone(&shared_rx);
            let tx = res_tx.clone();
            let repaint_ctx = ctx.clone();

            thread::spawn(move || loop {
                let req = {
                    let guard = match rx.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    guard.recv()
                };

                let req = match req {
                    Ok(r) => r,
                    Err(_) => break,
                };

                let outcome = match load_thumbnail(&req.path, req.kind) {
                    Some(image) => ThumbResult::Loaded {
                        path: req.path,
                        image,
                    },
                    None => ThumbResult::Failed { path: req.path },
                };

                if tx.send(outcome).is_err() {
                    break;
                }
                repaint_ctx.request_repaint();
            });
        }

        Self {
            entries: HashMap::new(),
            in_flight: HashSet::new(),
            req_tx,
            res_rx,
        }
    }

    /// Uploads completed background thumbnails into GPU textures.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(res) = self.res_rx.try_recv() {
            match res {
                ThumbResult::Loaded { path, image } => {
                    self.in_flight.remove(&path);
                    let tex = ctx.load_texture(
                        path.to_string_lossy(),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.entries.insert(path, ThumbState::Ready(tex));
                }
                ThumbResult::Failed { path } => {
                    self.in_flight.remove(&path);
                    self.entries.insert(path, ThumbState::Failed);
                }
            }
        }
    }

    /// Returns the loaded texture if ready, otherwise enqueues a background load.
    pub fn get_or_request(&mut self, path: &Path, kind: MediaKind) -> Option<&egui::TextureHandle> {
        if !self.entries.contains_key(path) && self.in_flight.insert(path.to_path_buf()) {
            self.entries
                .insert(path.to_path_buf(), ThumbState::Loading);
            let _ = self.req_tx.send(ThumbRequest {
                path: path.to_path_buf(),
                kind,
            });
        }

        match self.entries.get(path) {
            Some(ThumbState::Ready(tex)) => Some(tex),
            _ => None,
        }
    }
}

fn load_thumbnail(path: &Path, kind: MediaKind) -> Option<egui::ColorImage> {
    match kind {
        MediaKind::Image | MediaKind::Gif => load_image_thumbnail(path),
        MediaKind::Video => load_video_thumbnail(path),
    }
}

fn load_image_thumbnail(path: &Path) -> Option<egui::ColorImage> {
    let img = image::open(path).ok()?;
    let resized = img.resize(THUMB_MAX_SIDE, THUMB_MAX_SIDE, FilterType::Triangle);
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

fn load_video_thumbnail(path: &Path) -> Option<egui::ColorImage> {
    let cache_path = video_cache_path(path)?;
    if cache_path.exists() {
        return load_image_thumbnail(&cache_path);
    }

    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let generated = run_ffmpegthumbnailer(path, &cache_path) || run_ffmpeg(path, &cache_path);
    if generated && cache_path.exists() {
        load_image_thumbnail(&cache_path)
    } else {
        None
    }
}

fn video_cache_path(path: &Path) -> Option<PathBuf> {
    let base = dirs::cache_dir()?;
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    mtime.hash(&mut hasher);
    let key = hasher.finish();

    Some(base.join("react-picker").join("thumbs").join(format!("{key:016x}.png")))
}

fn run_ffmpegthumbnailer(input: &Path, output: &Path) -> bool {
    Command::new("ffmpegthumbnailer")
        .arg("-i")
        .arg(input)
        .arg("-o")
        .arg(output)
        .arg("-s")
        .arg(THUMB_MAX_SIDE.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_ffmpeg(input: &Path, output: &Path) -> bool {
    let scale = format!("scale={THUMB_MAX_SIDE}:-1");
    Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(input)
        .args(["-frames:v", "1", "-vf", &scale])
        .arg(output)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
