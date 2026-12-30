use std::{collections::VecDeque, path::PathBuf};

use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use rdm_core::{InterceptedDownload, task::PostProcessAction};
use uuid::Uuid;

use crate::{
    components::{
        IconButton, Select, SelectOption,
        morph_component::{Morph, MorphHandle, MorphPlacement, MorphSurface},
    },
    lang::{ActiveLang, Lang},
    state::{CoreContext, DownloadRequest},
    theme::ActiveTheme,
};

mod widgets;

#[derive(Default)]
pub struct NewDownloadModalState {
    morph: Option<WeakEntity<Morph>>,
    active_item: Option<InterceptedDownload>,
    active_form: Option<WeakEntity<DownloadForm>>,
    pending: VecDeque<InterceptedDownload>,
}

impl Global for NewDownloadModalState {}

struct DownloadForm {
    morph: MorphHandle,
    url: Entity<TextareaState>,
    file_name: Entity<InputState>,
    connections: Entity<InputState>,
    speed_limit: Entity<InputState>,
    checksum: Entity<InputState>,
    headers: Entity<TextareaState>,
    cookies: Entity<InputState>,
    category_select: Entity<Select>,
    selected_category: Option<String>,
    manual_category: bool,
    manual_directory: bool,
    network_expanded: bool,
    directory: PathBuf,
    referer: Option<String>,
    post_process: Option<PostProcessAction>,
    advanced: bool,
    submitting: bool,
    error: Option<String>,
    created_task: Option<Uuid>,
    media_probe: Option<rdm_core::engine::MediaProbe>,
    probing_media: bool,
    selected_format: Option<usize>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

fn validate_url(text: &str) -> Result<&str, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("validation.url_required");
    }
    if text
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err("validation.single_url");
    }
    let url = gpui::http_client::Url::parse(text).map_err(|_| "validation.url_invalid")?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("validation.url_scheme");
    }
    Ok(text)
}

fn validate_file_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Ok(());
    }
    if name.trim().is_empty()
        || name.encode_utf16().count() > 255
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|character| character.is_control() || r#"<>:"/\|?*"#.contains(character))
    {
        return Err("validation.file_name");
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if reserved {
        return Err("validation.reserved_name");
    }
    Ok(())
}

fn validate_connections(text: &str) -> Result<usize, &'static str> {
    text.trim()
        .parse::<usize>()
        .ok()
        .filter(|value| (1..=32).contains(value))
        .ok_or("validation.connections")
}

fn parse_network_options(
    speed: &str,
    checksum: &str,
    headers: &str,
    cookies: &str,
) -> Result<rdm_core::engine::TaskOptions, &'static str> {
    let max_speed_bytes_per_sec = if speed.trim().is_empty() {
        None
    } else {
        Some(
            speed
                .trim()
                .parse::<u64>()
                .ok()
                .and_then(|value| value.checked_mul(1024))
                .ok_or("new_download.invalid_speed")?,
        )
    };
    let checksum = if checksum.trim().is_empty() {
        None
    } else {
        Some(
            rdm_core::task::ExpectedChecksum::parse(checksum)
                .map_err(|_| "new_download.invalid_checksum")?,
        )
    };
    let mut parsed_headers = Vec::new();
    for line in headers.lines().filter(|line| !line.trim().is_empty()) {
        let (name, value) = line.split_once(':').ok_or("new_download.invalid_headers")?;
        let name = name.trim();
        let value = value.trim();
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
            || value
                .bytes()
                .any(|byte| byte < 32 && byte != b'\t' || byte == 127)
        {
            return Err("new_download.invalid_headers");
        }
        parsed_headers.push((name.to_owned(), value.to_owned()));
    }
    if cookies.bytes().any(|byte| byte < 32 || byte == 127) {
        return Err("new_download.invalid_cookies");
    }
    Ok(rdm_core::engine::TaskOptions {
        max_speed_bytes_per_sec,
        checksum,
        headers: parsed_headers,
        cookies: (!cookies.trim().is_empty()).then(|| cookies.trim().to_owned()),
        ..Default::default()
    })
}

