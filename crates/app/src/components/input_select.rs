use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, App, AppContext, Context, ElementId, Entity, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, point, px, svg,
};

use crate::{
    components::{
        circle_button::CircleActionButton,
        input_select::popover::InputSelectPopover,
        morph_component::{LAYER_SELECT, Morph, MorphHandle, MorphPlacement, MorphSurface},
        transition::{InteractionTransition, InteractiveState, lerp_hsla},
    },
    lang::ActiveLang,
    theme::ActiveTheme,
};

pub use crate::components::select::SelectOption;

mod popover;

type ChangeHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputSelectMode {
    Normal,
    Returnable,
}

#[derive(Clone, Copy)]
enum TriggerKind {
    Field,
    Icon,
}

struct InputSelectData {
    mode: InputSelectMode,
    options: Vec<SelectOption>,
    value: Option<SharedString>,
    placeholder: Option<SharedString>,
    min_menu_width: f32,
    on_change: Option<ChangeHandler>,
}

impl InputSelectData {
    fn selected_option(&self) -> Option<&SelectOption> {
        let val = self.value.as_ref()?;
        self.options.iter().find(|opt| &opt.value == val)
    }

    fn has_active_text(&self) -> bool {
        self.value.as_deref().is_some_and(|v| !v.is_empty())
    }
}

pub struct InputSelect {
    id: SharedString,
    label: Option<SharedString>,
    data: Rc<RefCell<InputSelectData>>,
    trigger_kind: TriggerKind,
    field_trigger: Option<Entity<FieldTrigger>>,
    icon_trigger: Option<Entity<CircleActionButton>>,
    morph: Entity<Morph>,
}

impl InputSelect {
    pub fn normal(
        id: impl Into<SharedString>,
        options: Vec<SelectOption>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(
            id.into(),
            InputSelectMode::Normal,
            options,
            None,
            MorphPlacement::Popover {
                anchor: Anchor::TopCenter,
                offset: point(px(0.), px(-6.)),
            },
            cx,
        )
    }

    pub fn returnable(id: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self::build(
            id.into(),
            InputSelectMode::Returnable,
            Vec::new(),
            None,
            MorphPlacement::Popover {
                anchor: Anchor::TopCenter,
                offset: point(px(0.), px(-6.)),
            },
            cx,
        )
    }

    pub fn returnable_icon(
        id: impl Into<SharedString>,
        icon_path: &'static str,
        diameter: f32,
        icon_size: f32,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(
            id.into(),
            InputSelectMode::Returnable,
            Vec::new(),
            Some((icon_path, diameter, icon_size)),
            MorphPlacement::Popover {
                anchor: Anchor::TopRight,
                offset: point(px(0.), px(6.)),
            },
            cx,
        )
    }

