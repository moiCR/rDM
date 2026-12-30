use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{prelude::FluentBuilder as _, *};
use gpui_pages::{PageManager, router};
use rdm_core::task::TaskStatus;

use crate::{
    components::{
        CircleActionButton, IconButton,
        morph_component::{Morph, morph_origin},
        transition::{InteractionTransition, InteractiveState, lerp_hsla},
    },
    filters::downloads_filter,
    lang::ActiveLang,
    layout::toggle_sidebar,
    modals::{
        CommandPaletteModal, DownloadsFilterModal, NewDownloadModal, SettingsModal, SettingsTab,
    },
    state::{CoreContext, UpdaterStatus},
    theme::ActiveTheme,
};

pub const TITLEBAR_HEIGHT: f32 = 44.0;
const CONTROL_WIDTH: f32 = 44.0;
const ICON_SIZE: f32 = 13.0;
const MACOS_TRAFFIC_LIGHT_PADDING: f32 = 80.0;
const ANIM_DURATION: Duration = Duration::from_millis(140);

pub struct TitleBar {
    show_sidebar_toggle: bool,
    new_download_morph: Entity<Morph>,
    toggle_all_button: Entity<CircleActionButton>,
    search_morph: Entity<Morph>,
    filter_morph: Entity<Morph>,
    min_button: Entity<WindowControlButton>,
    max_button: Entity<WindowControlButton>,
    close_button: Entity<WindowControlButton>,
    _router_sub: Option<Subscription>,
    _filter_sub: Option<Subscription>,
    _tasks_sub: Subscription,
}

