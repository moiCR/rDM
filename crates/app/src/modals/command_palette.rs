use std::time::Duration;

use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_pages::router;
use uuid::Uuid;

use crate::{
    components::{
        CircleActionButton, FocusTransition, Input,
        morph_component::{LAYER_MODAL, Morph, MorphHandle, MorphPlacement, MorphSurface},
        transition::{InteractionTransition, InteractiveState, lerp_hsla},
    },
    lang::ActiveLang,
    layout::toggle_sidebar,
    modals::{DownloadInspectorModal, NewDownloadModal, SettingsModal, SettingsTab},
    state::CoreContext,
    theme::{ActiveTheme, ThemeManager},
};

#[derive(Default)]
pub struct CommandPaletteState {
    morph: Option<WeakEntity<Morph>>,
}

impl Global for CommandPaletteState {}

#[derive(Clone)]
enum PaletteAction {
    Navigate(&'static str),
    InspectDownload(Uuid),
    OpenSettings(SettingsTab),
    NewDownload,
    ToggleSidebar,
    ToggleTheme,
    CheckUpdates,
    MarkAllNotificationsRead,
}

#[derive(Clone)]
struct PaletteEntry {
    id: SharedString,
    category: SharedString,
    title: SharedString,
    subtitle: Option<SharedString>,
    icon: &'static str,
    action: PaletteAction,
    score: u32,
}

fn score_match(query: &str, title: &str, subtitle: Option<&str>, keywords: &str) -> Option<u32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(1);
    }
    let title_l = title.to_ascii_lowercase();
    if title_l == q {
        return Some(100);
    }
    if title_l.starts_with(&q) {
        return Some(80);
    }
    if title_l.contains(&q) {
        return Some(60);
    }
    if let Some(sub) = subtitle
        && sub.to_ascii_lowercase().contains(&q)
    {
        return Some(40);
    }
    if keywords.to_ascii_lowercase().contains(&q) {
        return Some(30);
    }
    None
}

struct SearchTrigger {
    interaction: InteractionTransition,
    open_handle: Option<MorphHandle>,
}

impl SearchTrigger {
    fn new() -> Self {
        Self {
            interaction: InteractionTransition::default(),
            open_handle: None,
        }
    }

    fn reset_interaction(&mut self, cx: &mut Context<Self>) {
        if self.interaction.reset() {
            cx.notify();
        }
    }

    fn visual_for(state: InteractiveState, cx: &App) -> (Hsla, Hsla) {
        let theme = cx.theme();
        match state {
            InteractiveState::Idle => (Hsla::from(theme.surface()), Hsla::from(theme.border())),
            InteractiveState::Hovered => (
                Hsla::from(theme.bg_hover()),
                Hsla::from(theme.border_focus()).opacity(0.65),
            ),
            InteractiveState::Pressed => (
                Hsla::from(theme.bg_active()),
                Hsla::from(theme.border_focus()),
            ),
        }
    }
}

impl Render for SearchTrigger {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (prev, curr) = self.interaction.states();
        let (from_bg, from_border) = Self::visual_for(prev, cx);
        let (to_bg, to_border) = Self::visual_for(curr, cx);
        let generation = self.interaction.generation();
        let muted = cx.theme().color_muted();
        let background = cx.theme().background();
        let border = cx.theme().border();
        let shortcut = if cfg!(target_os = "macos") {
            "⌘K"
        } else {
            "Ctrl+K"
        };
        let label = cx.lang().get("search.trigger");

