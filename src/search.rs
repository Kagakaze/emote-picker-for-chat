use std::path::{Path, PathBuf};

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Gif,
    Video,
}

impl MediaKind {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "gif" => Some(Self::Gif),
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "avif" => Some(Self::Image),
            "mp4" | "webm" | "mov" | "mkv" | "avi" => Some(Self::Video),
            _ => None,
        }
    }

    pub fn badge(self, ext: &str) -> String {
        match self {
            Self::Gif => "GIF".to_string(),
            Self::Video => ext.to_ascii_uppercase(),
            Self::Image => String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaItem {
    pub path: PathBuf,
    pub display_name: String,
    pub search_key: String,
    pub ext: String,
    pub kind: MediaKind,
}

pub struct MediaIndex {
    pub items: Vec<MediaItem>,
    matcher: Matcher,
}

impl MediaIndex {
    pub fn scan(root: &Path) -> Self {
        let mut items = Vec::new();

        if root.exists() {
            for entry in WalkDir::new(root)
                .follow_links(true)
                .into_iter()
                .filter_entry(|e| {
                    if e.depth() == 0 {
                        return true;
                    }
                    !e.file_name()
                        .to_str()
                        .map(|name| name.starts_with('.'))
                        .unwrap_or(false)
                })
                .filter_map(Result::ok)
            {
                if !entry.file_type().is_file() {
                    continue;
                }

                let path = entry.path();
                let ext = match path.extension().and_then(|e| e.to_str()) {
                    Some(e) => e.to_ascii_lowercase(),
                    None => continue,
                };
                let kind = match MediaKind::from_extension(&ext) {
                    Some(k) => k,
                    None => continue,
                };

                let rel = path.strip_prefix(root).unwrap_or(path);
                let rel_without_ext = rel.with_extension("");
                let search_key = rel_without_ext
                    .to_string_lossy()
                    .replace('\\', "/");

                let display_name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| search_key.clone());

                items.push(MediaItem {
                    path: path.to_path_buf(),
                    display_name,
                    search_key,
                    ext,
                    kind,
                });
            }
        }

        items.sort_by(|a, b| {
            a.search_key
                .to_ascii_lowercase()
                .cmp(&b.search_key.to_ascii_lowercase())
        });

        Self {
            items,
            matcher: Matcher::new(Config::DEFAULT.match_paths()),
        }
    }

    /// Returns matching item indices sorted by descending fuzzy match score.
    pub fn search(&mut self, query: &str) -> Vec<usize> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return (0..self.items.len()).collect();
        }

        let pattern = Pattern::parse(trimmed, CaseMatching::Ignore, Normalization::Smart);
        let candidates: Vec<IndexedKey<'_>> = self
            .items
            .iter()
            .enumerate()
            .map(|(idx, item)| IndexedKey(idx, item.search_key.as_str()))
            .collect();

        let mut matched = pattern.match_list(candidates, &mut self.matcher);
        matched.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0 .0.cmp(&b.0 .0)));
        matched.into_iter().map(|(item, _)| item.0).collect()
    }
}

struct IndexedKey<'a>(usize, &'a str);

impl AsRef<str> for IndexedKey<'_> {
    fn as_ref(&self) -> &str {
        self.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_index(names: &[(&str, &str, MediaKind)]) -> MediaIndex {
        let items = names
            .iter()
            .map(|(key, ext, kind)| MediaItem {
                path: PathBuf::from(format!("/tmp/{key}.{ext}")),
                display_name: key.rsplit('/').next().unwrap_or(key).to_string(),
                search_key: (*key).to_string(),
                ext: (*ext).to_string(),
                kind: *kind,
            })
            .collect();
        MediaIndex {
            items,
            matcher: Matcher::new(Config::DEFAULT.match_paths()),
        }
    }

    #[test]
    fn classifies_supported_extensions() {
        assert_eq!(MediaKind::from_extension("PNG"), Some(MediaKind::Image));
        assert_eq!(MediaKind::from_extension("gif"), Some(MediaKind::Gif));
        assert_eq!(MediaKind::from_extension("mp4"), Some(MediaKind::Video));
        assert_eq!(MediaKind::from_extension("webm"), Some(MediaKind::Video));
        assert_eq!(MediaKind::from_extension("txt"), None);
    }

    #[test]
    fn empty_query_returns_all_in_order() {
        let mut index = make_index(&[
            ("cat/angry", "gif", MediaKind::Gif),
            ("dog/happy", "png", MediaKind::Image),
        ]);
        assert_eq!(index.search("   "), vec![0, 1]);
    }

    #[test]
    fn fuzzy_matches_name_and_subfolder() {
        let mut index = make_index(&[
            ("cat/angry", "gif", MediaKind::Gif),
            ("dog/happy", "png", MediaKind::Image),
            ("memes/bonk", "mp4", MediaKind::Video),
        ]);

        let results = index.search("bnk");
        assert_eq!(results.first().copied(), Some(2));

        let cat_results = index.search("catang");
        assert_eq!(cat_results.first().copied(), Some(0));
    }
}
