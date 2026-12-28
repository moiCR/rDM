use std::time::Duration;

use gpui::*;
pub use gpui_kit::component::input::{
    Input, InputContent, InputContentType, InputEditsEvent, InputEvent, InputState, NumberInput,
    NumberInputEvent, NumberStep, StepAction,
};

use crate::{
    components::transition::{StateTransition, lerp_hsla},
    theme::ActiveTheme,
};

pub fn themed_input(state: &Entity<InputState>, cx: &App) -> Input {
    let input = Input::new(state);
    if let Some(background) = cx.theme().input_background() {
        input.bg(background)
    } else {
        input
    }
}

#[derive(IntoElement)]
pub struct TextInput {
    id: ElementId,
    state: Entity<InputState>,
    placeholder: Option<SharedString>,
    cleanable: bool,
    width: Option<Pixels>,
    height: Pixels,
    rounded: Pixels,
    bg: Option<Rgba>,
    border_color: Option<Rgba>,
    text_color: Option<Rgba>,
    disabled: bool,
}

impl TextInput {
    pub fn new(id: impl Into<ElementId>, state: &Entity<InputState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            placeholder: None,
            cleanable: false,
            width: None,
            height: px(36.0),
            rounded: px(24.0),
            bg: None,
            border_color: None,
            text_color: None,
            disabled: false,
        }
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    pub fn cleanable(mut self, cleanable: bool) -> Self {
        self.cleanable = cleanable;
        self
    }

    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = Some(width.into());
        self
    }

    pub fn height(mut self, height: impl Into<Pixels>) -> Self {
        self.height = height.into();
        self
    }

    pub fn rounded(mut self, rounded: impl Into<Pixels>) -> Self {
        self.rounded = rounded.into();
        self
    }

    pub fn bg(mut self, bg: impl Into<Rgba>) -> Self {
        self.bg = Some(bg.into());
        self
    }

    pub fn border_color(mut self, border_color: impl Into<Rgba>) -> Self {
        self.border_color = Some(border_color.into());
        self
    }

    pub fn text_color(mut self, text_color: impl Into<Rgba>) -> Self {
        self.text_color = Some(text_color.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for TextInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let bg = self
            .bg
            .or_else(|| theme.input_background())
            .unwrap_or_else(|| theme.surface());
        let idle_border = Hsla::from(self.border_color.unwrap_or_else(|| theme.border()));
        let active_border = Hsla::from(theme.border_focus());
        let text_color = self.text_color.unwrap_or_else(|| theme.text_color());
        let is_focused = self.state.read(cx).focus_handle(cx).is_focused(window);

        let focus_state = window.use_keyed_state(
            ElementId::Name(format!("text-input-focus-{}", self.id).into()),
            cx,
            |_, _| StateTransition::default(),
        );
        let focus_gen = focus_state.update(cx, |s, _| {
            s.sync(is_focused);
            s.generation()
        });
        let (from_border, to_border) = if is_focused {
            (idle_border, active_border)
        } else {
            (active_border, idle_border)
        };
        let (border_w, pad_x) = if is_focused {
            (px(2.0), px(11.0))
        } else {
            (px(1.0), px(12.0))
        };

        if let Some(placeholder) = self.placeholder {
            self.state.update(cx, |s, cx| {
                s.set_placeholder(placeholder, window, cx);
            });
        }

        let input_id = self.id.clone();
        let mut input = Input::new(&self.state)
            .id(self.id)
            .appearance(false)
            .text_size(px(13.0))
            .text_color(text_color)
            .w_full()
            .h_full()
            .flex_1();

        if self.cleanable {
            input = input.cleanable(true);
        }

        let mut container = div()
            .flex()
            .items_center()
            .px(pad_x)
            .h(self.height)
            .rounded(self.rounded)
            .bg(bg)
            .border(border_w)
            .overflow_hidden()
            .child(input);

        if let Some(w) = self.width {
            container = container.w(w);
        } else {
            container = container.w_full();
        }

        if focus_gen == 0 {
            container.border_color(to_border).into_any_element()
        } else {
            container
                .with_animation(
                    ElementId::Name(format!("text-input-anim-{input_id}-{focus_gen}").into()),
                    Animation::new(Duration::from_millis(220)),
                    move |el, delta| el.border_color(lerp_hsla(from_border, to_border, delta)),
                )
                .into_any_element()
        }
    }
}
