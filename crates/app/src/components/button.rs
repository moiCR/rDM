use std::rc::Rc;
use std::time::Duration;

use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::base::{Disableable, Selectable};
pub use gpui_kit::component::button::{
    Button, ButtonCustomVariant, ButtonRounded, ButtonVariant, ButtonVariants,
};

use super::tooltip::ActionTooltip;
use crate::{
    components::transition::{InteractionTransition, InteractiveState, lerp_hsla},
    theme::ActiveTheme,
};

pub type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
pub type ActionHandler = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct PrimaryButton {
    id: SharedString,
    label: SharedString,
    height: f32,
    disabled: bool,
    is_danger: bool,
    interaction: InteractionTransition,
    on_click: Option<ActionHandler>,
}

impl PrimaryButton {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            height: 40.0,
            disabled: false,
            is_danger: false,
            interaction: InteractionTransition::default(),
            on_click: None,
        }
    }

    pub fn danger(mut self) -> Self {
        self.is_danger = true;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        let next = label.into();
        if self.label != next {
            self.label = next;
            cx.notify();
        }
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

    pub fn reset_interaction(&mut self, cx: &mut Context<Self>) {
        if self.interaction.reset() {
            cx.notify();
        }
    }

    fn bg_for(&self, state: InteractiveState, cx: &App) -> Hsla {
        let theme = cx.theme();
        if self.is_danger {
            let base = Hsla::from(theme.danger());
            return match state {
                InteractiveState::Idle => base,
                InteractiveState::Hovered => base.opacity(0.88),
                InteractiveState::Pressed => base.opacity(0.75),
            };
        }
        match state {
            InteractiveState::Idle => Hsla::from(theme.accent()),
            InteractiveState::Hovered => Hsla::from(theme.accent_hover()),
            InteractiveState::Pressed => Hsla::from(theme.accent()).opacity(0.85),
        }
    }
}

impl Render for PrimaryButton {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (prev_state, curr_state) = self.interaction.states();
        let from_bg = self.bg_for(prev_state, cx);
        let to_bg = self.bg_for(curr_state, cx);
        let generation = self.interaction.generation();
        let text_color = if self.is_danger {
            gpui_kit::component::ActiveTheme::theme(&**cx).button_danger_foreground
        } else {
            cx.theme().accent_fg().into()
        };
        let disabled = self.disabled;
        let on_click = self.on_click.clone();

        let visual_box = div()
            .w_full()
            .h(px(self.height))
            .px(px(16.))
            .rounded_xl()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(text_color)
            .child(self.label.clone());

        let visual_box = if disabled {
            visual_box.opacity(0.55)
        } else {
            visual_box
        };

        let visual_el = if generation == 0 {
            visual_box.bg(to_bg).into_any_element()
        } else {
            visual_box
                .with_animation(
                    ElementId::Name(format!("{}-anim-{generation}", self.id).into()),
                    Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
                    move |el, delta| el.bg(lerp_hsla(from_bg, to_bg, delta)),
                )
                .into_any_element()
        };

        let outer = div().id(ElementId::Name(self.id.clone())).w_full();
        let outer = if disabled {
            outer.cursor_default()
        } else {
            outer.cursor_pointer()
        };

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

pub struct TextButton {
    id: SharedString,
    label: SharedString,
    disabled: bool,
    is_danger: bool,
    interaction: InteractionTransition,
    on_click: Option<ActionHandler>,
}

impl TextButton {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            disabled: false,
            is_danger: false,
            interaction: InteractionTransition::default(),
            on_click: None,
        }
    }

    pub fn danger(mut self) -> Self {
        self.is_danger = true;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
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

    pub fn reset_interaction(&mut self, cx: &mut Context<Self>) {
        if self.interaction.reset() {
            cx.notify();
        }
    }

    fn color_for(&self, state: InteractiveState, cx: &App) -> Hsla {
        let theme = cx.theme();
        if self.is_danger {
            let base = Hsla::from(theme.danger());
            return match state {
                InteractiveState::Idle => base.opacity(0.85),
                InteractiveState::Hovered => base,
                InteractiveState::Pressed => base.opacity(0.68),
            };
        }
        match state {
            InteractiveState::Idle => Hsla::from(theme.color_muted()),
            InteractiveState::Hovered => Hsla::from(theme.color()),
            InteractiveState::Pressed => Hsla::from(theme.color_alt()),
        }
    }
}