impl TitleBar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let new_download_morph = NewDownloadModal::create_morph(cx);
        let search_morph = CommandPaletteModal::create_morph(cx);
        let filter_morph = DownloadsFilterModal::create_morph(cx);
        let _filter_sub =
            downloads_filter(cx).map(|filter| cx.observe(&filter, |_, _, cx| cx.notify()));
        let tasks_model = cx.tasks_model().clone();
        let _tasks_sub = cx.observe(&tasks_model, |_, _, cx| cx.notify());
        let toggle_all_button = cx.new(|cx| {
            CircleActionButton::new("downloads-toggle-all-btn", "icons/pause.svg")
                .subtle()
                .compact(30.0, 14.0)
                .tooltip(cx.lang().get("filter.pause_all"))
                .on_click(|_, cx| {
                    let tasks_model = cx.tasks_model().clone();
                    let (has_active, has_paused) = {
                        let tasks = tasks_model.read(cx).tasks();
                        let active = tasks.iter().any(|task| {
                            matches!(
                                task.status,
                                TaskStatus::Downloading
                                    | TaskStatus::Connecting
                                    | TaskStatus::Pending
                            )
                        });
                        let paused = tasks.iter().any(|task| task.status == TaskStatus::Paused);
                        (active, paused)
                    };
                    tasks_model.update(cx, |model, cx| {
                        if has_active {
                            model.pause_all_tasks(cx);
                        } else if has_paused {
                            model.resume_all_tasks(cx);
                        }
                    });
                })
        });
        let min_button = cx.new(|_| {
            WindowControlButton::new(
                "window-min",
                "icons/window_minimize.svg",
                WindowControlArea::Min,
                false,
                |window, _cx| {
                    window.minimize_window();
                },
            )
        });

        let max_button = cx.new(|_| {
            WindowControlButton::new(
                "window-max",
                "icons/window_maximize.svg",
                WindowControlArea::Max,
                false,
                |window, _cx| {
                    window.zoom_window();
                },
            )
        });

        let close_button = cx.new(|_| {
            WindowControlButton::new(
                "window-close",
                "icons/x.svg",
                WindowControlArea::Close,
                true,
                |window, _cx| {
                    window.remove_window();
                },
            )
        });

        Self {
            show_sidebar_toggle: true,
            new_download_morph,
            toggle_all_button,
            search_morph,
            filter_morph,
            min_button,
            max_button,
            close_button,
            _router_sub: None,
            _filter_sub,
            _tasks_sub,
        }
    }

    pub fn bind_router(&mut self, manager: &Entity<PageManager>, cx: &mut Context<Self>) {
        self._router_sub = Some(cx.observe(manager, |_, _, cx| cx.notify()));
    }

    pub(crate) fn set_show_sidebar_toggle(&mut self, show: bool) {
        self.show_sidebar_toggle = show;
    }

    fn drag_region(
        id: &'static str,
        is_linux: bool,
        show_window_controls: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .window_control_area(WindowControlArea::Drag)
            .when(!is_linux, |element| {
                element.on_mouse_down(MouseButton::Left, |event, window, _cx| {
                    if event.click_count == 2 {
                        window.titlebar_double_click();
                    }
                })
            })
            .when(is_linux && show_window_controls, |element| {
                let should_move = window.use_keyed_state(id, cx, |_, _| false);
                element
                    .on_mouse_down_out(
                        window.listener_for(&should_move, |should_move, _, _, _| {
                            *should_move = false
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        window.listener_for(
                            &should_move,
                            |should_move, event: &MouseDownEvent, window, _| {
                                *should_move = event.click_count == 1;
                                if event.click_count == 2 {
                                    window.zoom_window();
                                }
                            },
                        ),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        window.listener_for(&should_move, |should_move, _, _, _| {
                            *should_move = false;
                        }),
                    )
                    .on_mouse_move(window.listener_for(
                        &should_move,
                        |should_move, event: &MouseMoveEvent, window, _| {
                            if *should_move {
                                *should_move = false;
                                if event.pressed_button == Some(MouseButton::Left) {
                                    window.start_window_move();
                                }
                            }
                        },
                    ))
            })
            .flex()
            .items_center()
            .flex_1()
            .h_full()
    }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_macos = cfg!(target_os = "macos");
        let is_linux = cfg!(target_os = "linux");

        let show_window_controls = !is_macos
            && (!is_linux || matches!(window.window_decorations(), Decorations::Client { .. }));

        let max_icon = if window.is_maximized() {
            "icons/window_restore.svg"
        } else {
            "icons/window_maximize.svg"
        };
        self.max_button.update(cx, |btn, _| btn.set_icon(max_icon));

        let background = cx.theme().background();
        let text_muted = cx.theme().text_muted();
        let accent = cx.theme().accent();
        let radii = gpui_kit::component::window_corner_radii(window, cx);
        self.close_button
            .update(cx, |btn, _| btn.set_top_right_radius(radii.top_right));

        let updater_status = cx.tasks_model().read(cx).updater_status().clone();
        let update_badge = match updater_status {
            UpdaterStatus::Available(pending) => Some((
                cx.lang().get_with(
                    "titlebar.update_available",
                    &[("version", &pending.info.version)],
                ),
                false,
            )),
            UpdaterStatus::ReadyToRestart { .. } => {
                Some((cx.lang().get("updater.restart_app"), false))
            }
            UpdaterStatus::Downloading {
                downloaded_bytes,
                total_bytes,
                ..
            } => {
                let pct = downloaded_bytes
                    .saturating_mul(100)
                    .checked_div(total_bytes)
                    .map_or(0, |value| value.min(100));
                Some((
                    cx.lang()
                        .get_with("titlebar.updating", &[("percent", &pct.to_string())]),
                    true,
                ))
            }
            UpdaterStatus::Verifying { .. } => Some((cx.lang().get("titlebar.verifying"), true)),
            UpdaterStatus::Installing { .. } => Some((cx.lang().get("titlebar.installing"), true)),
            _ => None,
        };

        let left_padding = if is_macos && !window.is_fullscreen() {
            px(MACOS_TRAFFIC_LIGHT_PADDING)
        } else {
            px(16.0)
        };

        let on_downloads_page = router(window, cx)
            .is_some_and(|manager| manager.read(cx).current_path() == "/downloads");

        if on_downloads_page {
            let (has_active, has_paused) = {
                let tasks = cx.tasks_model().read(cx).tasks();
                let active = tasks.iter().any(|task| {
                    matches!(
                        task.status,
                        TaskStatus::Downloading | TaskStatus::Connecting | TaskStatus::Pending
                    )
                });
                let paused = tasks.iter().any(|task| task.status == TaskStatus::Paused);
                (active, paused)
            };
            let (icon, tooltip, disabled) = if has_active {
                ("icons/pause.svg", cx.lang().get("filter.pause_all"), false)
            } else if has_paused {
                (
                    "icons/resume.svg",
                    cx.lang().get("filter.resume_all"),
                    false,
                )
            } else {
                ("icons/pause.svg", cx.lang().get("filter.pause_all"), true)
            };
            self.toggle_all_button
                .update(cx, |btn, _| btn.sync(icon, tooltip, disabled));
        }

        let left_drag = Self::drag_region(
            "titlebar-drag-left",
            is_linux,
            show_window_controls,
            window,
            cx,
        );
        let right_drag = Self::drag_region(
            "titlebar-drag-right",
            is_linux,
            show_window_controls,
            window,
            cx,
        );

        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(TITLEBAR_HEIGHT))
            .w_full()
            .flex_shrink_0()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .bg(background)
            .text_xs()
            .text_color(text_muted)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .pl(left_padding)
                            .pr_4()
                            .h_full()
                            .flex_shrink_0()
                            .children(self.show_sidebar_toggle.then(|| {
                                IconButton::new("btn-collapse-sidebar", "icons/panel-left.svg")
                                    .tooltip(cx.lang().get("titlebar.toggle_sidebar"))
                                    .shortcut("Ctrl+B")
                                    .on_click(|_, window, cx| toggle_sidebar(window, cx))
                            }))
                            .child(self.new_download_morph.clone()),
                    )
                    .child(left_drag),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .when(on_downloads_page, |row| {
                        row.child(self.toggle_all_button.clone())
                    })
                    .child(self.search_morph.clone())
                    .when(on_downloads_page, |row| {
                        row.child(self.filter_morph.clone())
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(right_drag)
                    .children(update_badge.map(|(label, is_downloading)| {
                        let origin_bounds = Rc::new(Cell::new(None));
                        let click_bounds = Rc::clone(&origin_bounds);
                        morph_origin(
                            origin_bounds,
                            div()
                                .id("btn-titlebar-update-badge")
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .px_2p5()
                                .py_1()
                                .mr_2()
                                .rounded_full()
                                .bg(accent.opacity(0.15))
                                .border_1()
                                .border_color(accent.opacity(0.35))
                                .text_color(accent)
                                .text_xs()
                                .cursor_pointer()
                                .hover(move |s| s.bg(accent.opacity(0.25)))
                                .on_click(move |_event, window, cx| {
                                    let surface =
                                        crate::components::morph_component::MorphSurface::pill(
                                            accent.opacity(0.15),
                                            accent.opacity(0.35),
                                            24.0,
                                        );
                                    SettingsModal::open_from(
                                        SettingsTab::Advanced,
                                        click_bounds.get(),
                                        Some(surface),
                                        window,
                                        cx,
                                    );
                                })
                                .child(
                                    svg()
                                        .path(if is_downloading {
                                            "icons/refresh.svg"
                                        } else {
                                            "icons/download.svg"
                                        })
                                        .size_3()
                                        .text_color(accent),
                                )
                                .child(label),
                        )
                    }))
                    .when(show_window_controls, |this| {
                        this.child(
                            div()
                                .flex()
                                .items_center()
                                .h_full()
                                .flex_shrink_0()
                                .child(self.min_button.clone())
                                .child(self.max_button.clone())
                                .child(self.close_button.clone()),
                        )
                    }),
            )
    }
}

