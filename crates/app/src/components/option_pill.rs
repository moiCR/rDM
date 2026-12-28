use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, ElementId, FontWeight, Hsla, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Window, div, px,
};

use crate::{
    components::{
        button::ActionHandler,
        transition::{InteractionTransition, InteractiveState, lerp_hsla},
    },
    theme::ActiveTheme,
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct PillKey {
    interaction: InteractiveState,
    selected: bool,
}

#[derive(Clone, Copy)]
struct PillVisual {
    bg: Hsla,
    border: Hsla,
    text: Hsla,
}

impl PillVisual {
    fn lerp(from: Self, to: Self, t: f32) -> Self {
        Self {
            bg: lerp_hsla(from.bg, to.bg, t),
            border: lerp_hsla(from.border, to.border, t),
            text: lerp_hsla(from.text, to.text, t),
        }
    }
}

pub struct OptionPill {
    id: SharedString,
    label: SharedString,
    selected: bool,
    width: Option<f32>,
    height: f32,
    text_px: f32,
    font_family: Option<SharedString>,
    interaction: InteractionTransition,
    prev_key: Option<PillKey>,
    curr_key: PillKey,
    anim_gen: usize,
    on_click: Option<ActionHandler>,
}

impl OptionPill {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        selected: bool,
    ) -> Self {
        let initial_key = PillKey {
            interaction: InteractiveState::Idle,
            selected,
        };
        Self {
            id: id.into(),
            label: label.into(),
            selected,
            width: None,
            height: 36.0,
            text_px: 13.0,
            font_family: None,
            interaction: InteractionTransition::default(),
            prev_key: None,
            curr_key: initial_key,
            anim_gen: 0,
            on_click: None,
        }
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = Some(width);
        self.height = height;
        self
    }

    pub fn text_size(mut self, px_val: f32) -> Self {
        self.text_px = px_val;
        self
    }

    pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn set_selected(&mut self, selected: bool, cx: &mut Context<Self>) {
        if self.selected != selected {
            self.selected = selected;
            cx.notify();
        }
    }

    fn visual_for(&self, key: PillKey, cx: &App) -> PillVisual {
        let theme = cx.theme();
        if key.selected {
            let accent = Hsla::from(theme.accent());
            let bg = match key.interaction {
                InteractiveState::Idle => accent.opacity(if cx.is_dark() { 0.22 } else { 0.14 }),
                InteractiveState::Hovered => accent.opacity(if cx.is_dark() { 0.28 } else { 0.19 }),
                InteractiveState::Pressed => accent.opacity(if cx.is_dark() { 0.18 } else { 0.12 }),
            };
            PillVisual {
                bg,
                border: accent,
                text: Hsla::from(theme.color()),
            }
        } else {
            match key.interaction {
                InteractiveState::Idle => PillVisual {
                    bg: Hsla::from(theme.bg_alt()),
                    border: Hsla::from(theme.border()),
                    text: Hsla::from(theme.color_muted()),
                },
                InteractiveState::Hovered => PillVisual {
                    bg: Hsla::from(theme.bg_hover()),
                    border: Hsla::from(theme.border_focus()).opacity(0.65),
                    text: Hsla::from(theme.color()),
                },
                InteractiveState::Pressed => PillVisual {
                    bg: Hsla::from(theme.bg_active()),
                    border: Hsla::from(theme.border_focus()),
                    text: Hsla::from(theme.color()),
                },
            }
        }
    }

    fn build_surface(&self, visual: PillVisual) -> gpui::Div {
        let mut el = div()
            .h(px(self.height))
            .rounded_xl()
            .border_1()
            .bg(visual.bg)
            .border_color(visual.border)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(self.text_px))
            .font_weight(FontWeight::MEDIUM)
            .text_color(visual.text)
            .child(self.label.clone());

        if let Some(family) = &self.font_family {
            el = el.font_family(family.clone());
        }
        if let Some(w) = self.width {
            el = el.w(px(w));
        } else {
            el = el.w_full().px(px(14.));
        }
        el
    }
}

impl Render for OptionPill {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_, interaction) = self.interaction.states();
        let next_key = PillKey {
            interaction,
            selected: self.selected,
        };

        if self.prev_key.is_none() {
            self.prev_key = Some(next_key);
            self.curr_key = next_key;
        } else if self.curr_key != next_key {
            self.prev_key = Some(self.curr_key);
            self.curr_key = next_key;
            self.anim_gen += 1;
        }

        let from = self.visual_for(self.prev_key.unwrap_or(next_key), cx);
        let to = self.visual_for(next_key, cx);
        let generation = self.anim_gen;
        let on_click = self.on_click.clone();

        let base = self.build_surface(to);
        let visual_el = if generation == 0 {
            base.into_any_element()
        } else {
            let label = self.label.clone();
            let width = self.width;
            let height = self.height;
            let text_px = self.text_px;
            let font_family = self.font_family.clone();
            div()
                .with_animation(
                    ElementId::Name(format!("{}-anim-{generation}", self.id).into()),
                    Animation::new(Duration::from_millis(180))
                        .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                    move |el, delta| {
                        let visual = PillVisual::lerp(from, to, delta);
                        let mut surface = div()
                            .h(px(height))
                            .rounded_xl()
                            .border_1()
                            .bg(visual.bg)
                            .border_color(visual.border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(text_px))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(visual.text)
                            .child(label.clone());
                        if let Some(family) = &font_family {
                            surface = surface.font_family(family.clone());
                        }
                        if let Some(w) = width {
                            surface = surface.w(px(w));
                        } else {
                            surface = surface.w_full().px(px(14.));
                        }
                        el.child(surface)
                    },
                )
                .into_any_element()
        };

        let mut outer = div().id(ElementId::Name(self.id.clone())).cursor_pointer();
        if self.width.is_none() {
            outer = outer.flex_1();
        }

        outer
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
                if let Some(handler) = &on_click {
                    handler(window, cx);
                }
            })
            .child(visual_el)
    }
}
