use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, ElementId, Entity, Focusable, Hsla, IntoElement, ParentElement,
    SharedString, Styled, Window, div, px,
};
use gpui_kit::component::input::{Input, InputState};

pub use crate::components::transition::StateTransition as FocusTransition;
use crate::{components::transition::lerp_hsla, theme::ActiveTheme};

pub fn styled_field(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    state: &Entity<InputState>,
    focus: &mut FocusTransition,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let id = id.into();
    let is_focused = state.read(cx).focus_handle(cx).is_focused(window);
    focus.sync(is_focused);

    let theme = cx.theme();
    let idle = Hsla::from(theme.border());
    let active = Hsla::from(theme.border_focus());
    let (from, to) = if is_focused {
        (idle, active)
    } else {
        (active, idle)
    };

    let input = Input::new(state)
        .appearance(false)
        .h(px(22.))
        .px_0()
        .py_0()
        .text_sm()
        .text_color(theme.color());

    let (border_w, pad_x, pad_y) = if is_focused {
        (px(2.), px(13.), px(7.))
    } else {
        (px(1.), px(14.), px(8.))
    };

    let container = div()
        .w_full()
        .flex()
        .flex_col()
        .gap_1()
        .px(pad_x)
        .py(pad_y)
        .border(border_w)
        .rounded_xl()
        .bg(theme.bg_elevated())
        .child(
            div()
                .text_xs()
                .text_color(theme.color_muted())
                .child(label.into()),
        )
        .child(input);

    if focus.generation() == 0 {
        container.border_color(to).into_any_element()
    } else {
        container
            .with_animation(
                ElementId::Name(format!("{id}-focus-{}", focus.generation()).into()),
                Animation::new(Duration::from_millis(260)),
                move |el, delta| el.border_color(lerp_hsla(from, to, delta)),
            )
            .into_any_element()
    }
}

pub fn compact_field(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    state: &Entity<InputState>,
    focus: &mut FocusTransition,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let id = id.into();
    let is_focused = state.read(cx).focus_handle(cx).is_focused(window);
    focus.sync(is_focused);

    let theme = cx.theme();
    let idle = Hsla::from(theme.border()).opacity(0.75);
    let active = Hsla::from(theme.border_focus());
    let (from, to) = if is_focused {
        (idle, active)
    } else {
        (active, idle)
    };

    let input = Input::new(state)
        .appearance(false)
        .h(px(18.))
        .px_0()
        .py_0()
        .text_size(px(13.))
        .text_color(theme.color());

    let (border_w, pad_x, pad_y) = if is_focused {
        (px(2.), px(11.), px(7.))
    } else {
        (px(1.), px(12.), px(8.))
    };

    let container = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(2.))
        .px(pad_x)
        .py(pad_y)
        .border(border_w)
        .rounded(px(14.))
        .bg(theme.bg_elevated())
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.color_muted())
                .child(label.into()),
        )
        .child(input);

    if focus.generation() == 0 {
        container.border_color(to).into_any_element()
    } else {
        container
            .with_animation(
                ElementId::Name(format!("{id}-compact-focus-{}", focus.generation()).into()),
                Animation::new(Duration::from_millis(260)),
                move |el, delta| el.border_color(lerp_hsla(from, to, delta)),
            )
            .into_any_element()
    }
}