struct WindowControlButton {
    id: &'static str,
    icon: SharedString,
    area: WindowControlArea,
    is_close: bool,
    top_right_radius: Pixels,
    interaction: InteractionTransition,
    prev_state: Option<InteractiveState>,
    curr_state: InteractiveState,
    anim_gen: usize,
    on_press: fn(&mut Window, &mut App),
}

impl WindowControlButton {
    fn new(
        id: &'static str,
        icon: &'static str,
        area: WindowControlArea,
        is_close: bool,
        on_press: fn(&mut Window, &mut App),
    ) -> Self {
        Self {
            id,
            icon: SharedString::from(icon),
            area,
            is_close,
            top_right_radius: px(0.0),
            interaction: InteractionTransition::default(),
            prev_state: None,
            curr_state: InteractiveState::Idle,
            anim_gen: 0,
            on_press,
        }
    }

    fn set_icon(&mut self, icon: &'static str) {
        if self.icon.as_ref() != icon {
            self.icon = SharedString::from(icon);
        }
    }

    fn set_top_right_radius(&mut self, radius: Pixels) {
        self.top_right_radius = radius;
    }

    fn colors_for(&self, state: InteractiveState, cx: &App) -> (Hsla, Hsla) {
        let theme = cx.theme();
        let idle_fg = Hsla::from(theme.color_muted());
        match (self.is_close, state) {
            (_, InteractiveState::Idle) => (transparent_black(), idle_fg),
            (true, InteractiveState::Hovered) => (
                Hsla::from(theme.danger()).opacity(0.18),
                Hsla::from(theme.danger()),
            ),
            (true, InteractiveState::Pressed) => (
                Hsla::from(theme.danger()).opacity(0.30),
                Hsla::from(theme.danger()),
            ),
            (false, InteractiveState::Hovered) => {
                (Hsla::from(theme.bg_hover()), Hsla::from(theme.color()))
            }
            (false, InteractiveState::Pressed) => {
                (Hsla::from(theme.bg_active()), Hsla::from(theme.color()))
            }
        }
    }
}