        let pill = div()
            .w(px(260.0))
            .h(px(30.0))
            .px_3()
            .rounded_full()
            .border_1()
            .flex()
            .items_center()
            .gap_2()
            .child(
                svg()
                    .path("icons/search.svg")
                    .size_3p5()
                    .flex_shrink_0()
                    .text_color(muted),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(label),
            )
            .child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded(px(6.0))
                    .bg(background)
                    .border_1()
                    .border_color(border)
                    .text_size(px(10.0))
                    .text_color(muted)
                    .child(shortcut),
            );

        let visual = if generation == 0 {
            pill.bg(to_bg).border_color(to_border).into_any_element()
        } else {
            pill.with_animation(
                ElementId::Name(format!("search-trigger-anim-{generation}").into()),
                Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                move |el, delta| {
                    el.bg(lerp_hsla(from_bg, to_bg, delta))
                        .border_color(lerp_hsla(from_border, to_border, delta))
                },
            )
            .into_any_element()
        };

        let open_handle = self.open_handle.clone();
        div()
            .id("global-search-trigger")
            .cursor_pointer()
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.interaction.set_hovered(*hovered) {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.interaction.set_pressed(true) {
                        cx.notify();
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.interaction.set_pressed(false) {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.interaction.set_pressed(false) {
                        cx.notify();
                    }
                }),
            )
            .on_click(move |_, window, cx| {
                if let Some(handle) = &open_handle {
                    handle.open(window, cx);
                }
                cx.stop_propagation();
            })
            .child(visual)
    }
}

struct CommandPalettePopover {
    morph: MorphHandle,
    query: Entity<InputState>,
    focus: FocusTransition,
    clear_btn: Entity<CircleActionButton>,
    selected: usize,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl CommandPalettePopover {
    fn new(morph: MorphHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = cx.lang().get("search.placeholder");
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        query.read(cx).focus_handle(cx).focus(window, cx);

        let clear_input = query.clone();
        let clear_weak = cx.weak_entity();
        let clear_btn = cx.new(|_| {
            CircleActionButton::new("command-palette-clear", "icons/x.svg")
                .ghost()
                .compact(22.0, 12.0)
                .on_click(move |window, cx| {
                    clear_input.update(cx, |state, cx| {
                        state.set_value("", window, cx);
                        state.focus_handle(cx).focus(window, cx);
                    });
                    let _ = clear_weak.update(cx, |this, cx| {
                        this.selected = 0;
                        cx.notify();
                    });
                })
        });

        let sub = cx.subscribe(&query, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                this.selected = 0;
                cx.notify();
            }
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
            _ => {}
        });

