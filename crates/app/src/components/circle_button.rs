use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, AppContext, Context, ElementId, Hsla, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Window, div, px, svg, transparent_black,
};

use crate::{
    components::{
        button::ActionHandler,
        tooltip::ActionTooltip,
        transition::{InteractionTransition, InteractiveState, lerp_f32, lerp_hsla},
    },
    theme::ActiveTheme,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CircleButtonTone {
    #[default]
    Accent,
    Elevated,
    Subtle,
    Ghost,
    DangerGhost,
}

#[derive(Clone, Copy)]
struct CircleVisual {
    bg: Hsla,
    icon: Hsla,
    size: f32,
}

impl CircleVisual {
    fn lerp(from: Self, to: Self, t: f32) -> Self {
        Self {
            bg: lerp_hsla(from.bg, to.bg, t),
            icon: lerp_hsla(from.icon, to.icon, t),
            size: lerp_f32(from.size, to.size, t),
        }
    }
}

pub struct CircleActionButton {
    id: SharedString,
    icon_path: &'static str,
    tone: CircleButtonTone,
    base_size: f32,
    icon_size: f32,
    tooltip: Option<SharedString>,
    disabled: bool,
    interaction: InteractionTransition,
    prev_state: Option<InteractiveState>,
    curr_state: InteractiveState,
    anim_gen: usize,
    on_click: Option<ActionHandler>,
}

impl CircleActionButton {
    pub fn new(id: impl Into<SharedString>, icon_path: &'static str) -> Self {
        Self {
            id: id.into(),
            icon_path,
            tone: CircleButtonTone::Accent,
            base_size: 52.0,
            icon_size: 22.0,
            tooltip: None,
            disabled: false,
            interaction: InteractionTransition::default(),
            prev_state: None,
            curr_state: InteractiveState::Idle,
            anim_gen: 0,
            on_click: None,
        }
    }

    pub fn elevated(mut self) -> Self {
        self.tone = CircleButtonTone::Elevated;
        self
    }

    pub fn subtle(mut self) -> Self {
        self.tone = CircleButtonTone::Subtle;
        self
    }

    pub fn ghost(mut self) -> Self {
        self.tone = CircleButtonTone::Ghost;
        self
    }

    pub fn danger_ghost(mut self) -> Self {
        self.tone = CircleButtonTone::DangerGhost;
        self
    }

    pub fn compact(mut self, diameter: f32, icon_size: f32) -> Self {
        self.base_size = diameter;
        self.icon_size = icon_size;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            if disabled {
                self.interaction.set_hovered(false);
            }
            cx.notify();
        }
    }

    pub fn sync(&mut self, icon_path: &'static str, tooltip: SharedString, disabled: bool) {
        self.icon_path = icon_path;
        self.tooltip = Some(tooltip);
        if self.disabled != disabled {
            self.disabled = disabled;
            if disabled {
                self.interaction.set_hovered(false);
                self.interaction.set_pressed(false);
            }
        }
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn reset_interaction(&mut self, cx: &mut Context<Self>) {
        let changed = self.interaction.reset();
        let state_dirty = self.prev_state != Some(InteractiveState::Idle)
            || self.curr_state != InteractiveState::Idle
            || self.anim_gen != 0;
        self.prev_state = Some(InteractiveState::Idle);
        self.curr_state = InteractiveState::Idle;
        self.anim_gen = 0;
        if changed || state_dirty {
            cx.notify();
        }
    }

    fn size_for(&self, state: InteractiveState) -> f32 {
        let is_default_large = (self.base_size - 52.0).abs() < f32::EPSILON;
        match state {
            InteractiveState::Idle => self.base_size,
            InteractiveState::Hovered => {
                if is_default_large {
                    56.0
                } else {
                    self.base_size + 2.0
                }
            }
            InteractiveState::Pressed => {
                if is_default_large {
                    49.0
                } else {
                    (self.base_size - 2.0).max(20.0)
                }
            }
        }
    }

    fn visual_for(&self, state: InteractiveState, cx: &App) -> CircleVisual {
        let theme = cx.theme();
        let size = self.size_for(state);
        let (bg, icon) = match self.tone {
            CircleButtonTone::Accent => match state {
                InteractiveState::Idle => {
                    (Hsla::from(theme.accent()), Hsla::from(theme.accent_fg()))
                }
                InteractiveState::Hovered => (
                    Hsla::from(theme.accent_hover()),
                    Hsla::from(theme.accent_fg()),
                ),
                InteractiveState::Pressed => (
                    Hsla::from(theme.accent()).opacity(0.85),
                    Hsla::from(theme.accent_fg()),
                ),
            },
            CircleButtonTone::Elevated => match state {
                InteractiveState::Idle => (
                    Hsla::from(theme.bg_elevated()),
                    Hsla::from(theme.color_muted()),
                ),
                InteractiveState::Hovered => {
                    (Hsla::from(theme.bg_hover()), Hsla::from(theme.color()))
                }
                InteractiveState::Pressed => {
                    (Hsla::from(theme.bg_active()), Hsla::from(theme.color()))
                }
            },
            CircleButtonTone::Subtle => match state {
                InteractiveState::Idle => {
                    (Hsla::from(theme.bg_alt()), Hsla::from(theme.color_muted()))
                }
                InteractiveState::Hovered => {
                    (Hsla::from(theme.bg_hover()), Hsla::from(theme.color()))
                }
                InteractiveState::Pressed => {
                    (Hsla::from(theme.bg_active()), Hsla::from(theme.color()))
                }
            },
            CircleButtonTone::Ghost => match state {
                InteractiveState::Idle => (transparent_black(), Hsla::from(theme.color_muted())),
                InteractiveState::Hovered => {
                    (Hsla::from(theme.bg_alt()), Hsla::from(theme.color()))
                }
                InteractiveState::Pressed => {
                    (Hsla::from(theme.bg_hover()), Hsla::from(theme.color()))
                }
            },
            CircleButtonTone::DangerGhost => {
                let danger = Hsla::from(theme.danger());
                match state {
                    InteractiveState::Idle => {
                        (transparent_black(), Hsla::from(theme.color_muted()))
                    }
                    InteractiveState::Hovered => (danger.opacity(0.14), danger),
                    InteractiveState::Pressed => (danger.opacity(0.22), danger),
                }
            }
        };

        CircleVisual { bg, icon, size }
    }

    fn build_circle(visual: CircleVisual, icon_path: &'static str, icon_size: f32) -> gpui::Div {
        div()
            .size(px(visual.size))
            .rounded_full()
            .bg(visual.bg)
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icon_path)
                    .size(px(icon_size))
                    .text_color(visual.icon),
            )
    }
}

