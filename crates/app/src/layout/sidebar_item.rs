use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::base::Button;
use gpui_pages::{PageManager, router};

use crate::{
    components::{
        ActionTooltip,
        morph_component::{MorphSurface, morph_origin},
        transition::{InteractionTransition, InteractiveState, lerp_hsla},
    },
    lang::ActiveLang,
    modals::{SettingsModal, SettingsTab},
    state::CoreContext,
    theme::ActiveTheme,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NavigationItem {
    Dashboard,
    Downloads,
    Notifications,
    Settings,
}

impl NavigationItem {
    pub(super) const ALL: [Self; 4] = [
        Self::Dashboard,
        Self::Downloads,
        Self::Notifications,
        Self::Settings,
    ];

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Dashboard => "navigation.dashboard",
            Self::Downloads => "navigation.downloads",
            Self::Notifications => "navigation.notifications",
            Self::Settings => "navigation.settings",
        }
    }

    pub(super) fn path(self) -> Option<&'static str> {
        match self {
            Self::Dashboard => Some("/"),
            Self::Downloads => Some("/downloads"),
            Self::Notifications => Some("/notifications"),
            Self::Settings => None,
        }
    }

    pub(super) fn icon(self) -> &'static str {
        match self {
            Self::Dashboard => "icons/dashboard.svg",
            Self::Downloads => "icons/download.svg",
            Self::Notifications => "icons/bell.svg",
            Self::Settings => "icons/settings.svg",
        }
    }

    pub(super) fn label(self, cx: &App) -> SharedString {
        cx.lang().get(self.key())
    }

    pub(super) fn active(window: &Window, cx: &App) -> Option<Self> {
        if SettingsModal::is_open(cx) {
            return Some(Self::Settings);
        }

        let path = router(window, cx).map(|manager| manager.read(cx).current_path().to_owned());
        match path.as_deref() {
            Some("/") => Some(Self::Dashboard),
            Some("/downloads") => Some(Self::Downloads),
            Some("/notifications") => Some(Self::Notifications),
            _ => None,
        }
    }

    pub(super) fn activate(self, window: &mut Window, cx: &mut App) {
        let Some(path) = self.path() else {
            SettingsModal::open(SettingsTab::default(), window, cx);
            return;
        };

        if let Some(manager) = router(window, cx) {
            manager.update(cx, |manager, cx| {
                if manager.current_path() != path
                    && let Err(error) = manager.navigate(path, cx)
                {
                    eprintln!("{error}");
                }
            });
        }
    }

    pub(super) fn dock_button(
        self,
        size: Pixels,
        color: Rgba,
        hover_color: Option<Rgba>,
        label: SharedString,
    ) -> impl IntoElement {
        let origin_bounds = Rc::new(Cell::new(None));
        let click_bounds = Rc::clone(&origin_bounds);
        let btn = Button::new(self.key())
            .group(self.key())
            .accessibility_label(label)
            .size(size)
            .flex_shrink_0()
            .rounded(px(12.0))
            .cursor_pointer()
            .tooltip(move |_, cx| {
                let label = cx.lang().get(self.key());
                cx.new(|_| ActionTooltip::new(label)).into()
            })
            .on_click(move |_, window, cx| {
                if self == Self::Settings {
                    let surface = MorphSurface::circle(cx.theme().surface_hover(), 36.0);
                    SettingsModal::open_from(
                        SettingsTab::default(),
                        click_bounds.get(),
                        Some(surface),
                        window,
                        cx,
                    );
                } else {
                    self.activate(window, cx);
                }
            })
            .child(
                svg()
                    .path(self.icon())
                    .size(px(19.0))
                    .text_color(color)
                    .when_some(hover_color, |icon, hover_color| {
                        icon.group_hover(self.key(), move |style| style.text_color(hover_color))
                    }),
            );
        morph_origin(origin_bounds, btn)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ItemStateKey {
    interaction: InteractiveState,
    active: bool,
}

pub(super) struct SidebarItem {
    item: NavigationItem,
    interaction: InteractionTransition,
    prev_key: Option<ItemStateKey>,
    curr_key: Option<ItemStateKey>,
    anim_gen: usize,
    _router_sub: Option<Subscription>,
}

impl SidebarItem {
    pub(super) fn new(item: NavigationItem) -> Self {
        Self {
            item,
            interaction: InteractionTransition::default(),
            prev_key: None,
            curr_key: None,
            anim_gen: 0,
            _router_sub: None,
        }
    }

    pub(super) fn id(&self) -> &'static str {
        self.item.key()
    }

    pub(super) fn bind_router(&mut self, manager: &Entity<PageManager>, cx: &mut Context<Self>) {
        self._router_sub = Some(cx.observe(manager, |_, _, cx| cx.notify()));
    }

    fn text_color_for(&self, key: ItemStateKey, cx: &App) -> Hsla {
        let theme = cx.theme();
        let accent = Hsla::from(theme.accent());

        if key.active {
            return accent;
        }

        match key.interaction {
            InteractiveState::Idle => Hsla::from(theme.color_muted()),
            InteractiveState::Hovered => Hsla::from(theme.color()),
            InteractiveState::Pressed => accent.opacity(0.85),
        }
    }

    fn build_row(
        text_color: Hsla,
        label: SharedString,
        is_active: bool,
        unread: usize,
        accent: Hsla,
    ) -> Div {
        div()
            .w_full()
            .h(px(42.0))
            .px(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_family("Dancing Script")
                    .text_size(px(21.0))
                    .line_height(px(26.0))
                    .font_weight(if is_active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(text_color)
                    .child(label),
            )
            .when(unread > 0, |row| {
                row.child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded_full()
                        .bg(accent.opacity(0.18))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(accent)
                        .child(if unread > 99 {
                            "99+".to_string()
                        } else {
                            unread.to_string()
                        }),
                )
            })
    }
}