        Self {
            morph,
            query,
            focus: FocusTransition::default(),
            clear_btn,
            selected: 0,
            scroll: ScrollHandle::new(),
            _subscriptions: vec![sub],
        }
    }

    fn entries(&self, cx: &App) -> Vec<PaletteEntry> {
        let query = self.query.read(cx).value().to_string();
        let mut results = Vec::new();

        let page_cat = cx.lang().get("search.category_pages");
        let pages = [
            (
                "page-dashboard",
                cx.lang().get("navigation.dashboard"),
                "/",
                "icons/dashboard.svg",
                "home inicio dashboard panel",
            ),
            (
                "page-downloads",
                cx.lang().get("navigation.downloads"),
                "/downloads",
                "icons/download.svg",
                "downloads descargas lista cola queue",
            ),
            (
                "page-notifications",
                cx.lang().get("navigation.notifications"),
                "/notifications",
                "icons/bell.svg",
                "notifications notificaciones alertas updates changelog",
            ),
        ];
        for (id, title, path, icon, kw) in pages {
            if let Some(score) = score_match(&query, &title, Some(path), kw) {
                results.push(PaletteEntry {
                    id: id.into(),
                    category: page_cat.clone(),
                    title,
                    subtitle: Some(path.into()),
                    icon,
                    action: PaletteAction::Navigate(path),
                    score: score + 10,
                });
            }
        }

        let dl_cat = cx.lang().get("search.category_downloads");
        for task in cx.tasks_model().read(cx).tasks() {
            if let Some(score) = score_match(&query, &task.file_name, Some(&task.url), "") {
                results.push(PaletteEntry {
                    id: format!("dl-{}", task.id).into(),
                    category: dl_cat.clone(),
                    title: task.file_name.clone().into(),
                    subtitle: Some(task.url.clone().into()),
                    icon: "icons/download.svg",
                    action: PaletteAction::InspectDownload(task.id),
                    score: score + 5,
                });
            }
        }

        let settings_cat = cx.lang().get("search.category_settings");
        let settings = [
            (
                "set-downloads",
                cx.lang().get("settings.downloads"),
                SettingsTab::Downloads,
                "downloads folder speed connections proxy headers cookies",
            ),
            (
                "set-categories",
                cx.lang().get("settings.categories"),
                SettingsTab::Categories,
                "categories categorias carpetas extensions extensiones auto",
            ),
            (
                "set-scheduler",
                cx.lang().get("settings.scheduler"),
                SettingsTab::Scheduler,
                "scheduler programador horario timer shutdown apagar",
            ),
            (
                "set-appearance",
                cx.lang().get("settings.appearance"),
                SettingsTab::Appearance,
                "theme dark light accent language sidebar dock idioma tema",
            ),
            (
                "set-advanced",
                cx.lang().get("settings.advanced"),
                SettingsTab::Advanced,
                "ffmpeg ytdlp yt-dlp updates tray startup notifications",
            ),
        ];
        for (id, title, tab, kw) in settings {
            if let Some(score) = score_match(&query, &title, None, kw) {
                results.push(PaletteEntry {
                    id: id.into(),
                    category: settings_cat.clone(),
                    title,
                    subtitle: Some(cx.lang().get("navigation.settings")),
                    icon: "icons/settings.svg",
                    action: PaletteAction::OpenSettings(tab),
                    score,
                });
            }
        }

        let action_cat = cx.lang().get("search.category_actions");
        let actions = [
            (
                "act-new",
                cx.lang().get("titlebar.new_download"),
                Some(SharedString::from("Ctrl+N")),
                "icons/plus.svg",
                PaletteAction::NewDownload,
                "new download nueva descarga add url",
            ),
            (
                "act-sidebar",
                cx.lang().get("titlebar.toggle_sidebar"),
                Some(SharedString::from("Ctrl+B")),
                "icons/panel-left.svg",
                PaletteAction::ToggleSidebar,
                "sidebar barra lateral collapse hide show",
            ),
            (
                "act-theme",
                cx.lang().get("search.action_toggle_theme"),
                None,
                "icons/palette.svg",
                PaletteAction::ToggleTheme,
                "theme dark light mode tema oscuro claro",
            ),
            (
                "act-updates",
                cx.lang().get("search.action_check_updates"),
                None,
                "icons/info.svg",
                PaletteAction::CheckUpdates,
                "update actualizacion version check",
            ),
            (
                "act-mark-read",
                cx.lang().get("notifications.mark_all_read"),
                None,
                "icons/bell.svg",
                PaletteAction::MarkAllNotificationsRead,
                "notifications read leidas limpiar",
            ),
        ];
        for (id, title, subtitle, icon, action, kw) in actions {
            if let Some(score) = score_match(&query, &title, subtitle.as_deref(), kw) {
                results.push(PaletteEntry {
                    id: id.into(),
                    category: action_cat.clone(),
                    title,
                    subtitle,
                    icon,
                    action,
                    score,
                });
            }
        }

        results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
        results.truncate(30);
        results
    }

    fn execute(&mut self, action: PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        self.morph.close(cx);
        match action {
            PaletteAction::Navigate(path) => {
                if let Some(manager) = router(window, cx) {
                    manager.update(cx, |manager, cx| {
                        let _ = manager.navigate(path, cx);
                    });
                }
            }
            PaletteAction::InspectDownload(task_id) => {
                DownloadInspectorModal::open(task_id, window, cx);
            }
            PaletteAction::OpenSettings(tab) => {
                SettingsModal::open(tab, window, cx);
            }
            PaletteAction::NewDownload => {
                NewDownloadModal::open(None, window, cx);
            }
            PaletteAction::ToggleSidebar => {
                toggle_sidebar(window, cx);
            }
            PaletteAction::ToggleTheme => {
                let current = cx.core().config().ui_config().theme;
                let next = if current == "dark" { "light" } else { "dark" };
                let _ = cx.core().config().update_ui_config(|ui| {
                    ui.theme = next.to_string();
                });
                ThemeManager::apply_mode(next, cx);
                window.refresh();
            }
            PaletteAction::CheckUpdates => {
                let model = cx.tasks_model().clone();
                model.update(cx, |m, cx| m.check_for_updates(cx));
            }
            PaletteAction::MarkAllNotificationsRead => {
                let notifications = cx.notifications().clone();
                notifications.update(cx, |m, cx| m.mark_all_read(cx));
            }
        }
    }
}