impl DownloadForm {
    fn new(
        item: Option<InterceptedDownload>,
        morph: MorphHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = cx.core().config().config();
        let initial_category = item
            .as_ref()
            .and_then(|item| item.category_id.clone())
            .or_else(|| {
                let candidate = item
                    .as_ref()
                    .map(|item| item.file_name.as_str())
                    .unwrap_or_default();
                config
                    .categories
                    .match_filename(candidate)
                    .map(|cat| cat.id.clone())
            });
        let initial_directory = item
            .as_ref()
            .map(|item| item.download_dir.clone())
            .or_else(|| {
                initial_category
                    .as_deref()
                    .and_then(|id| config.categories.find(id))
                    .map(|cat| cat.directory.clone())
            })
            .unwrap_or_else(|| config.download_dir.clone());
        let mut category_options = vec![SelectOption::new(
            "__none__",
            cx.lang().get("categories.uncategorized"),
        )];
        for cat in &config.categories.items {
            category_options.push(SelectOption::new(cat.id.clone(), cat.name.clone()));
        }
        let selected_value = initial_category
            .clone()
            .unwrap_or_else(|| "__none__".into());
        let weak_cat = cx.weak_entity();
        let default_dir_for_cat = config.download_dir.clone();
        let category_select = cx.new(|cx| {
            Select::new("new-download-category-select", category_options, cx)
                .selected(selected_value)
                .min_menu_width(170.0)
                .on_change(move |value, _, cx| {
                    let next = if value.as_ref() == "__none__" {
                        None
                    } else {
                        Some(value.to_string())
                    };
                    let fallback = default_dir_for_cat.clone();
                    let _ = weak_cat.update(cx, |this, cx| {
                        this.manual_category = true;
                        this.selected_category = next.clone();
                        if !this.manual_directory {
                            let cfg = cx.core().config().config();
                            this.directory = next
                                .as_deref()
                                .and_then(|id| cfg.categories.find(id))
                                .map(|cat| cat.directory.clone())
                                .unwrap_or(fallback);
                        }
                        cx.notify();
                    });
                })
        });
        let url = cx.new(|cx| {
            let mut input = TextareaState::new(window, cx)
                .placeholder(cx.lang().get("new_download.url_placeholder"));
            if let Some(item) = &item {
                input.set_value(item.url.clone(), window, cx);
            }
            input.focus(window, cx);
            input
        });
        let file_name = cx.new(|cx| {
            let mut input = InputState::new(window, cx)
                .placeholder(cx.lang().get("new_download.automatic_name"));
            if let Some(item) = &item {
                input.set_value(item.file_name.clone(), window, cx);
            }
            input
        });
        let connections = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_value(
                item.as_ref()
                    .map_or(config.default_connections, |item| item.connections)
                    .to_string(),
                window,
                cx,
            );
            input
        });
        let speed_limit = cx.new(|cx| InputState::new(window, cx));
        let checksum = cx.new(|cx| InputState::new(window, cx));
        let headers = cx.new(|cx| TextareaState::new(window, cx));
        let cookies = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            if let Some(cookies) = item.as_ref().and_then(|item| item.cookies.as_deref()) {
                input.set_value(cookies.to_string(), window, cx);
            }
            input
        });
        let mut subscriptions = vec![
            cx.observe_global_in::<Lang>(window, |this, window, cx| {
                let url = cx.lang().get("new_download.url_placeholder");
                let name = cx.lang().get("new_download.automatic_name");
                this.url
                    .update(cx, |input, cx| input.set_placeholder(url, window, cx));
                this.file_name
                    .update(cx, |input, cx| input.set_placeholder(name, window, cx));
            }),
            cx.subscribe(&url, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.error = None;
                    this.auto_select_category(cx);
                    cx.notify();
                }
            }),
            cx.subscribe(&file_name, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.error = None;
                    this.auto_select_category(cx);
                    cx.notify();
                }
            }),
            cx.subscribe(&connections, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.error = None;
                    cx.notify();
                }
            }),
        ];
        for input in [&speed_limit, &checksum, &cookies] {
            subscriptions.push(cx.subscribe(input, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.error = None;
                    cx.notify();
                }
            }));
        }
        subscriptions.push(cx.subscribe(&headers, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.error = None;
                cx.notify();
            }
        }));
        Self {
            morph,
            speed_limit,
            checksum,
            headers,
            cookies,
            category_select,
            selected_category: initial_category.clone(),
            manual_category: item.as_ref().and_then(|i| i.category_id.as_ref()).is_some(),
            manual_directory: false,
            network_expanded: false,
            url,
            file_name,
            connections,
            directory: initial_directory,
            referer: item.as_ref().and_then(|item| item.referer.clone()),
            post_process: item.and_then(|item| item.post_process),
            advanced: false,
            submitting: false,
            error: None,
            created_task: None,
            media_probe: None,
            probing_media: false,
            selected_format: None,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.submitting {
            return;
        }
        self.morph.close(cx);
    }

    fn probe_media(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.probing_media || self.submitting {
            return;
        }
        let url_text = self.url.read(cx).value().to_string();
        let Ok(url) = validate_url(&url_text) else {
            return;
        };
        let url = url.to_owned();
        let engine = std::sync::Arc::clone(cx.engine());
        let handle = cx.tasks_model().read(cx).tokio_handle().clone();
        self.probing_media = true;
        self.error = None;
        self.media_probe = None;
        self.selected_format = None;
        cx.notify();
        cx.spawn_in(window, async move |entity, cx| {
            let result = handle
                .spawn(async move { engine.probe_media(&url).await })
                .await
                .map_err(|error| error.to_string())
                .and_then(|res| res);
            let _ = entity.update(cx, |this, cx| {
                this.probing_media = false;
                match result {
                    Ok(probe) => this.media_probe = Some(probe),
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_media_format(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(format) = self
            .media_probe
            .as_ref()
            .and_then(|probe| probe.formats.get(index))
            .cloned()
        else {
            return;
        };
        self.selected_format = Some(index);
        self.url.update(cx, |input, cx| {
            input.set_value(format.url.clone(), window, cx)
        });
        self.file_name.update(cx, |input, cx| {
            input.set_value(format.filename.clone(), window, cx)
        });
        if !format.headers.is_empty() {
            let header_lines = format
                .headers
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join("\n");
            self.headers
                .update(cx, |input, cx| input.set_value(header_lines, window, cx));
        }
        self.post_process = match (format.audio_url, format.mp3_bitrate) {
            (Some(audio_url), _) if format.audio_size > 0 => {
                Some(PostProcessAction::MuxVideoAudio {
                    video_size: format.video_size,
                    audio_url,
                    audio_size: format.audio_size,
                })
            }
            (_, Some(bitrate_kbps)) => Some(PostProcessAction::ConvertMp3 { bitrate_kbps }),
            _ => None,
        };
        cx.notify();
    }

    fn auto_select_category(&mut self, cx: &mut Context<Self>) {
        if self.manual_category {
            return;
        }
        let name = self.file_name.read(cx).value().to_string();
        let candidate = if !name.trim().is_empty() {
            name
        } else {
            let url = self.url.read(cx).value().to_string();
            url.split(['?', '#'])
                .next()
                .and_then(|base| base.rsplit('/').next())
                .unwrap_or_default()
                .to_string()
        };
        let cfg = cx.core().config().config();
        let matched = cfg.categories.match_filename(&candidate).cloned();
        let next_id = matched.as_ref().map(|cat| cat.id.clone());
        if self.selected_category != next_id {
            self.selected_category = next_id.clone();
            let select_value = SharedString::from(next_id.unwrap_or_else(|| "__none__".into()));
            self.category_select
                .update(cx, |sel, cx| sel.set_selected(Some(select_value), cx));
            if !self.manual_directory {
                self.directory = matched.map(|cat| cat.directory).unwrap_or(cfg.download_dir);
            }
        }
    }

    fn choose_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.submitting || self.created_task.is_some() {
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(cx.lang().get("new_download.select_directory")),
        });
        cx.spawn_in(window, async move |entity, cx| {
            if let Ok(Ok(Some(paths))) = prompt.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = entity.update(cx, |this, cx| {
                    if !this.submitting && this.created_task.is_none() {
                        this.directory = path;
                        this.manual_directory = true;
                        this.error = None;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.submitting {
            return;
        }
        let url_text = self.url.read(cx).value().to_string();
        let name = self.file_name.read(cx).value().to_string();
        let connections_text = self.connections.read(cx).value().to_string();
        let (Ok(url), Ok(()), Ok(connections)) = (
            validate_url(&url_text),
            validate_file_name(&name),
            validate_connections(&connections_text),
        ) else {
            return;
        };
        if self.directory.as_os_str().is_empty() {
            return;
        }
        let Ok(network_options) = parse_network_options(
            &self.speed_limit.read(cx).value(),
            &self.checksum.read(cx).value(),
            &self.headers.read(cx).value(),
            &self.cookies.read(cx).value(),
        ) else {
            return;
        };
        self.submitting = true;
        self.error = None;
        self.morph.set_dismissible(false, cx);
        let request = DownloadRequest {
            url: url.to_owned(),
            output_path: Some(if name.is_empty() {
                self.directory.clone()
            } else {
                self.directory.join(name)
            }),
            directory: Some(self.directory.clone()),
            connections: Some(connections),
            referer: self.referer.clone(),
            category_id: self.selected_category.clone(),
            post_process: self.post_process.clone(),
            retry_task: self.created_task,
            network_options,
        };
        let task = cx
            .tasks_model()
            .clone()
            .update(cx, |model, cx| model.start_configured_download(request, cx));
        cx.notify();
        cx.spawn_in(window, async move |entity, cx| {
            let result = task.await;
            let _ = entity.update_in(cx, |this, _window, cx| {
                this.submitting = false;
                this.created_task = result.task_id;
                this.error = result.error;
                if this.error.is_none() {
                    this.morph.close_fade(cx);
                } else {
                    this.morph.set_dismissible(true, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

pub struct NewDownloadModal;

impl NewDownloadModal {
    pub fn create_morph(cx: &mut App) -> Entity<Morph> {
        let morph = cx.new(|_| {
            Morph::new("new-download-morph")
                .from(|_, _window, cx| {
                    IconButton::new("btn-new-download", "icons/plus.svg")
                        .rounded(px(24.0))
                        .tooltip(cx.lang().get("titlebar.new_download"))
                        .shortcut("Ctrl+N")
                        .on_click(|_, window, cx| NewDownloadModal::open(None, window, cx))
                        .into_any_element()
                })
                .from_surface(|cx| MorphSurface::circle(cx.theme().bg_hover(), 30.0))
                .to(|handle, window, cx| {
                    let item = cx
                        .try_global::<NewDownloadModalState>()
                        .and_then(|state| state.active_item.clone());
                    if cx.has_global::<NewDownloadModalState>() {
                        cx.update_global::<NewDownloadModalState, _>(|state, _| {
                            state.active_item = None;
                        });
                    }
                    let form = cx.new(|cx| DownloadForm::new(item, handle, window, cx));
                    if cx.has_global::<NewDownloadModalState>() {
                        cx.update_global::<NewDownloadModalState, _>(|state, _| {
                            state.active_form = Some(form.downgrade());
                        });
                    }
                    form.into()
                })
                .to_surface(MorphSurface::rdm_modal)
                .placement(MorphPlacement::Center)
                .on_close(Self::on_morph_closed)
        });
        if cx.try_global::<NewDownloadModalState>().is_none() {
            cx.set_global(NewDownloadModalState::default());
        }
        cx.update_global::<NewDownloadModalState, _>(|state, _| {
            state.morph = Some(morph.downgrade());
        });
        morph
    }

    fn on_morph_closed(window: &mut Window, cx: &mut App) {
        if !cx.has_global::<NewDownloadModalState>() {
            return;
        }
        let next = cx.update_global::<NewDownloadModalState, _>(|state, _| {
            state.active_form = None;
            state.active_item = None;
            state.pending.pop_front()
        });
        if let Some(item) = next {
            Self::open(Some(item), window, cx);
        }
    }

    pub fn open(item: Option<InterceptedDownload>, window: &mut Window, cx: &mut App) {
        if cx.try_global::<NewDownloadModalState>().is_none() {
            cx.set_global(NewDownloadModalState::default());
        }
        let (morph, active_form) = {
            let state = cx.global::<NewDownloadModalState>();
            (
                state.morph.as_ref().and_then(WeakEntity::upgrade),
                state.active_form.as_ref().and_then(WeakEntity::upgrade),
            )
        };
        let Some(morph) = morph else {
            return;
        };
        if morph.read(cx).is_open() {
            if let Some(item) = item {
                cx.update_global::<NewDownloadModalState, _>(|state, _| {
                    state.pending.push_back(item);
                });
            } else if let Some(form) = active_form {
                let input = form.read(cx).url.clone();
                input.update(cx, |input, cx| input.focus(window, cx));
            }
            return;
        }
        cx.update_global::<NewDownloadModalState, _>(|state, _| {
            state.active_item = item;
        });
        morph.update(cx, |m, cx| m.open(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::{validate_connections, validate_file_name, validate_url};

    #[test]
    fn parses_advanced_options_and_rejects_invalid_values() {
        let options = super::parse_network_options(
            "128",
            "d41d8cd98f00b204e9800998ecf8427e",
            "Authorization: Bearer token\nX-Test: a:b",
            "session=abc",
        );
        assert!(options.is_ok());
        if let Ok(options) = options {
            assert_eq!(options.max_speed_bytes_per_sec, Some(131072));
            assert_eq!(options.headers.len(), 2);
            assert_eq!(options.cookies.as_deref(), Some("session=abc"));
            assert!(options.checksum.is_some());
        }
        assert!(super::parse_network_options("", "", "", "").is_ok());
        assert!(super::parse_network_options("0", "", "", "").is_ok());
        for speed in ["-1", "1.5", "18446744073709551615"] {
            assert!(super::parse_network_options(speed, "", "", "").is_err());
        }
        assert!(super::parse_network_options("", "bad", "", "").is_err());
        assert!(super::parse_network_options("", "", "Bad header: x", "").is_err());
        assert!(super::parse_network_options("", "", "", "a=b\r\nx=y").is_err());
    }

    #[test]
    fn accepts_one_http_url_and_preserves_encoded_path() {
        let url = "https://example.com/a%20b.zip?token=a%2Bb";
        assert_eq!(validate_url(&format!(" \n{url}\r\n")), Ok(url));
        for invalid in [
            "",
            "https://",
            "magnet:?xt=urn:btih:abc",
            "file:///C:/test",
            "https://a.test\nhttps://b.test",
            "https://a.test/a b",
            "https://a.test/\0b",
        ] {
            assert!(validate_url(invalid).is_err(), "{invalid:?}");
        }
    }

    #[test]
    fn rejects_paths_reserved_windows_names_and_invalid_file_names() {
        for invalid in [
            "../file",
            "..\\file",
            "C:\\file",
            "NUL.txt",
            "COM1.zip",
            "lpt²",
            "CON .txt",
            "file:stream",
            "file.",
            "file ",
            "\0",
            " ",
        ] {
            assert!(validate_file_name(invalid).is_err(), "{invalid:?}");
        }
        assert!(validate_file_name(&"a".repeat(256)).is_err());
        for valid in ["", "archivo.zip", "vídeo final.mp4", ".env", "COM10.txt"] {
            assert!(validate_file_name(valid).is_ok(), "{valid}");
        }
    }

    #[test]
    fn validates_connection_limits_before_submission() {
        assert_eq!(validate_connections(" 1 "), Ok(1));
        assert_eq!(validate_connections("32"), Ok(32));
        for invalid in ["", "0", "33", "-1", "1.5", "abc"] {
            assert!(validate_connections(invalid).is_err());
        }
    }
}