    fn build(
        id: SharedString,
        mode: InputSelectMode,
        options: Vec<SelectOption>,
        icon_cfg: Option<(&'static str, f32, f32)>,
        placement: MorphPlacement,
        cx: &mut Context<Self>,
    ) -> Self {
        let min_menu_width = match (mode, icon_cfg.is_some()) {
            (InputSelectMode::Returnable, true) => 280.0,
            _ => 220.0,
        };
        let data = Rc::new(RefCell::new(InputSelectData {
            mode,
            options,
            value: None,
            placeholder: None,
            min_menu_width,
            on_change: None,
        }));

        let weak_self = cx.weak_entity();
        let trigger_data = Rc::clone(&data);
        let menu_data = Rc::clone(&data);
        let morph_id = SharedString::from(format!("{id}-input-select-morph"));
        let trigger_id = SharedString::from(format!("{id}-input-select-trigger"));
        let menu_id_prefix = SharedString::from(format!("{id}-input-select"));

        let mut created_field: Option<Entity<FieldTrigger>> = None;
        let mut created_icon: Option<Entity<CircleActionButton>> = None;
        let trigger_kind = match icon_cfg {
            Some(_) => TriggerKind::Icon,
            None => TriggerKind::Field,
        };

        let morph = cx.new(|cx| {
            let open_handle = MorphHandle::from_weak(cx.weak_entity());
            let mut m = Morph::new(morph_id);

            match icon_cfg {
                Some((icon_path, diameter, icon_size)) => {
                    let btn_id = id.clone();
                    let btn = cx.new(|_| {
                        CircleActionButton::new(btn_id, icon_path)
                            .subtle()
                            .compact(diameter, icon_size)
                            .on_click(move |window, cx| open_handle.open(window, cx))
                    });
                    created_icon = Some(btn.clone());
                    let btn_from = btn.clone();
                    let btn_reset = btn;
                    m = m
                        .from(move |_, _, _| btn_from.clone().into_any_element())
                        .from_surface(move |cx| MorphSurface::circle(cx.theme().bg_alt(), diameter))
                        .on_reset(move |cx| {
                            btn_reset.update(cx, |b, cx| b.reset_interaction(cx));
                        });
                }
                None => {
                    let trigger =
                        cx.new(|_| FieldTrigger::new(trigger_id, trigger_data, open_handle));
                    created_field = Some(trigger.clone());
                    let trigger_from = trigger.clone();
                    let trigger_reset = trigger;
                    m = m
                        .from(move |_, _, _| trigger_from.clone().into_any_element())
                        .from_surface(MorphSurface::select_trigger)
                        .on_reset(move |cx| {
                            trigger_reset.update(cx, |t, cx| t.reset_interaction(cx));
                        });
                }
            }

            m.to(move |handle, window, cx| {
                let d = menu_data.borrow();
                let origin_w = handle
                    .origin_bounds()
                    .map(|b| f32::from(b.size.width))
                    .unwrap_or(0.0);
                let width = (origin_w + 48.0).max(d.min_menu_width);
                let mode = d.mode;
                let default_placeholder = match mode {
                    InputSelectMode::Normal => cx.lang().get("select.search_placeholder"),
                    InputSelectMode::Returnable => cx.lang().get("select.type_placeholder"),
                };
                let placeholder = d.placeholder.clone().unwrap_or(default_placeholder);
                let options = d.options.clone();
                let initial_value = d.value.clone();
                drop(d);

                let weak_pick = weak_self.clone();
                let prefix = menu_id_prefix.clone();
                cx.new(|cx| {
                    InputSelectPopover::new(
                        prefix,
                        mode,
                        width,
                        placeholder,
                        options,
                        initial_value,
                        move |value, window, cx| {
                            let cb = weak_pick
                                .update(cx, |sel, cx| sel.apply_value(value.clone(), cx))
                                .ok()
                                .flatten();
                            if let Some(handler) = cb {
                                handler(value, window, cx);
                            }
                        },
                        handle,
                        window,
                        cx,
                    )
                })
                .into()
            })
            .to_surface(MorphSurface::select_menu)
            .placement(placement)
            .backdrop_opacity(0.06)
            .priority(LAYER_SELECT)
        });

        Self {
            id,
            label: None,
            data,
            trigger_kind,
            field_trigger: created_field,
            icon_trigger: created_icon,
            morph,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn placeholder(self, placeholder: impl Into<SharedString>) -> Self {
        self.data.borrow_mut().placeholder = Some(placeholder.into());
        self
    }

    pub fn value(self, value: impl Into<SharedString>) -> Self {
        self.data.borrow_mut().value = Some(value.into());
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

    pub fn set_value(&mut self, value: Option<SharedString>, cx: &mut Context<Self>) {
        let mut data = self.data.borrow_mut();
        if data.value != value {
            data.value = value;
            drop(data);
            if let Some(trigger) = &self.field_trigger {
                trigger.update(cx, |_, cx| cx.notify());
            }
            if let Some(icon) = &self.icon_trigger {
                icon.update(cx, |_, cx| cx.notify());
            }
            cx.notify();
        }
    }

    pub fn set_options(&mut self, options: Vec<SelectOption>, cx: &mut Context<Self>) {
        self.data.borrow_mut().options = options;
        if let Some(trigger) = &self.field_trigger {
            trigger.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    pub fn text_value(&self) -> Option<SharedString> {
        self.data.borrow().value.clone()
    }

    fn apply_value(
        &mut self,
        value: SharedString,
        cx: &mut Context<Self>,
    ) -> Option<ChangeHandler> {
        let mut data = self.data.borrow_mut();
        data.value = if value.is_empty() && data.mode == InputSelectMode::Returnable {
            None
        } else {
            Some(value)
        };
        let cb = data.on_change.clone();
        drop(data);
        if let Some(trigger) = &self.field_trigger {
            trigger.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
        cb
    }
}

impl Render for InputSelect {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.color_muted();
        let accent = theme.accent();
        let has_active = self.data.borrow().has_active_text();

        match self.trigger_kind {
            TriggerKind::Icon => div()
                .id(ElementId::Name(self.id.clone()))
                .relative()
                .child(self.morph.clone())
                .children(has_active.then(|| {
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(2.))
                        .size(px(8.))
                        .rounded_full()
                        .bg(accent)
                }))
                .into_any_element(),
            TriggerKind::Field => div()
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
                .into_any_element(),
        }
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

struct FieldTrigger {
    id: SharedString,
    data: Rc<RefCell<InputSelectData>>,
    open_handle: MorphHandle,
    interaction: InteractionTransition,
    prev_state: Option<InteractiveState>,
    curr_state: InteractiveState,
    anim_gen: usize,
}

impl FieldTrigger {
    fn new(id: SharedString, data: Rc<RefCell<InputSelectData>>, open_handle: MorphHandle) -> Self {
        Self {
            id,
            data,
            open_handle,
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

impl Render for FieldTrigger {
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
        let search_placeholder = cx.lang().get("select.search_placeholder");
        let type_placeholder = cx.lang().get("select.type_placeholder");

        let (label, is_placeholder, trailing_icon) = {
            let data = self.data.borrow();
            match data.mode {
                InputSelectMode::Normal => match data.selected_option() {
                    Some(opt) => (opt.label.clone(), false, "icons/chevron_down.svg"),
                    None => (
                        data.placeholder.clone().unwrap_or(search_placeholder),
                        true,
                        "icons/chevron_down.svg",
                    ),
                },
                InputSelectMode::Returnable => {
                    match data.value.as_ref().filter(|v| !v.is_empty()) {
                        Some(val) => (val.clone(), false, "icons/search.svg"),
                        None => (
                            data.placeholder.clone().unwrap_or(type_placeholder),
                            true,
                            "icons/search.svg",
                        ),
                    }
                }
            }
        };

        let build_surface = move |visual: TriggerVisual, label: SharedString| {
            div()
                .w_full()
                .h(px(34.))
                .px(px(12.))
                .rounded(px(14.))
                .border_1()
                .bg(visual.bg)
                .border_color(visual.border)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(px(13.))
                        .truncate()
                        .text_color(if is_placeholder {
                            muted_color
                        } else {
                            text_color
                        })
                        .child(label),
                )
                .child(
                    svg()
                        .path(trailing_icon)
                        .size(px(13.))
                        .flex_shrink_0()
                        .text_color(muted_color),
                )
        };

        let visual_el =
            if generation == 0 || !self.interaction.is_animating(Duration::from_millis(200)) {
                build_surface(to, label).into_any_element()
            } else {
                div()
                    .w_full()
                    .with_animation(
                        ElementId::Name(format!("{}-anim-{generation}", self.id).into()),
                        Animation::new(Duration::from_millis(200))
                            .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                        move |el, delta| {
                            let visual = TriggerVisual::lerp(from, to, delta);
                            el.child(build_surface(visual, label.clone()))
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
                open_handle.open(window, cx);
            })
            .child(visual_el)
    }
}