impl Render for WindowControlButton {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_, next_state) = self.interaction.states();
        if self.prev_state.is_none() {
            self.prev_state = Some(next_state);
            self.curr_state = next_state;
        } else if self.curr_state != next_state {
            self.prev_state = Some(self.curr_state);
            self.curr_state = next_state;
            self.anim_gen += 1;
        }

        let (from_bg, from_fg) = self.colors_for(self.prev_state.unwrap_or(next_state), cx);
        let (to_bg, to_fg) = self.colors_for(next_state, cx);
        let icon = self.icon.clone();
        let generation = self.anim_gen;
        let is_anim = generation > 0 && self.interaction.is_animating(ANIM_DURATION);
        let radius = self.top_right_radius;

        let visual = if !is_anim {
            div()
                .size_full()
                .rounded_tr(radius)
                .bg(to_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(svg().path(icon).size(px(ICON_SIZE)).text_color(to_fg))
                .into_any_element()
        } else {
            div()
                .size_full()
                .rounded_tr(radius)
                .with_animation(
                    ElementId::Name(format!("{}-anim-{generation}", self.id).into()),
                    Animation::new(ANIM_DURATION).with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                    move |el, delta| {
                        el.bg(lerp_hsla(from_bg, to_bg, delta))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon.clone())
                                    .size(px(ICON_SIZE))
                                    .text_color(lerp_hsla(from_fg, to_fg, delta)),
                            )
                    },
                )
                .into_any_element()
        };

        let on_press = self.on_press;
        div()
            .id(self.id)
            .w(px(CONTROL_WIDTH))
            .h_full()
            .flex_shrink_0()
            .cursor_pointer()
            .window_control_area(self.area)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.interaction.set_hovered(*hovered) {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    let _ = this.interaction.set_pressed(true);
                    if !cfg!(target_os = "windows") {
                        cx.stop_propagation();
                        (on_press)(window, cx);
                    }
                    cx.notify();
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
            .child(visual)
    }
}