impl Render for TextButton {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (prev_state, curr_state) = self.interaction.states();
        let from_color = self.color_for(prev_state, cx);
        let to_color = self.color_for(curr_state, cx);
        let generation = self.interaction.generation();
        let disabled = self.disabled;
        let on_click = self.on_click.clone();

        let visual_box = div()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .child(self.label.clone());

        let visual_box = if disabled {
            visual_box.opacity(0.5)
        } else {
            visual_box
        };

        let visual_el = if generation == 0 {
            visual_box.text_color(to_color).into_any_element()
        } else {
            visual_box
                .with_animation(
                    ElementId::Name(format!("{}-anim-{generation}", self.id).into()),
                    Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
                    move |el, delta| el.text_color(lerp_hsla(from_color, to_color, delta)),
                )
                .into_any_element()
        };

        let outer = div().id(ElementId::Name(self.id.clone()));
        let outer = if disabled {
            outer.cursor_default()
        } else {
            outer.cursor_pointer()
        };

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

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon_path: SharedString,
    width: Option<Pixels>,
    height: Option<Pixels>,
    size: Pixels,
    icon_size: Pixels,
    rounded: ButtonRounded,
    tooltip: Option<SharedString>,
    shortcut: Option<SharedString>,
    color: Option<Rgba>,
    background: Option<Rgba>,
    hover_bg: Option<Rgba>,
    on_click: Option<ClickHandler>,
    selected: bool,
    disabled: bool,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon_path: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon_path: icon_path.into(),
            width: None,
            height: None,
            size: px(32.0),
            icon_size: px(16.0),
            rounded: ButtonRounded::Size(px(8.0)),
            tooltip: None,
            shortcut: None,
            color: None,
            background: None,
            hover_bg: None,
            on_click: None,
            selected: false,
            disabled: false,
        }
    }

    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = size.into();
        self
    }

    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = Some(width.into());
        self
    }

    pub fn height(mut self, height: impl Into<Pixels>) -> Self {
        self.height = Some(height.into());
        self
    }

    pub fn icon_size(mut self, icon_size: impl Into<Pixels>) -> Self {
        self.icon_size = icon_size.into();
        self
    }

    pub fn rounded(mut self, rounded: impl Into<ButtonRounded>) -> Self {
        self.rounded = rounded.into();
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn color(mut self, color: impl Into<Rgba>) -> Self {
        self.color = Some(color.into());
        self
    }

    pub fn background(mut self, background: Rgba) -> Self {
        self.background = Some(background);
        self
    }

    pub fn hover_bg(mut self, hover_bg: impl Into<Rgba>) -> Self {
        self.hover_bg = Some(hover_bg.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Selectable for IconButton {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl Disableable for IconButton {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let text_muted = cx.theme().text_muted();
        let text_color = cx.theme().text_color();
        let surface_hover = self.hover_bg.unwrap_or_else(|| cx.theme().surface_hover());
        let icon_color = self.color.unwrap_or(text_muted);
        let state_key = ElementId::Name(format!("icon-btn-state-{}", self.id).into());
        let interaction =
            window.use_keyed_state(state_key, cx, |_, _| InteractionTransition::default());
        let (prev_state, curr_state) = interaction.read(cx).states();
        let anim_gen = interaction.read(cx).generation();
        let is_anim = anim_gen > 0
            && interaction
                .read(cx)
                .is_animating(Duration::from_millis(160));

        let rounding = match self.rounded {
            ButtonRounded::None => px(0.0),
            ButtonRounded::Small => px(4.0),
            ButtonRounded::Medium => px(8.0),
            ButtonRounded::Large => px(12.0),
            ButtonRounded::Size(px) => px,
        };

        let tooltip_label = self.tooltip;
        let tooltip_shortcut = self.shortcut;
        let is_disabled = self.disabled;
        let is_selected = self.selected;
        let base_bg = self
            .background
            .map(Hsla::from)
            .unwrap_or_else(transparent_black);
        let hover_bg = Hsla::from(surface_hover);
        let pressed_bg = hover_bg.opacity(0.78);
        let idle_fg = Hsla::from(icon_color);
        let active_fg = Hsla::from(text_color);

        let colors_for = |state: InteractiveState| -> (Hsla, Hsla) {
            if is_selected {
                return (hover_bg, active_fg);
            }
            if is_disabled {
                return (base_bg, idle_fg);
            }
            match state {
                InteractiveState::Idle => (base_bg, idle_fg),
                InteractiveState::Hovered => (hover_bg, active_fg),
                InteractiveState::Pressed => (pressed_bg, active_fg),
            }
        };

        let (from_bg, from_fg) = colors_for(prev_state);
        let (to_bg, to_fg) = colors_for(curr_state);

        let w = self.width.unwrap_or(self.size);
        let h = self.height.unwrap_or(self.size);
        let icon_path = self.icon_path;
        let icon_size = self.icon_size;
        let id = self.id;

        let visual = if !is_anim {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(rounding)
                .bg(to_bg)
                .when(is_selected, |this| this.border_1().border_color(text_color))
                .child(
                    svg()
                        .path(icon_path)
                        .w(icon_size)
                        .h(icon_size)
                        .text_color(to_fg),
                )
                .into_any_element()
        } else {
            div()
                .size_full()
                .with_animation(
                    ElementId::Name(format!("icon-btn-anim-{id}-{anim_gen}").into()),
                    Animation::new(Duration::from_millis(160))
                        .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                    move |el, delta| {
                        el.flex()
                            .items_center()
                            .justify_center()
                            .rounded(rounding)
                            .bg(lerp_hsla(from_bg, to_bg, delta))
                            .when(is_selected, |this| this.border_1().border_color(text_color))
                            .child(
                                svg()
                                    .path(icon_path.clone())
                                    .w(icon_size)
                                    .h(icon_size)
                                    .text_color(lerp_hsla(from_fg, to_fg, delta)),
                            )
                    },
                )
                .into_any_element()
        };

        let mut el = div()
            .id(id)
            .w(w)
            .h(h)
            .rounded(rounding)
            .when(!is_disabled, |this| this.cursor_pointer())
            .when(is_disabled, |this| this.opacity(0.4).cursor_not_allowed())
            .child(visual);

        if !is_disabled {
            let hover_state = interaction.clone();
            let down_state = interaction.clone();
            let up_state = interaction.clone();
            let out_state = interaction;
            el = el
                .on_hover(move |hovered: &bool, _window, cx| {
                    hover_state.update(cx, |s, cx| {
                        if s.set_hovered(*hovered) {
                            cx.notify();
                        }
                    });
                })
                .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
                    down_state.update(cx, |s, cx| {
                        if s.set_pressed(true) {
                            cx.notify();
                        }
                    });
                })
                .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                    up_state.update(cx, |s, cx| {
                        if s.set_pressed(false) {
                            cx.notify();
                        }
                    });
                })
                .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                    out_state.update(cx, |s, cx| {
                        if s.set_pressed(false) {
                            cx.notify();
                        }
                    });
                });

            if let Some(on_click) = self.on_click {
                el = el.on_click(move |e, window, cx| {
                    on_click(e, window, cx);
                });
            }
        }

        if let Some(label) = tooltip_label {
            el = el.tooltip(move |_, cx| {
                let mut tip = ActionTooltip::new(label.clone());
                if let Some(ref sc) = tooltip_shortcut {
                    tip = tip.shortcut(sc.clone());
                }
                cx.new(|_| tip).into()
            });
        }

        el
    }
}
