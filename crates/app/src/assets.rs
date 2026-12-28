use std::borrow::Cow;

use gpui::{App, AssetSource, Result, SharedString};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "public/icons"]
struct IconAssets;

#[derive(RustEmbed)]
#[folder = "public/fonts"]
#[include = "*.ttf"]
struct FontAssets;

#[derive(Default)]
pub struct Assets;

impl Assets {
    pub fn new() -> Self {
        Self
    }

    pub fn load_fonts(&self, cx: &App) {
        let fonts: Vec<Cow<'static, [u8]>> = FontAssets::iter()
            .filter_map(|file| FontAssets::get(file.as_ref()).map(|entry| entry.data))
            .collect();

        if !fonts.is_empty() {
            let _ = cx.text_system().add_fonts(fonts);
        }
    }
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.is_empty() {
            return Ok(None);
        }

        let key = path.strip_prefix("icons/").unwrap_or(path);
        let key = key.strip_prefix("./").unwrap_or(key);
        let key = key.strip_prefix('/').unwrap_or(key);

        if let Some(file) = IconAssets::get(key).or_else(|| IconAssets::get(path)) {
            return Ok(Some(file.data));
        }

        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let prefix = path.strip_prefix("icons/").unwrap_or(path);
        let mut items: Vec<SharedString> = IconAssets::iter()
            .filter_map(|entry| entry.starts_with(prefix).then(|| entry.into()))
            .collect();
        if let Ok(extra) = gpui_kit::assets::Assets.list(path) {
            for item in extra {
                if !items.contains(&item) {
                    items.push(item);
                }
            }
        }
        Ok(items)
    }
}
