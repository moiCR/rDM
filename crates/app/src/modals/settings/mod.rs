mod advanced;
mod appearance;
mod categories;
mod downloads;
mod scheduler;

#[cfg(target_os = "linux")]
use crate::linux_desktop as desktop;
#[cfg(windows)]
use crate::windows_desktop as desktop;
use std::path::PathBuf;

use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::base::{Scrollbar, ScrollbarMode};
use rdm_config::{CategoriesConfig, DownloadCategory, QueueCompletionAction};

use crate::{
    components::{
        Button, ButtonVariants, IconButton, Input, InputState, OptionPill, Select, SelectOption,
        morph_component::{Morph, MorphHandle, MorphPlacement, MorphSurface},
    },
    lang::{ActiveLang, Lang},
    layout::NavigationStyle,
    state::CoreContext,
    theme::{ActiveTheme, PrimaryColors},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    Downloads,
    Categories,
    Scheduler,
    Appearance,
    Advanced,
}

#[derive(Default, Clone)]
pub struct SettingsModalState {
    pub open: bool,
    pub tab: SettingsTab,
    pub morph: Option<WeakEntity<Morph>>,
}

impl Global for SettingsModalState {}

#[cfg(any(windows, target_os = "linux"))]
pub(super) struct DesktopPreferences(pub(super) Entity<DesktopPreferencesState>);

#[cfg(any(windows, target_os = "linux"))]
impl Global for DesktopPreferences {}

#[cfg(any(windows, target_os = "linux"))]
pub(super) struct DesktopPreferencesState {
    pub(super) startup: Preference,
    pub(super) close_to_tray: Preference,
}

#[cfg(any(windows, target_os = "linux"))]
pub(super) struct Preference {
    pub(super) value: Option<bool>,
    pub(super) pending: bool,
    pub(super) error: Option<String>,
}

#[cfg(any(windows, target_os = "linux"))]
impl Preference {
    fn new(value: Option<bool>) -> Self {
        Self {
            value,
            pending: false,
            error: None,
        }
    }
}

#[cfg(any(windows, target_os = "linux"))]
#[derive(Clone, Copy)]
pub(super) enum DesktopPreference {
    Startup,
    CloseToTray,
}

#[cfg(any(windows, target_os = "linux"))]
impl DesktopPreference {
    fn select(self, state: &mut DesktopPreferencesState) -> &mut Preference {
        match self {
            Self::Startup => &mut state.startup,
            Self::CloseToTray => &mut state.close_to_tray,
        }
    }

