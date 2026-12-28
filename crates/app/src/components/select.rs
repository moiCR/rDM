use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, App, AppContext, Context, ElementId, Entity, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px, svg,
    transparent_black,
};

use crate::{
    components::{
        morph_component::{LAYER_SELECT, Morph, MorphHandle, MorphPlacement, MorphSurface},
        transition::{InteractionTransition, InteractiveState, lerp_hsla},
    },
    lang::ActiveLang,
    theme::ActiveTheme,
};

type ChangeHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectOption {
    pub value: SharedString,
    pub label: SharedString,
}

impl SelectOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

struct SelectData {
    options: Vec<SelectOption>,
    selected: Option<SharedString>,
    placeholder: Option<SharedString>,
    integrated_label: Option<SharedString>,
    min_menu_width: f32,
    on_change: Option<ChangeHandler>,
}

impl SelectData {
    fn selected_option(&self) -> Option<&SelectOption> {
        let val = self.selected.as_ref()?;
        self.options.iter().find(|opt| &opt.value == val)
    }
}

pub struct Select {
    id: SharedString,
    label: Option<SharedString>,
    data: Rc<RefCell<SelectData>>,
    trigger: Entity<SelectTrigger>,
    morph: Entity<Morph>,
}

impl Select {
    pub fn new(
        id: impl Into<SharedString>,
        options: Vec<SelectOption>,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = id.into();
        let data = Rc::new(RefCell::new(SelectData {
            options,
            selected: None,
            placeholder: None,
            integrated_label: None,
            min_menu_width: 180.0,
            on_change: None,
        }));

        let weak_self = cx.weak_entity();
        let trigger_data = Rc::clone(&data);
        let menu_data = Rc::clone(&data);
        let morph_id = SharedString::from(format!("{id}-select-morph"));
        let trigger_id = SharedString::from(format!("{id}-select-trigger"));
        let menu_id_prefix = SharedString::from(format!("{id}-select-opt"));

        let trigger = cx.new(|_| SelectTrigger::new(trigger_id, trigger_data));
        let trigger_for_from = trigger.clone();
        let trigger_for_reset = trigger.clone();
        let trigger_for_handle = trigger.clone();

        let morph = cx.new(|cx| {
            let open_handle = MorphHandle::from_weak(cx.weak_entity());
            trigger_for_handle.update(cx, |t, _| t.open_handle = Some(open_handle));

            Morph::new(morph_id)
                .from(move |_, _, _| trigger_for_from.clone().into_any_element())
                .from_surface(MorphSurface::select_trigger)
                .on_reset(move |cx| {
                    trigger_for_reset.update(cx, |t, cx| t.reset_interaction(cx));
                })
                .to(move |handle, _window, cx| {
                    let data_ref = menu_data.borrow();
                    let origin_w = handle
                        .origin_bounds()
                        .map(|b| f32::from(b.size.width))
                        .unwrap_or(0.0);
                    let width = (origin_w + 40.0).max(data_ref.min_menu_width);
                    let options = data_ref.options.clone();
                    let selected = data_ref.selected.clone();
                    drop(data_ref);

                    let weak_pick = weak_self.clone();
                    let menu_prefix = menu_id_prefix.clone();
                    cx.new(|cx| {
                        SelectMenu::new(
                            menu_prefix,
                            width,
                            options,
                            selected,
                            move |value, window, cx| {
                                let cb = weak_pick
                                    .update(cx, |sel, cx| sel.apply_selection(value.clone(), cx))
                                    .ok()
                                    .flatten();
                                if let Some(handler) = cb {
                                    handler(value, window, cx);
                                }
                                handle.close(cx);
                            },
                            cx,
                        )
                    })
                    .into()
                })
                .to_surface(MorphSurface::select_menu)
                .placement(MorphPlacement::Popover {
                    anchor: Anchor::TopCenter,
                    offset: point(px(0.), px(-6.)),
                })
                .backdrop_opacity(0.02)
                .priority(LAYER_SELECT)
        });

        Self {
            id,
            label: None,
            data,
            trigger,
            morph,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn integrated_label(self, label: impl Into<SharedString>) -> Self {
        self.data.borrow_mut().integrated_label = Some(label.into());
        self
    }

    pub fn placeholder(self, placeholder: impl Into<SharedString>) -> Self {
        self.data.borrow_mut().placeholder = Some(placeholder.into());
        self
    }

    pub fn selected(self, value: impl Into<SharedString>) -> Self {
        self.data.borrow_mut().selected = Some(value.into());
        self
    }

    pub fn min_menu_width(self, width: f32) -> Self {
        self.data.borrow_mut().min_menu_width = width;
        self
    }

    pub fn on_change(
        self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.data.borrow_mut().on_change = Some(Rc::new(handler));
        self
    }

    pub fn set_selected(&mut self, value: Option<SharedString>, cx: &mut Context<Self>) {
        let mut data = self.data.borrow_mut();
        if data.selected != value {
            data.selected = value;
            drop(data);
            self.trigger.update(cx, |_, cx| cx.notify());
            cx.notify();
        }
    }

    pub fn set_options(&mut self, options: Vec<SelectOption>, cx: &mut Context<Self>) {
        self.data.borrow_mut().options = options;
        self.trigger.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    pub fn selected_value(&self) -> Option<SharedString> {
        self.data.borrow().selected.clone()
    }

    pub fn close_immediate(&mut self, cx: &mut Context<Self>) {
        self.morph.update(cx, |m, cx| m.close_immediate(cx));
    }

    fn apply_selection(
        &mut self,
        value: SharedString,
        cx: &mut Context<Self>,
    ) -> Option<ChangeHandler> {
        let mut data = self.data.borrow_mut();
        data.selected = Some(value);
        let cb = data.on_change.clone();
        drop(data);
        self.trigger.update(cx, |_, cx| cx.notify());
        cx.notify();
        cb
    }
}

impl Render for Select {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().color_muted();
        div()
            .id(ElementId::Name(self.id.clone()))
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .children(self.label.as_ref().map(|label| {
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(muted)
                    .child(label.clone())
            }))
            .child(self.morph.clone())
    }
}

#[derive(Clone, Copy)]
struct TriggerVisual {
    bg: Hsla,
    border: Hsla,
}

impl TriggerVisual {
    fn lerp(from: Self, to: Self, t: f32) -> Self {
        Self {
            bg: lerp_hsla(from.bg, to.bg, t),
            border: lerp_hsla(from.border, to.border, t),
        }
    }
}

struct SelectTrigger {
    id: SharedString,
    data: Rc<RefCell<SelectData>>,
    open_handle: Option<MorphHandle>,
    interaction: InteractionTransition,
    prev_state: Option<InteractiveState>,
    curr_state: InteractiveState,
    anim_gen: usize,
}

impl SelectTrigger {
    fn new(id: SharedString, data: Rc<RefCell<SelectData>>) -> Self {
        Self {
            id,
            data,
            open_handle: None,
            interaction: InteractionTransition::default(),
            prev_state: None,
            curr_state: InteractiveState::Idle,
            anim_gen: 0,
        }
    }

    fn reset_interaction(&mut self, cx: &mut Context<Self>) {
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

    fn visual_for(state: InteractiveState, cx: &App) -> TriggerVisual {
        let theme = cx.theme();
        match state {
            InteractiveState::Idle => TriggerVisual {
                bg: Hsla::from(theme.bg_alt()),
                border: Hsla::from(theme.border()),
            },
            InteractiveState::Hovered => TriggerVisual {
                bg: Hsla::from(theme.bg_hover()),
                border: Hsla::from(theme.border_focus()).opacity(0.65),
            },
            InteractiveState::Pressed => TriggerVisual {
                bg: Hsla::from(theme.bg_active()),
                border: Hsla::from(theme.border_focus()),
            },
        }
    }
}

impl Render for SelectTrigger {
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

        let from = Self::visual_for(self.prev_state.unwrap_or(next_state), cx);
        let to = Self::visual_for(next_state, cx);
        let generation = self.anim_gen;
        let theme = cx.theme();
        let text_color = theme.color();
        let muted_color = theme.color_muted();
        let default_placeholder = cx.lang().get("select.placeholder");

        let (label, is_placeholder, integrated_label) = {
            let data = self.data.borrow();
            let int_lbl = data.integrated_label.clone();
            match data.selected_option() {
                Some(opt) => (opt.label.clone(), false, int_lbl),
                None => (
                    data.placeholder.clone().unwrap_or(default_placeholder),
                    true,
                    int_lbl,
                ),
            }
        };

        let build_surface =
            move |visual: TriggerVisual, label: SharedString, int_lbl: Option<SharedString>| {
                let value_row = div()
                    .text_size(px(13.))
                    .truncate()
                    .text_color(if is_placeholder {
                        muted_color
                    } else {
                        text_color
                    })
                    .when(!is_placeholder && int_lbl.is_some(), |el| {
                        el.font_weight(FontWeight::MEDIUM)
                    })
                    .child(label);

                let (height, pad_x, left) = if let Some(lbl) = int_lbl {
                    (
                        px(50.),
                        px(14.),
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(div().text_size(px(11.)).text_color(muted_color).child(lbl))
                            .child(value_row),
                    )
                } else {
                    (px(34.), px(12.), value_row)
                };

                div()
                    .w_full()
                    .h(height)
                    .px(pad_x)
                    .rounded(px(14.))
                    .border_1()
                    .bg(visual.bg)
                    .border_color(visual.border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(left)
                    .child(
                        svg()
                            .path("icons/chevron_down.svg")
                            .size(px(13.))
                            .flex_shrink_0()
                            .text_color(muted_color),
                    )
            };

        let visual_el =
            if generation == 0 || !self.interaction.is_animating(Duration::from_millis(200)) {
                build_surface(to, label, integrated_label).into_any_element()
            } else {
                div()
                    .w_full()
                    .with_animation(
                        ElementId::Name(format!("{}-anim-{generation}", self.id).into()),
                        Animation::new(Duration::from_millis(200))
                            .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                        move |el, delta| {
                            let visual = TriggerVisual::lerp(from, to, delta);
                            el.child(build_surface(
                                visual,
                                label.clone(),
                                integrated_label.clone(),
                            ))
                        },
                    )
                    .into_any_element()
            };

        let open_handle = self.open_handle.clone();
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
                if let Some(handle) = &open_handle {
                    handle.open(window, cx);
                }
            })
            .child(visual_el)
    }
}

struct SelectMenu {
    id: SharedString,
    width: f32,
    rows: Vec<Entity<SelectRow>>,
}

impl SelectMenu {
    fn new(
        id_prefix: SharedString,
        width: f32,
        options: Vec<SelectOption>,
        selected: Option<SharedString>,
        on_pick: impl Fn(SharedString, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let on_pick: ChangeHandler = Rc::new(on_pick);
        let rows = options
            .into_iter()
            .enumerate()
            .map(|(idx, option)| {
                let is_selected = selected.as_ref() == Some(&option.value);
                let row_id = SharedString::from(format!("{id_prefix}-{idx}"));
                let pick = Rc::clone(&on_pick);
                cx.new(|_| SelectRow::new(row_id, option, is_selected, pick))
            })
            .collect();

        Self {
            id: id_prefix,
            width,
            rows,
        }
    }
}

impl Render for SelectMenu {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let base = div()
            .id(ElementId::Name(format!("{}-menu", self.id).into()))
            .w(px(self.width))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap_1()
            .children(self.rows.clone());

        if self.rows.len() > 6 {
            base.max_h(px(240.)).overflow_y_scroll().into_any_element()
        } else {
            base.into_any_element()
        }
    }
}

struct SelectRow {
    id: SharedString,
    option: SelectOption,
    selected: bool,
    interaction: InteractionTransition,
    prev_state: Option<InteractiveState>,
    curr_state: InteractiveState,
    anim_gen: usize,
    on_pick: ChangeHandler,
}

impl SelectRow {
    fn new(id: SharedString, option: SelectOption, selected: bool, on_pick: ChangeHandler) -> Self {
        Self {
            id,
            option,
            selected,
            interaction: InteractionTransition::default(),
            prev_state: None,
            curr_state: InteractiveState::Idle,
            anim_gen: 0,
            on_pick,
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

impl Render for SelectRow {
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
                    Animation::new(Duration::from_millis(180))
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