impl Render for CommandPalettePopover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entries = self.entries(cx);
        let count = entries.len();
        if count > 0 && self.selected >= count {
            self.selected = count - 1;
        }
        let selected_index = self.selected;
        let selected_action = entries
            .get(selected_index)
            .map(|entry| entry.action.clone());

        let is_focused = self.query.read(cx).focus_handle(cx).is_focused(window);
        self.focus.sync(is_focused);

        let theme = cx.theme();
        let muted = theme.color_muted();
        let text_color = theme.color();
        let surface_hover = theme.bg_hover();
        let accent = theme.accent();
        let idle_border = Hsla::from(theme.border()).opacity(0.75);
        let focus_border = Hsla::from(theme.border_focus());
        let (from_border, to_border) = if is_focused {
            (idle_border, focus_border)
        } else {
            (focus_border, idle_border)
        };
        let (border_w, pad_x, pad_y) = if is_focused {
            (px(2.0), px(9.0), px(6.0))
        } else {
            (px(1.0), px(10.0), px(7.0))
        };
        let has_text = !self.query.read(cx).value().is_empty();
        let width = (window.viewport_size().width - px(48.0)).clamp(px(300.0), px(460.0));
        let no_results_label = cx.lang().get("search.no_results");
        let entity = cx.entity().clone();

        let search_box = div()
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px(pad_x)
            .py(pad_y)
            .rounded(px(14.0))
            .bg(theme.bg_alt())
            .border(border_w)
            .child(
                svg()
                    .path("icons/search.svg")
                    .size(px(14.0))
                    .flex_shrink_0()
                    .text_color(muted),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.query)
                        .id("command-palette-input")
                        .appearance(false)
                        .h(px(20.0))
                        .px_0()
                        .py_0()
                        .text_size(px(13.0))
                        .text_color(text_color)
                        .w_full(),
                ),
            )
            .children(has_text.then(|| self.clear_btn.clone()));

        let search_el = if self.focus.generation() == 0 {
            search_box.border_color(to_border).into_any_element()
        } else {
            search_box
                .with_animation(
                    ElementId::Name(
                        format!("command-palette-focus-{}", self.focus.generation()).into(),
                    ),
                    Animation::new(Duration::from_millis(200)),
                    move |el, delta| el.border_color(lerp_hsla(from_border, to_border, delta)),
                )
                .into_any_element()
        };

        div()
            .id("command-palette-popover")
            .w(width)
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => {
                        this.morph.close(cx);
                        cx.stop_propagation();
                    }
                    "down" if count > 0 => {
                        this.selected = (this.selected + 1) % count;
                        cx.notify();
                        cx.stop_propagation();
                    }
                    "up" if count > 0 => {
                        this.selected = (this.selected + count - 1) % count;
                        cx.notify();
                        cx.stop_propagation();
                    }
                    "enter" => {
                        if let Some(action) = selected_action.clone() {
                            this.execute(action, window, cx);
                            cx.stop_propagation();
                        }
                    }
                    _ => {}
                }
            }))
            .child(search_el)
            .child(if entries.is_empty() {
                div()
                    .py_6()
                    .flex()
                    .justify_center()
                    .text_xs()
                    .text_color(muted)
                    .child(no_results_label)
                    .into_any_element()
            } else {
                div()
                    .id("command-palette-results")
                    .track_scroll(&self.scroll)
                    .max_h(px(320.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .children(entries.into_iter().enumerate().map(|(index, entry)| {
                        let is_selected = index == selected_index;
                        let action = entry.action.clone();
                        let form_entity = entity.clone();
                        div()
                            .id(ElementId::Name(entry.id))
                            .w_full()
                            .px_2p5()
                            .py_2()
                            .rounded(px(12.0))
                            .cursor_pointer()
                            .when(is_selected, |row| row.bg(surface_hover))
                            .hover(move |style| style.bg(surface_hover))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .on_click(move |_, window, cx| {
                                form_entity.update(cx, |this, cx| {
                                    this.execute(action.clone(), window, cx);
                                });
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2p5()
                                    .min_w_0()
                                    .child(
                                        svg()
                                            .path(entry.icon)
                                            .size_4()
                                            .flex_shrink_0()
                                            .text_color(if is_selected { accent } else { muted }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(text_color)
                                                    .truncate()
                                                    .child(entry.title),
                                            )
                                            .when_some(entry.subtitle, |col, sub| {
                                                col.child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(muted)
                                                        .truncate()
                                                        .child(sub),
                                                )
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(entry.category),
                            )
                    }))
                    .into_any_element()
            })
    }
}

pub struct CommandPaletteModal;

impl CommandPaletteModal {
    pub fn create_morph(cx: &mut App) -> Entity<Morph> {
        let morph = cx.new(|cx| {
            let open_handle = MorphHandle::from_weak(cx.weak_entity());
            let trigger = cx.new(|_| SearchTrigger::new());
            trigger.update(cx, |t, _| t.open_handle = Some(open_handle));
            let trigger_from = trigger.clone();
            let trigger_reset = trigger;

            Morph::new("command-palette-morph")
                .from(move |_, _, _| trigger_from.clone().into_any_element())
                .from_surface(|cx| {
                    MorphSurface::pill(cx.theme().surface(), cx.theme().border(), 30.0)
                })
                .on_reset(move |cx| {
                    trigger_reset.update(cx, |t, cx| t.reset_interaction(cx));
                })
                .to(|handle, window, cx| {
                    cx.new(|cx| CommandPalettePopover::new(handle, window, cx))
                        .into()
                })
                .to_surface(MorphSurface::select_menu)
                .placement(MorphPlacement::Popover {
                    anchor: Anchor::TopCenter,
                    offset: point(px(0.0), px(-4.0)),
                })
                .backdrop_opacity(0.18)
                .priority(LAYER_MODAL)
        });
        cx.set_global(CommandPaletteState {
            morph: Some(morph.downgrade()),
        });
        morph
    }

    pub fn open(window: &mut Window, cx: &mut App) {
        let Some(morph) = cx
            .try_global::<CommandPaletteState>()
            .and_then(|state| state.morph.as_ref())
            .and_then(WeakEntity::upgrade)
        else {
            return;
        };
        morph.update(cx, |m, cx| m.open(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::score_match;

    #[test]
    fn ranks_exact_and_prefix_matches_above_substring_and_keywords() {
        let exact = score_match("downloads", "Downloads", None, "");
        let prefix = score_match("down", "Downloads", None, "");
        let substring = score_match("load", "Downloads", None, "");
        let keyword = score_match("cola", "Downloads", None, "cola queue");
        assert!(exact > prefix);
        assert!(prefix > substring);
        assert!(substring > keyword);
        assert_eq!(score_match("zzz", "Downloads", None, "cola"), None);
    }
}