impl Render for SidebarItem {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_active = NavigationItem::active(window, cx) == Some(self.item);

        let (_, curr_state) = self.interaction.states();
        let next_key = ItemStateKey {
            interaction: if is_active {
                InteractiveState::Idle
            } else {
                curr_state
            },
            active: is_active,
        };

        match self.curr_key {
            None => {
                self.prev_key = Some(next_key);
                self.curr_key = Some(next_key);
            }
            Some(curr) if curr != next_key => {
                self.prev_key = Some(curr);
                self.curr_key = Some(next_key);
                self.anim_gen += 1;
            }
            Some(_) => {}
        }

        let from = self.text_color_for(self.prev_key.unwrap_or(next_key), cx);
        let to = self.text_color_for(next_key, cx);
        let label = self.item.label(cx);
        let generation = self.anim_gen;
        let accent = Hsla::from(cx.theme().accent());
        let unread = if self.item == NavigationItem::Notifications {
            cx.notifications().read(cx).unread_count()
        } else {
            0
        };

        let visual_el = if generation == 0 {
            Self::build_row(to, label, is_active, unread, accent).into_any_element()
        } else {
            div()
                .w_full()
                .with_animation(
                    ElementId::Name(format!("{}-anim-{generation}", self.item.key()).into()),
                    Animation::new(Duration::from_millis(220))
                        .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                    move |el, delta| {
                        let text_color = lerp_hsla(from, to, delta);
                        el.child(Self::build_row(
                            text_color,
                            label.clone(),
                            is_active,
                            unread,
                            accent,
                        ))
                    },
                )
                .into_any_element()
        };

        let item = self.item;
        let origin_bounds = Rc::new(Cell::new(None));
        let click_bounds = Rc::clone(&origin_bounds);
        div()
            .id(self.item.key())
            .w_full()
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
                if item == NavigationItem::Settings {
                    let surface =
                        MorphSurface::card(cx.theme().bg_hover(), transparent_black(), 12.0);
                    SettingsModal::open_from(
                        SettingsTab::default(),
                        click_bounds.get(),
                        Some(surface),
                        window,
                        cx,
                    );
                } else {
                    item.activate(window, cx);
                }
            })
            .child(morph_origin(origin_bounds, visual_el))
    }
}