impl Render for CircleActionButton {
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

        let from = self.visual_for(self.prev_state.unwrap_or(next_state), cx);
        let to = self.visual_for(next_state, cx);
        let generation = self.anim_gen;
        let icon_path = self.icon_path;
        let icon_size = self.icon_size;
        let disabled = self.disabled;
        let outer_size = self.base_size + 4.0;
        let on_click = self.on_click.clone();

        let visual_el =
            if generation == 0 || !self.interaction.is_animating(Duration::from_millis(200)) {
                Self::build_circle(to, icon_path, icon_size).into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .with_animation(
                        ElementId::Name(format!("{}-anim-{generation}", self.id).into()),
                        Animation::new(Duration::from_millis(200))
                            .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                        move |el, delta| {
                            let visual = CircleVisual::lerp(from, to, delta);
                            el.child(Self::build_circle(visual, icon_path, icon_size))
                        },
                    )
                    .into_any_element()
            };

        let mut outer = div()
            .id(ElementId::Name(self.id.clone()))
            .size(px(outer_size))
            .flex()
            .items_center()
            .justify_center();

        if disabled {
            outer = outer.opacity(0.5).cursor_default();
        } else {
            outer = outer.cursor_pointer();
        }

        if let Some(label) = self.tooltip.clone() {
            outer = outer.tooltip(move |_, cx| {
                let label = label.clone();
                cx.new(|_| ActionTooltip::new(label)).into()
            });
        }

        outer
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !this.disabled && this.interaction.set_hovered(*hovered) {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if !this.disabled && this.interaction.set_pressed(true) {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if !this.disabled && this.interaction.set_pressed(false) {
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
                if !disabled && let Some(handler) = &on_click {
                    handler(window, cx);
                }
            })
            .child(visual_el)
    }
}
