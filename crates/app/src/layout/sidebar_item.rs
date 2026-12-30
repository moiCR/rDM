use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::base::Button;
use gpui_pages::{PageManager, router};

use crate::{
    components::{
        ActionTooltip,
        morph_component::{MorphSurface, morph_origin},
        transition::{InteractionTransition, InteractiveState, lerp_f32, lerp_hsla},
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

#[derive(Clone, Copy)]
struct SidebarVisual {
    bg: Hsla,
    text: Hsla,
    icon: Hsla,
    indicator_bg: Hsla,
    indicator_h: f32,
}

impl SidebarVisual {
    fn lerp(from: Self, to: Self, t: f32) -> Self {
        Self {
            bg: lerp_hsla(from.bg, to.bg, t),
            text: lerp_hsla(from.text, to.text, t),
            icon: lerp_hsla(from.icon, to.icon, t),
            indicator_bg: lerp_hsla(from.indicator_bg, to.indicator_bg, t),
            indicator_h: lerp_f32(from.indicator_h, to.indicator_h, t),
        }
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

    fn visual_for(&self, key: ItemStateKey, cx: &App) -> SidebarVisual {
        let theme = cx.theme();
        let is_dark = cx.is_dark();

        if key.active {
            return SidebarVisual {
                bg: Hsla::from(theme.bg_active()).opacity(if is_dark { 0.72 } else { 0.55 }),
                text: Hsla::from(theme.color()),
                icon: Hsla::from(theme.color_alt()),
                indicator_bg: Hsla::from(theme.accent()),
                indicator_h: 18.0,
            };
        }

        match key.interaction {
            InteractiveState::Idle => SidebarVisual {
                bg: transparent_black(),
                text: Hsla::from(theme.color_muted()),
                icon: Hsla::from(theme.color_muted()).opacity(0.85),
                indicator_bg: Hsla::from(theme.accent()).opacity(0.0),
                indicator_h: 0.0,
            },
            InteractiveState::Hovered => SidebarVisual {
                bg: Hsla::from(theme.bg_hover()).opacity(if is_dark { 0.55 } else { 0.75 }),
                text: Hsla::from(theme.color()),
                icon: Hsla::from(theme.color()),
                indicator_bg: Hsla::from(theme.accent()).opacity(0.0),
                indicator_h: 0.0,
            },
            InteractiveState::Pressed => SidebarVisual {
                bg: Hsla::from(theme.bg_active()).opacity(if is_dark { 0.70 } else { 0.60 }),
                text: Hsla::from(theme.color()),
                icon: Hsla::from(theme.color()),
                indicator_bg: Hsla::from(theme.accent()).opacity(0.45),
                indicator_h: 6.0,
            },
        }
    }

    fn build_row(
        visual: SidebarVisual,
        icon_path: &'static str,
        label: SharedString,
        is_active: bool,
        unread: usize,
        accent: Hsla,
    ) -> Div {
        div()
            .relative()
            .w_full()
            .h(px(40.0))
            .px(px(12.0))
            .rounded(px(12.0))
            .bg(visual.bg)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px((40.0 - visual.indicator_h) * 0.5))
                    .w(px(3.0))
                    .h(px(visual.indicator_h))
                    .rounded_full()
                    .bg(visual.indicator_bg),
            )
            .child(
                svg()
                    .path(icon_path)
                    .size(px(17.0))
                    .flex_shrink_0()
                    .text_color(visual.icon),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(if is_active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(visual.text)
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

        let from = self.visual_for(self.prev_key.unwrap_or(next_key), cx);
        let to = self.visual_for(next_key, cx);
        let label = self.item.label(cx);
        let icon_path = self.item.icon();
        let generation = self.anim_gen;
        let accent = Hsla::from(cx.theme().accent());
        let unread = if self.item == NavigationItem::Notifications {
            cx.notifications().read(cx).unread_count()
        } else {
            0
        };

        let visual_el = if generation == 0 {
            Self::build_row(to, icon_path, label, is_active, unread, accent).into_any_element()
        } else {
            div()
                .w_full()
                .with_animation(
                    ElementId::Name(format!("{}-anim-{generation}", self.item.key()).into()),
                    Animation::new(Duration::from_millis(220))
                        .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                    move |el, delta| {
                        let visual = SidebarVisual::lerp(from, to, delta);
                        el.child(Self::build_row(
                            visual,
                            icon_path,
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
