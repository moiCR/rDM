use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DownloadCategory {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub directory: PathBuf,
    pub extensions: Vec<String>,
    #[serde(default)]
    pub builtin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CategoriesConfig {
    pub enabled: bool,
    pub items: Vec<DownloadCategory>,
}

impl Default for CategoriesConfig {
    fn default() -> Self {
        let base = dirs::download_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::default_for_download_dir(&base)
    }
}

impl CategoriesConfig {
    pub fn default_for_download_dir(download_dir: &Path) -> Self {
        let build = |id: &str, name: &str, folder: &str, exts: &[&str]| DownloadCategory {
            id: id.to_string(),
            name: name.to_string(),
            enabled: true,
            directory: download_dir.join(folder),
            extensions: exts.iter().map(|ext| (*ext).to_string()).collect(),
            builtin: true,
        };

        Self {
            enabled: true,
            items: vec![
                build(
                    "video",
                    "Video",
                    "Video",
                    &["mp4", "mkv", "webm", "avi", "mov", "wmv", "flv"],
                ),
                build(
                    "audio",
                    "Audio",
                    "Music",
                    &["mp3", "flac", "wav", "ogg", "m4a", "aac", "opus"],
                ),
                build(
                    "archives",
                    "Archives",
                    "Archives",
                    &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "zst"],
                ),
                build(
                    "programs",
                    "Programs",
                    "Programs",
                    &["exe", "msi", "dmg", "pkg", "appimage", "deb", "rpm", "apk"],
                ),
                build(
                    "documents",
                    "Documents",
                    "Documents",
                    &[
                        "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "epub",
                        "csv",
                    ],
                ),
                build(
                    "images",
                    "Images",
                    "Images",
                    &[
                        "png", "jpg", "jpeg", "webp", "gif", "svg", "bmp", "ico", "avif",
                    ],
                ),
            ],
        }
    }

    pub fn normalize_extensions(raw: &str) -> Vec<String> {
        let mut out = Vec::new();
        for token in raw.split(|ch: char| ch == ',' || ch.is_whitespace() || ch == ';') {
            let clean = token.trim().trim_start_matches('.').to_ascii_lowercase();
            if !clean.is_empty() && !out.contains(&clean) {
                out.push(clean);
            }
        }
        out
    }

    pub fn match_filename(&self, file_name: &str) -> Option<&DownloadCategory> {
        if !self.enabled {
            return None;
        }
        let ext = Path::new(file_name)
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())?;
        self.items.iter().find(|category| {
            category.enabled
                && category
                    .extensions
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(&ext))
        })
    }

    pub fn find(&self, id: &str) -> Option<&DownloadCategory> {
        self.items.iter().find(|category| category.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_enabled_categories_case_insensitively() {
        let cfg = CategoriesConfig::default_for_download_dir(Path::new("/downloads"));
        assert_eq!(
            cfg.match_filename("movie.MKV").map(|c| c.id.as_str()),
            Some("video")
        );
        assert_eq!(
            cfg.match_filename("installer.AppImage")
                .map(|c| c.id.as_str()),
            Some("programs")
        );
        assert_eq!(cfg.match_filename("no_extension"), None);
        assert_eq!(cfg.match_filename("unknown.xyz"), None);
    }

    #[test]
    fn respects_master_and_individual_toggles() {
        let mut cfg = CategoriesConfig::default_for_download_dir(Path::new("/downloads"));
        if let Some(video) = cfg.items.iter_mut().find(|c| c.id == "video") {
            video.enabled = false;
        }
        assert_eq!(cfg.match_filename("clip.mp4"), None);
        assert_eq!(
            cfg.match_filename("song.mp3").map(|c| c.id.as_str()),
            Some("audio")
        );

        cfg.enabled = false;
        assert_eq!(cfg.match_filename("song.mp3"), None);
    }

    #[test]
    fn normalizes_extension_lists_and_legacy_json() -> Result<(), serde_json::Error> {
        assert_eq!(
            CategoriesConfig::normalize_extensions(".MP4, mkv  .mp4; WebM"),
            vec!["mp4", "mkv", "webm"]
        );
        let parsed: CategoriesConfig = serde_json::from_str("{}")?;
        assert!(parsed.enabled);
        assert!(!parsed.items.is_empty());
        Ok(())
    }
}