    pub(super) fn change(self, cx: &mut App) {
        let preferences = cx.global::<DesktopPreferences>().0.clone();
        let Some(previous) = preferences.update(cx, |state, cx| {
            let preference = self.select(state);
            if preference.pending {
                return None;
            }
            preference.pending = true;
            preference.error = None;
            cx.refresh_windows();
            Some(preference.value)
        }) else {
            return;
        };
        let config = cx.core().config().clone();
        let work = cx
            .tasks_model()
            .read(cx)
            .tokio_handle()
            .spawn_blocking(move || match self {
                Self::Startup => match previous {
                    Some(value) => desktop::set_startup_registered(!value)
                        .map(|()| !value)
                        .map_err(|error| error.to_string()),
                    None => desktop::startup_registered().map_err(|error| error.to_string()),
                },
                Self::CloseToTray => {
                    let current = previous.unwrap_or(true);
                    if let Err(error) = config.update_ui_config(|ui| ui.close_to_tray = !current) {
                        config.update_ui_config_in_memory(|ui| ui.close_to_tray = current);
                        return Err(error.to_string());
                    }
                    Ok(!current)
                }
            });
        cx.spawn(async move |cx| {
            let result = work
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            preferences.update(cx, |state, cx| {
                let preference = self.select(state);
                preference.pending = false;
                match result {
                    Ok(value) => preference.value = Some(value),
                    Err(error) => preference.error = Some(error),
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }
}

#[derive(Clone, Copy)]
pub(super) struct StepperConfig {
    pub(super) dec_id: &'static str,
    pub(super) input_id: &'static str,
    pub(super) inc_id: &'static str,
    pub(super) input_width: Pixels,
    pub(super) suffix: Option<&'static str>,
}

#[derive(Clone, Copy)]
pub(super) struct ModalPalette {
    pub(super) surface: Rgba,
    pub(super) card_surface: Rgba,
    pub(super) surface_hover: Rgba,
    pub(super) border: Rgba,
    pub(super) text_color: Rgba,
    pub(super) text_muted: Rgba,
    pub(super) accent: Rgba,
    pub(super) primary: PrimaryColors,
}

pub struct SettingsInputs {
    pub speed: Entity<InputState>,
    pub connections: Entity<InputState>,
    pub max_concurrent: Entity<InputState>,
    pub download_dir: Entity<InputState>,
    pub user_agent: Entity<InputState>,
    _subs: Vec<Subscription>,
}

#[derive(Clone)]
pub struct SettingsFormState {
    pub language_pending: bool,
    pub language_error: Option<String>,
    pub theme: String,
    pub accent_color: String,
}

impl SettingsFormState {
    pub fn from_ui_config(ui_config: &rdm_config::UIConfig) -> Self {
        Self {
            language_pending: false,
            language_error: None,
            theme: ui_config.theme.clone(),
            accent_color: ui_config.accent_override().unwrap_or_default().to_owned(),
        }
    }
}

pub struct SettingsModal;

impl SettingsModal {
    pub fn create_morph(cx: &mut App) -> Entity<Morph> {
        let morph = cx.new(|_| {
            Morph::new("settings-modal-morph")
                .to(|handle, window, cx| {
                    cx.new(|cx| SettingsModalView::new(handle, window, cx))
                        .into()
                })
                .to_surface(MorphSurface::rdm_modal)
                .placement(MorphPlacement::Center)
                .on_close(|_, cx| {
                    if cx.has_global::<SettingsModalState>() {
                        cx.update_global::<SettingsModalState, _>(|state, _| {
                            state.open = false;
                        });
                    }
                })
        });
        cx.set_global(SettingsModalState {
            open: false,
            tab: SettingsTab::default(),
            morph: Some(morph.downgrade()),
        });
        morph
    }

    pub fn open(tab: SettingsTab, window: &mut Window, cx: &mut App) {
        Self::open_from(tab, None, None, window, cx);
    }

    pub fn open_from(
        tab: SettingsTab,
        origin: Option<Bounds<Pixels>>,
        from_surface: Option<MorphSurface>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !cx.has_global::<SettingsModalState>() {
            return;
        }
        let morph = cx.update_global::<SettingsModalState, _>(|state, _| {
            state.open = true;
            state.tab = tab;
            state.morph.as_ref().and_then(WeakEntity::upgrade)
        });
        if let Some(morph) = morph {
            morph.update(cx, |m, cx| m.open_from(origin, from_surface, window, cx));
        }
        window.refresh();
    }

    pub fn is_open(cx: &App) -> bool {
        cx.try_global::<SettingsModalState>()
            .is_some_and(|state| state.open)
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn initialize_desktop_preferences(close_to_tray: bool, cx: &mut App) {
        let preferences = cx.new(|_| DesktopPreferencesState {
            startup: Preference::new(None),
            close_to_tray: Preference::new(Some(close_to_tray)),
        });
        cx.set_global(DesktopPreferences(preferences));
        DesktopPreference::Startup.change(cx);
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn close_to_tray(cx: &App) -> bool {
        cx.global::<DesktopPreferences>()
            .0
            .read(cx)
            .close_to_tray
            .value
            .unwrap_or(true)
    }

    pub(super) fn render_header(
        tab: SettingsTab,
        palette: ModalPalette,
        morph: MorphHandle,
        cx: &App,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .p_1()
                    .rounded(px(24.0))
                    .bg(palette.card_surface)
                    .border_1()
                    .border_color(palette.border)
                    .children(
                        [
                            (SettingsTab::Downloads, "settings.downloads"),
                            (SettingsTab::Categories, "settings.categories"),
                            (SettingsTab::Scheduler, "settings.scheduler"),
                            (SettingsTab::Appearance, "settings.appearance"),
                            (SettingsTab::Advanced, "settings.advanced"),
                        ]
                        .map(|(section, label)| {
                            let selected = section == tab;
                            div()
                                .id(("settings-tab", section as usize))
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(px(28.0))
                                .px_3()
                                .rounded(px(20.0))
                                .text_xs()
                                .font_weight(if selected {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if selected {
                                    palette.text_color
                                } else {
                                    palette.text_muted
                                })
                                .when(selected, |el| el.bg(palette.surface_hover))
                                .cursor_pointer()
                                .when(!selected, |el| {
                                    el.hover(move |s| s.text_color(palette.text_color))
                                })
                                .on_click(move |_, window, cx| {
                                    if !selected {
                                        if cx.has_global::<SettingsModalState>() {
                                            cx.update_global::<SettingsModalState, _>(
                                                |state, _| {
                                                    state.tab = section;
                                                },
                                            );
                                        }
                                        window.refresh();
                                    }
                                })
                                .child(cx.lang().get(label))
                        }),
                    ),
            )
            .child(
                div().flex_none().child(
                    IconButton::new("btn-close-settings", "icons/x.svg")
                        .size(px(32.0))
                        .rounded(px(24.0))
                        .color(palette.text_muted)
                        .hover_bg(palette.surface_hover)
                        .tooltip(cx.lang().get("common.close"))
                        .on_click(move |_, _, cx| morph.close(cx)),
                ),
            )
    }

    pub(super) fn card(palette: ModalPalette) -> Div {
        div()
            .flex()
            .flex_col()
            .rounded(px(24.0))
            .bg(palette.card_surface)
            .border_1()
            .border_color(palette.border)
            .px_4()
            .py_1()
    }

    pub(super) fn divider(palette: ModalPalette) -> Div {
        div().h(px(1.0)).w_full().bg(palette.border).opacity(0.6)
    }

    pub(super) fn row_label(title: SharedString, hint: SharedString, palette: ModalPalette) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_0p5()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.text_color)
                    .child(title),
            )
            .child(div().text_xs().text_color(palette.text_muted).child(hint))
    }

    pub(super) fn stepper(
        config: StepperConfig,
        state: &Entity<InputState>,
        palette: ModalPalette,
        on_dec: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_inc: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Div {
        div()
            .flex()
            .items_center()
            .flex_none()
            .gap_1()
            .h(px(32.0))
            .px_1()
            .rounded(px(24.0))
            .bg(palette.surface)
            .border_1()
            .border_color(palette.border)
            .child(
                IconButton::new(config.dec_id, "icons/minus.svg")
                    .size(px(24.0))
                    .icon_size(px(12.0))
                    .rounded(px(20.0))
                    .color(palette.text_muted)
                    .hover_bg(palette.surface_hover)
                    .on_click(on_dec),
            )
            .child(
                div().w(config.input_width).child(
                    Input::new(state)
                        .id(config.input_id)
                        .appearance(false)
                        .text_size(px(13.0))
                        .text_color(palette.text_color)
                        .text_align(TextAlign::Center)
                        .h(px(24.0))
                        .w_full(),
                ),
            )
            .children(config.suffix.map(|unit| {
                div()
                    .text_xs()
                    .text_color(palette.text_muted)
                    .pr_1()
                    .child(unit)
            }))
            .child(
                IconButton::new(config.inc_id, "icons/plus.svg")
                    .size(px(24.0))
                    .icon_size(px(12.0))
                    .rounded(px(20.0))
                    .color(palette.text_muted)
                    .hover_bg(palette.surface_hover)
                    .on_click(on_inc),
            )
    }

    pub(super) fn segmented_track(palette: ModalPalette) -> Div {
        div()
            .flex()
            .items_center()
            .gap_0p5()
            .p_0p5()
            .rounded(px(24.0))
            .bg(palette.surface)
            .border_1()
            .border_color(palette.border)
    }

    pub(super) fn action_button(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        primary: bool,
    ) -> Button {
        let button = Button::new(id).label(label).rounded(px(24.0)).h(px(30.0));
        if primary { button.primary() } else { button }
    }
}

pub(super) struct CategoryEditorState {
    pub(super) active: bool,
    pub(super) editing_id: Option<String>,
    pub(super) name_input: Entity<InputState>,
    pub(super) extensions_input: Entity<InputState>,
    pub(super) directory: PathBuf,
    pub(super) error: Option<SharedString>,
}

pub(super) struct SchedulerWidgets {
    pub(super) start_input: Entity<InputState>,
    pub(super) stop_input: Entity<InputState>,
    pub(super) speed_input: Entity<InputState>,
    pub(super) day_pills: Vec<Entity<OptionPill>>,
    pub(super) action_select: Entity<Select>,
    _subs: Vec<Subscription>,
}

pub(super) struct SettingsModalView {
    morph: MorphHandle,
    form_state: Entity<SettingsFormState>,
    language_select: Entity<Select>,
    pub(super) category_editor: CategoryEditorState,
    pub(super) scheduler_widgets: SchedulerWidgets,
    _lang_sub: Subscription,
}

impl SettingsModalView {
    fn new(morph: MorphHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let core = cx.core().clone();
        let config_manager = core.config().clone();
        let current_ui_cfg = config_manager.ui_config();
        let current_cfg = config_manager.config();

        let form_state = cx.new(|_| SettingsFormState::from_ui_config(&current_ui_cfg));
        let options: Vec<SelectOption> = cx
            .lang()
            .languages()
            .map(|(code, name)| SelectOption::new(code.to_owned(), name.to_owned()))
            .collect();
        let selected_lang = cx.lang().code().to_owned();
        let form_for_lang = form_state.clone();
        let config_for_lang = config_manager.clone();
        let language_select = cx.new(|cx| {
            Select::new("settings-language-select", options, cx)
                .selected(selected_lang)
                .min_menu_width(140.0)
                .on_change(move |value, _window, cx| {
                    SettingsModal::change_language(
                        value.as_ref(),
                        form_for_lang.clone(),
                        config_for_lang.clone(),
                        cx,
                    );
                })
        });
        let select_for_lang = language_select.clone();
        let _lang_sub = cx.observe_global::<Lang>(move |_, cx| {
            let code = SharedString::from(cx.lang().code().to_owned());
            let opts: Vec<SelectOption> = cx
                .lang()
                .languages()
                .map(|(code, name)| SelectOption::new(code.to_owned(), name.to_owned()))
                .collect();
            select_for_lang.update(cx, |sel, cx| {
                sel.set_options(opts, cx);
                sel.set_selected(Some(code), cx);
            });
            cx.notify();
        });

        let name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(cx.lang().get("categories.name_placeholder"))
        });
        let extensions_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(cx.lang().get("categories.extensions_placeholder"))
        });
        let category_editor = CategoryEditorState {
            active: false,
            editing_id: None,
            name_input,
            extensions_input,
            directory: current_cfg.download_dir.clone(),
            error: None,
        };

        let scheduler_widgets =
            scheduler::build_widgets(&current_cfg.scheduler, &config_manager, &core, window, cx);

        Self {
            morph,
            form_state,
            language_select,
            category_editor,
            scheduler_widgets,
            _lang_sub,
        }
    }

    pub(super) fn begin_create_category(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let default_dir = cx.core().config().config().download_dir;
        self.category_editor.active = true;
        self.category_editor.editing_id = None;
        self.category_editor.directory = default_dir;
        self.category_editor.error = None;
        self.category_editor.name_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.category_editor
            .extensions_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    pub(super) fn begin_edit_category(
        &mut self,
        category: DownloadCategory,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.category_editor.active = true;
        self.category_editor.editing_id = Some(category.id);
        self.category_editor.directory = category.directory;
        self.category_editor.error = None;
        let name = category.name;
        let exts = category.extensions.join(", ");
        self.category_editor.name_input.update(cx, |input, cx| {
            input.set_value(name, window, cx);
            input.focus(window, cx);
        });
        self.category_editor
            .extensions_input
            .update(cx, |input, cx| input.set_value(exts, window, cx));
        cx.notify();
    }

    pub(super) fn cancel_category_edit(&mut self, cx: &mut Context<Self>) {
        self.category_editor.active = false;
        self.category_editor.editing_id = None;
        self.category_editor.error = None;
        cx.notify();
    }

    pub(super) fn browse_category_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                    this.category_editor.directory = path;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn save_category(&mut self, cx: &mut Context<Self>) {
        let name = self
            .category_editor
            .name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if name.is_empty() {
            self.category_editor.error = Some(cx.lang().get("categories.name_required"));
            cx.notify();
            return;
        }
        let raw_exts = self
            .category_editor
            .extensions_input
            .read(cx)
            .value()
            .to_string();
        let extensions = CategoriesConfig::normalize_extensions(&raw_exts);
        let directory = self.category_editor.directory.clone();
        let editing_id = self.category_editor.editing_id.clone();

        let _ = cx.core().config().update_config(|cfg| {
            if let Some(id) = editing_id {
                if let Some(existing) = cfg.categories.items.iter_mut().find(|c| c.id == id) {
                    existing.name = name;
                    existing.extensions = extensions;
                    existing.directory = directory;
                }
            } else {
                let id = format!("custom-{}", uuid::Uuid::new_v4().simple());
                cfg.categories.items.push(DownloadCategory {
                    id,
                    name,
                    enabled: true,
                    directory,
                    extensions,
                    builtin: false,
                });
            }
        });
        self.category_editor.active = false;
        self.category_editor.editing_id = None;
        self.category_editor.error = None;
        cx.notify();
    }
}

impl Render for SettingsModalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let modal_state = cx
            .try_global::<SettingsModalState>()
            .cloned()
            .unwrap_or_default();

        let core = cx.core().clone();
        let config_manager = core.config().clone();
        let current_cfg = config_manager.config();
        let current_ui_cfg = config_manager.ui_config();

        let form_state = self.form_state.clone();
        let form = form_state.read(cx).clone();

        let cfg_for_inputs = config_manager.clone();
        let core_for_inputs = core.clone();
        let inputs_state = window.use_keyed_state("settings-inputs-state", cx, |window, cx| {
            let speed = cx.new(|cx| {
                let mb = if current_cfg.max_speed_bytes_per_sec > 0 {
                    format!(
                        "{:.1}",
                        current_cfg.max_speed_bytes_per_sec as f64 / 1048576.0
                    )
                } else {
                    "0".to_string()
                };
                let mut s = InputState::new(window, cx)
                    .placeholder("0")
                    .validate(|text, _| {
                        text.is_empty()
                            || text.parse::<f64>().is_ok()
                            || (text.ends_with('.')
                                && text[..text.len() - 1].parse::<f64>().is_ok())
                    });
                s.set_value(mb, window, cx);
                s
            });

            let connections = cx.new(|cx| {
                let mut s = InputState::new(window, cx)
                    .placeholder("8")
                    .validate(|text, _| {
                        text.is_empty()
                            || (text.chars().all(|c| c.is_ascii_digit())
                                && text.parse::<usize>().map(|v| v <= 32).unwrap_or(false))
                    });
                s.set_value(current_cfg.default_connections.to_string(), window, cx);
                s
            });

            let max_concurrent = cx.new(|cx| {
                let mut s = InputState::new(window, cx)
                    .placeholder("3")
                    .validate(|text, _| {
                        text.is_empty()
                            || (text.chars().all(|c| c.is_ascii_digit())
                                && text.parse::<usize>().map(|v| v <= 16).unwrap_or(false))
                    });
                s.set_value(current_cfg.max_concurrent_downloads.to_string(), window, cx);
                s
            });

            let download_dir = cx.new(|cx| {
                let mut s = InputState::new(window, cx)
                    .placeholder(cx.lang().get("settings.directory_placeholder"));
                s.set_value(
                    current_cfg.download_dir.to_string_lossy().to_string(),
                    window,
                    cx,
                );
                s
            });

            let user_agent = cx.new(|cx| {
                let mut s = InputState::new(window, cx)
                    .placeholder(cx.lang().get("settings.user_agent_placeholder"));
                s.set_value(current_cfg.user_agent.clone(), window, cx);
                s
            });

            let mut subs = Vec::new();

            let c1 = cfg_for_inputs.clone();
            subs.push(window.observe(&speed, cx, move |entity, _, cx| {
                let text = entity.read(cx).text().to_string();
                if let Ok(mb) = text.trim().parse::<f64>() {
                    let bytes = (mb * 1024.0 * 1024.0) as u64;
                    let _ = c1.update_config(|c| c.max_speed_bytes_per_sec = bytes);
                }
            }));

            let c2 = cfg_for_inputs.clone();
            subs.push(window.observe(&connections, cx, move |entity, _, cx| {
                let text = entity.read(cx).text().to_string();
                if let Ok(val) = text.trim().parse::<usize>() {
                    let _ = c2.update_config(|c| c.default_connections = val.clamp(1, 32));
                }
            }));

            let c_concurrent = cfg_for_inputs.clone();
            let core_queue = core_for_inputs.clone();
            subs.push(window.observe(&max_concurrent, cx, move |entity, _, cx| {
                let text = entity.read(cx).text().to_string();
                if let Ok(val) = text.trim().parse::<usize>() {
                    let _ = c_concurrent
                        .update_config(|c| c.max_concurrent_downloads = val.clamp(1, 16));
                    let engine = core_queue.engine().clone();
                    cx.tasks_model().read(cx).tokio_handle().spawn(async move {
                        engine.process_queue().await;
                    });
                }
            }));

            let c3 = cfg_for_inputs.clone();
            subs.push(window.observe(&download_dir, cx, move |entity, _, cx| {
                let text = entity.read(cx).text().to_string();
                let p = PathBuf::from(text.trim());
                if !p.as_os_str().is_empty() {
                    let _ = c3.update_config(|c| c.download_dir = p);
                }
            }));

            let c4 = cfg_for_inputs.clone();
            subs.push(window.observe(&user_agent, cx, move |entity, _, cx| {
                let text = entity.read(cx).text().to_string();
                if !text.trim().is_empty() {
                    let _ = c4.update_config(|c| c.user_agent = text);
                }
            }));

            let user_agent_placeholder = user_agent.clone();
            let directory_placeholder = download_dir.clone();
            subs.push(window.observe_global::<Lang>(cx, move |window, cx| {
                let user_agent = cx.lang().get("settings.user_agent_placeholder");
                let directory = cx.lang().get("settings.directory_placeholder");
                user_agent_placeholder.update(cx, |input, cx| {
                    input.set_placeholder(user_agent, window, cx)
                });
                directory_placeholder
                    .update(cx, |input, cx| input.set_placeholder(directory, window, cx));
            }));
            SettingsInputs {
                speed,
                connections,
                max_concurrent,
                download_dir,
                user_agent,
                _subs: subs,
            }
        });

        let theme = cx.theme();
        let palette = ModalPalette {
            surface: theme.surface(),
            card_surface: theme
                .input_background()
                .unwrap_or_else(|| theme.background()),
            surface_hover: theme.surface_hover(),
            border: theme.border(),
            text_color: theme.text_color(),
            text_muted: theme.text_muted(),
            accent: theme.accent(),
            primary: theme.primary(),
        };
        let viewport = window.viewport_size();
        let tab_index = modal_state.tab as usize;
        let scroll_handle = window
            .use_keyed_state(("settings-scroll-handle", tab_index), cx, |_, _| {
                ScrollHandle::new()
            })
            .read(cx)
            .clone();
        let inputs = inputs_state.read(cx);

        let content = match modal_state.tab {
            SettingsTab::Downloads => {
                SettingsModal::render_downloads(inputs, palette, &config_manager, cx)
            }
            SettingsTab::Categories => {
                categories::render_categories(self, palette, &config_manager, cx)
            }
            SettingsTab::Scheduler => {
                scheduler::render_scheduler(self, palette, &config_manager, &core, cx)
            }
            SettingsTab::Appearance => SettingsModal::render_appearance(
                &form.theme,
                NavigationStyle::from_key(&current_ui_cfg.sidebar_style),
                &form.accent_color,
                form_state,
                self.language_select.clone(),
                palette,
                config_manager,
                cx,
            ),
            SettingsTab::Advanced => SettingsModal::render_advanced(
                inputs,
                palette,
                &config_manager,
                current_ui_cfg.auto_check_updates,
                cx,
            ),
        };

        let width = (viewport.width - px(48.0)).clamp(px(340.0), px(640.0));
        let height = (viewport.height - px(48.0)).clamp(px(300.0), px(500.0));

        div()
            .id("settings-modal-view")
            .w(width)
            .h(height)
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(SettingsModal::render_header(
                modal_state.tab,
                palette,
                self.morph.clone(),
                cx,
            ))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .pt_1()
                    .child(
                        div()
                            .id(("settings-content", tab_index))
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll_handle)
                            .pr_2()
                            .child(content),
                    )
                    .child(Scrollbar::vertical(&scroll_handle).mode(ScrollbarMode::Always)),
            )
    }
}

pub(super) fn action_key(action: QueueCompletionAction) -> &'static str {
    match action {
        QueueCompletionAction::None => "none",
        QueueCompletionAction::Notify => "notify",
        QueueCompletionAction::QuitApp => "quit_app",
        QueueCompletionAction::Sleep => "sleep",
        QueueCompletionAction::Shutdown => "shutdown",
    }
}

pub(super) fn action_from_key(key: &str) -> QueueCompletionAction {
    match key {
        "notify" => QueueCompletionAction::Notify,
        "quit_app" => QueueCompletionAction::QuitApp,
        "sleep" => QueueCompletionAction::Sleep,
        "shutdown" => QueueCompletionAction::Shutdown,
        _ => QueueCompletionAction::None,
    }
}
