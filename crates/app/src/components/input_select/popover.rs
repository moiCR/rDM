use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, AppContext, Context, ElementId, Entity, Focusable, FontWeight,
    Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, svg, transparent_black,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};

use crate::{
    components::{
        circle_button::CircleActionButton,
        input_select::InputSelectMode,
        morph_component::MorphHandle,
        select::SelectOption,
        text_field::FocusTransition,
        transition::{InteractionTransition, InteractiveState, lerp_hsla},
    },
    lang::ActiveLang,
    theme::ActiveTheme,
};

type PickHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

pub(super) struct InputSelectPopover {
    id_prefix: SharedString,
    mode: InputSelectMode,
    width: f32,
    input: Entity<InputState>,
    focus: FocusTransition,
    clear_btn: Entity<CircleActionButton>,
    options: Vec<SelectOption>,
    filtered_options: Vec<SelectOption>,
    selected: Option<SharedString>,
    query: String,
    rows: Vec<Entity<InputSelectRow>>,
    on_pick: PickHandler,
    morph: MorphHandle,
}

impl InputSelectPopover {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        id_prefix: SharedString,
        mode: InputSelectMode,
        width: f32,
        placeholder: SharedString,
        options: Vec<SelectOption>,
        initial_value: Option<SharedString>,
        on_pick: impl Fn(SharedString, &mut Window, &mut App) + 'static,
        morph: MorphHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let on_pick: PickHandler = Rc::new(on_pick);
        let initial_text = match mode {
            InputSelectMode::Returnable => initial_value.clone().unwrap_or_default(),
            InputSelectMode::Normal => SharedString::from(""),
        };

        let input = cx.new(|cx| {
            let state = InputState::new(window, cx).placeholder(placeholder);
            if !initial_text.is_empty() {
                state.default_value(initial_text.clone())
            } else {
                state
            }
        });
        input.read(cx).focus_handle(cx).focus(window, cx);

        let clear_input = input.clone();
        let clear_weak = cx.weak_entity();
        let clear_btn = cx.new(|_| {
            CircleActionButton::new("input-select-clear", "icons/x.svg")
                .ghost()
                .compact(22., 12.)
                .on_click(move |window, cx| {
                    clear_input.update(cx, |state, cx| {
                        state.set_value("", window, cx);
                        state.focus_handle(cx).focus(window, cx);
                    });
                    let _ = clear_weak.update(cx, |this, cx| {
                        this.apply_query(String::new(), window, cx);
                    });
                })
        });

