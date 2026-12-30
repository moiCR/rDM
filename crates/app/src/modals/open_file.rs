use std::path::{Path, PathBuf};

use gpui::{App, AppContext, BorrowAppContext, Bounds, Entity, Global, Pixels, WeakEntity, Window};

use crate::{
    components::{
        ConfirmModal,
        morph_component::{LAYER_CONFIRM, Morph, MorphPlacement, MorphSurface},
    },
    lang::ActiveLang,
};

#[derive(Default)]
pub struct OpenFileConfirmState {
    pub pending_path: Option<PathBuf>,
    pub morph: Option<WeakEntity<Morph>>,
}

impl Global for OpenFileConfirmState {}

pub fn is_potentially_executable(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "exe"
            | "msi"
            | "msp"
            | "bat"
            | "cmd"
            | "com"
            | "scr"
            | "pif"
            | "ps1"
            | "psm1"
            | "vbs"
            | "vbe"
            | "js"
            | "jse"
            | "wsf"
            | "wsh"
            | "hta"
            | "lnk"
            | "reg"
            | "jar"
            | "appx"
            | "msix"
            | "sh"
            | "bash"
            | "zsh"
            | "command"
            | "run"
            | "appimage"
            | "dmg"
            | "pkg"
            | "deb"
            | "rpm"
            | "desktop"
    )
}

pub struct OpenFileConfirmModal;

impl OpenFileConfirmModal {
    pub fn create_morph(cx: &mut App) -> Entity<Morph> {
        let morph = cx.new(|_| {
            Morph::new("open-file-confirm-headless-morph")
                .to(|handle, _, cx| {
                    let path = cx
                        .try_global::<OpenFileConfirmState>()
                        .and_then(|state| state.pending_path.clone())
                        .unwrap_or_default();
                    let file_name = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default()
                        .to_string();
                    let title = cx.lang().get("downloads.open_executable_title");
                    let message = cx
                        .lang()
                        .get_with("downloads.open_executable_message", &[("file", &file_name)]);
                    let confirm_label = cx.lang().get("downloads.open_executable_confirm");
                    cx.new(|cx| {
                        ConfirmModal::new(
                            title,
                            message,
                            confirm_label,
                            true,
                            handle,
                            move |_, cx| {
                                if !path.as_os_str().is_empty() {
                                    cx.open_with_system(&path);
                                }
                            },
                            cx,
                        )
                    })
                    .into()
                })
                .to_surface(MorphSurface::rdm_modal)
                .placement(MorphPlacement::Center)
                .priority(LAYER_CONFIRM)
                .on_close(|_, cx| {
                    if cx.has_global::<OpenFileConfirmState>() {
                        cx.update_global::<OpenFileConfirmState, _>(|state, _| {
                            state.pending_path = None;
                        });
                    }
                })
        });
        cx.set_global(OpenFileConfirmState {
            pending_path: None,
            morph: Some(morph.downgrade()),
        });
        morph
    }

    pub fn open_or_confirm(path: &Path, window: &mut Window, cx: &mut App) {
        Self::open_or_confirm_from(path, None, None, window, cx);
    }

    pub fn open_or_confirm_from(
        path: &Path,
        origin: Option<Bounds<Pixels>>,
        from_surface: Option<MorphSurface>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !is_potentially_executable(path) {
            cx.open_with_system(path);
            return;
        }
        if !cx.has_global::<OpenFileConfirmState>() {
            return;
        }
        let weak_morph = cx.global::<OpenFileConfirmState>().morph.clone();
        let path_owned = path.to_path_buf();
        cx.update_global::<OpenFileConfirmState, _>(|state, _| {
            state.pending_path = Some(path_owned);
        });
        if let Some(morph) = weak_morph.and_then(|weak| weak.upgrade()) {
            morph.update(cx, |m, cx| m.open_from(origin, from_surface, window, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_executable_and_safe_extensions() {
        assert!(is_potentially_executable(Path::new("setup.exe")));
        assert!(is_potentially_executable(Path::new("installer.MSI")));
        assert!(is_potentially_executable(Path::new("script.ps1")));
        assert!(is_potentially_executable(Path::new("run.AppImage")));
        assert!(is_potentially_executable(Path::new("shortcut.lnk")));
        assert!(!is_potentially_executable(Path::new("video.mp4")));
        assert!(!is_potentially_executable(Path::new("archive.zip")));
        assert!(!is_potentially_executable(Path::new("document.pdf")));
        assert!(!is_potentially_executable(Path::new("README")));
    }
}
