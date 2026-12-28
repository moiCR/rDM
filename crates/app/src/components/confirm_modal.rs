use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, AppContext, Context, ElementId, Entity, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{
    components::{
        button::TextButton,
        morph_component::MorphHandle,
        transition::{InteractionTransition, InteractiveState, lerp_hsla},
    },
    lang::ActiveLang,
    theme::ActiveTheme,
};

type ConfirmCallback = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct ConfirmModal {
    title: SharedString,
    message: SharedString,
    cancel_btn: Entity<TextButton>,
    confirm_btn: Entity<ConfirmActionButton>,
}

impl ConfirmModal {
    pub fn new(
        title: impl Into<SharedString>,
        message: impl Into<SharedString>,
        confirm_label: impl Into<SharedString>,
        danger: bool,
        morph: MorphHandle,
        on_confirm: impl Fn(&mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let cancel_morph = morph.clone();
        let cancel_label = cx.lang().get("common.cancel");
        let cancel_btn = cx.new(|_| {
            TextButton::new("confirm-modal-cancel", cancel_label).on_click(move |_, cx| {
                cancel_morph.close(cx);
            })
        });

        let confirm_label = confirm_label.into();
        let confirm_morph = morph;
        let on_confirm: ConfirmCallback = Rc::new(on_confirm);
        let confirm_btn = cx.new(|_| {
            ConfirmActionButton::new("confirm-modal-action", confirm_label, danger).on_click(
                move |window, cx| {
                    confirm_morph.close(cx);
                    on_confirm(window, cx);
                },
            )
        });

        Self {
            title: title.into(),
            message: message.into(),
            cancel_btn,
            confirm_btn,
        }
    }
}

impl Render for ConfirmModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .w(px(268.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.color())
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.color_muted())
                    .child(self.message.clone()),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap_3()
                    .pt_2()
                    .child(self.cancel_btn.clone())
                    .child(self.confirm_btn.clone()),
            )
    }
}

struct ConfirmActionButton {
    id: &'static str,
    label: SharedString,
    danger: bool,
    interaction: InteractionTransition,
    prev_state: Option<InteractiveState>,
    curr_state: InteractiveState,
    anim_gen: usize,
    on_click: Option<ConfirmCallback>,
}

impl ConfirmActionButton {
    fn new(id: &'static str, label: SharedString, danger: bool) -> Self {
        Self {
            id,
            label,
            danger,
            interaction: InteractionTransition::default(),
            prev_state: None,
            curr_state: InteractiveState::Idle,
            anim_gen: 0,
            on_click: None,
        }
    }

    fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    fn bg_for(&self, state: InteractiveState, cx: &App) -> Hsla {
        let theme = cx.theme();
        let base = if self.danger {
            Hsla::from(theme.danger())
        } else {
            Hsla::from(theme.accent())
        };
        match state {
            InteractiveState::Idle => base,
            InteractiveState::Hovered => base.opacity(0.88),
            InteractiveState::Pressed => base.opacity(0.76),
        }
    }
}

impl Render for ConfirmActionButton {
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

        let from_bg = self.bg_for(self.prev_state.unwrap_or(next_state), cx);
        let to_bg = self.bg_for(next_state, cx);
        let fg = cx.theme().accent_fg();
        let generation = self.anim_gen;
        let label = self.label.clone();
        let on_click = self.on_click.clone();

        let visual_box = div()
            .h(px(32.))
            .px(px(14.))
            .rounded_xl()
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(fg)
            .child(label);

        let visual_el = if generation == 0 {
            visual_box.bg(to_bg).into_any_element()
        } else {
            visual_box
                .with_animation(
                    ElementId::Name(format!("{}-anim-{generation}", self.id).into()),
                    Animation::new(Duration::from_millis(180))
                        .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                    move |el, delta| el.bg(lerp_hsla(from_bg, to_bg, delta)),
                )
                .into_any_element()
        };

        div()
            .id(self.id)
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
                if let Some(handler) = &on_click {
                    handler(window, cx);
                }
            })
            .child(visual_el)
    }
}