        cx.subscribe_in(
            &input,
            window,
            move |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let next = state.read(cx).value().to_string();
                    this.apply_query(next, window, cx);
                }
                InputEvent::PressEnter { .. } => match this.mode {
                    InputSelectMode::Returnable => {
                        let val = state.read(cx).value().to_string();
                        let cb = Rc::clone(&this.on_pick);
                        let morph = this.morph.clone();
                        cb(SharedString::from(val), window, cx);
                        morph.close(cx);
                    }
                    InputSelectMode::Normal => {
                        if let Some(first) = this.filtered_options.first().cloned() {
                            let cb = Rc::clone(&this.on_pick);
                            let morph = this.morph.clone();
                            cb(first.value, window, cx);
                            morph.close(cx);
                        }
                    }
                },
                InputEvent::Focus | InputEvent::Blur => {
                    cx.notify();
                }
            },
        )
        .detach();

        let query = initial_text.to_string();
        let mut popover = Self {
            id_prefix,
            mode,
            width,
            input,
            focus: FocusTransition::default(),
            clear_btn,
            options,
            filtered_options: Vec::new(),
            selected: initial_value,
            query,
            rows: Vec::new(),
            on_pick,
            morph,
        };
        if popover.mode == InputSelectMode::Normal {
            popover.rebuild_rows(cx);
        }
        popover
    }

    fn apply_query(&mut self, next: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.query == next {
            return;
        }
        self.query = next.clone();
        match self.mode {
            InputSelectMode::Returnable => {
                (self.on_pick)(SharedString::from(next), window, cx);
            }
            InputSelectMode::Normal => {
                self.rebuild_rows(cx);
            }
        }
        cx.notify();
    }

    fn rebuild_rows(&mut self, cx: &mut Context<Self>) {
        let q = self.query.trim().to_lowercase();
        self.filtered_options = self
            .options
            .iter()
            .filter(|opt| {
                if q.is_empty() {
                    return true;
                }
                opt.label.to_lowercase().contains(&q) || opt.value.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();

        let morph = self.morph.clone();
        let on_pick = Rc::clone(&self.on_pick);
        let id_prefix = self.id_prefix.clone();
        self.rows = self
            .filtered_options
            .iter()
            .enumerate()
            .map(|(idx, opt)| {
                let is_selected = self.selected.as_ref() == Some(&opt.value);
                let row_id = SharedString::from(format!("{id_prefix}-row-{idx}"));
                let opt_cloned = opt.clone();
                let pick = Rc::clone(&on_pick);
                let morph_close = morph.clone();
                cx.new(|_| {
                    InputSelectRow::new(row_id, opt_cloned, is_selected, move |val, window, cx| {
                        pick(val, window, cx);
                        morph_close.close(cx);
                    })
                })
            })
            .collect();
    }
}

impl Render for InputSelectPopover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        self.focus.sync(is_focused);

        let theme = cx.theme();
        let muted = theme.color_muted();
        let text_color = theme.color();
        let idle_border = Hsla::from(theme.border()).opacity(0.75);
        let focus_border = Hsla::from(theme.border_focus());
        let (from_border, to_border) = if is_focused {
            (idle_border, focus_border)
        } else {
            (focus_border, idle_border)
        };
        let (border_w, pad_x, pad_y) = if is_focused {
            (px(2.), px(9.), px(6.))
        } else {
            (px(1.), px(10.), px(7.))
        };
        let has_text = !self.query.is_empty();

        let search_box = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .px(pad_x)
            .py(pad_y)
            .rounded(px(14.))
            .bg(theme.bg_alt())
            .border(border_w)
            .child(
                svg()
                    .path("icons/search.svg")
                    .size(px(14.))
                    .flex_shrink_0()
                    .text_color(muted),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.input)
                        .appearance(false)
                        .h(px(20.))
                        .px_0()
                        .py_0()
                        .text_size(px(13.))
                        .text_color(text_color),
                ),
            )
            .children(has_text.then(|| self.clear_btn.clone()));

        let search_el = if self.focus.generation() == 0 {
            search_box.border_color(to_border).into_any_element()
        } else {
            search_box
                .with_animation(
                    ElementId::Name(
                        format!("{}-input-focus-{}", self.id_prefix, self.focus.generation())
                            .into(),
                    ),
                    Animation::new(Duration::from_millis(220)),
                    move |el, delta| el.border_color(lerp_hsla(from_border, to_border, delta)),
                )
                .into_any_element()
        };

        let body = match self.mode {
            InputSelectMode::Normal => {
                if self.rows.is_empty() {
                    div()
                        .w_full()
                        .py(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
                        .text_color(muted)
                        .child(cx.lang().get("select.no_results"))
                        .into_any_element()
                } else {
                    div()
                        .id(ElementId::Name(format!("{}-list", self.id_prefix).into()))
                        .w_full()
                        .max_h(px(240.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(self.rows.clone())
                        .into_any_element()
                }
            }
            InputSelectMode::Returnable => div()
                .w_full()
                .px(px(4.))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .text_size(px(11.))
                .text_color(muted)
                .child(if has_text {
                    cx.lang().get("select.filter_active")
                } else {
                    cx.lang().get("select.type_to_filter")
                })
                .child(cx.lang().get("select.enter_to_close"))
                .into_any_element(),
        };

        div()
            .w(px(self.width))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(search_el)
            .child(body)
    }
}

struct InputSelectRow {
    id: SharedString,
    option: SelectOption,
    selected: bool,
    interaction: InteractionTransition,
    prev_state: Option<InteractiveState>,
    curr_state: InteractiveState,
    anim_gen: usize,
    on_pick: PickHandler,
}

impl InputSelectRow {
    fn new(
        id: SharedString,
        option: SelectOption,
        selected: bool,
        on_pick: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            option,
            selected,
            interaction: InteractionTransition::default(),
            prev_state: None,
            curr_state: InteractiveState::Idle,
            anim_gen: 0,
            on_pick: Rc::new(on_pick),
        }
    }

    fn bg_for(&self, state: InteractiveState, cx: &App) -> Hsla {
        let theme = cx.theme();
        match state {
            InteractiveState::Idle => {
                if self.selected {
                    Hsla::from(theme.bg_alt())
                } else {
                    transparent_black()
                }
            }
            InteractiveState::Hovered => Hsla::from(theme.bg_hover()),
            InteractiveState::Pressed => Hsla::from(theme.bg_active()),
        }
    }
}

impl Render for InputSelectRow {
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
        let generation = self.anim_gen;
        let text_color = cx.theme().color();
        let accent = cx.theme().accent();
        let is_selected = self.selected;
        let label = self.option.label.clone();
        let value = self.option.value.clone();
        let on_pick = Rc::clone(&self.on_pick);

        let build_row = move |bg: Hsla| {
            let mut label_el = div()
                .text_size(px(13.))
                .text_color(text_color)
                .truncate()
                .child(label.clone());
            if is_selected {
                label_el = label_el.font_weight(FontWeight::MEDIUM);
            }

            div()
                .w_full()
                .h(px(32.))
                .px(px(10.))
                .rounded(px(10.))
                .bg(bg)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(label_el)
                .children(is_selected.then(|| {
                    svg()
                        .path("icons/check.svg")
                        .size(px(13.))
                        .flex_shrink_0()
                        .text_color(accent)
                }))
        };

        let visual_el = if generation == 0 {
            build_row(to_bg).into_any_element()
        } else {
            div()
                .w_full()
                .with_animation(
                    ElementId::Name(format!("{}-anim-{generation}", self.id).into()),
                    Animation::new(Duration::from_millis(160))
                        .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                    move |el, delta| el.child(build_row(lerp_hsla(from_bg, to_bg, delta))),
                )
                .into_any_element()
        };

        div()
            .id(ElementId::Name(self.id.clone()))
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
                on_pick(value.clone(), window, cx);
            })
            .child(visual_el)
    }
}
