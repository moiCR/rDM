use std::{cell::Cell, rc::Rc, time::Instant};

use gpui::{
    Anchor, AnyElement, AnyView, App, Bounds, Context, ElementId, EntityId, Global, Hsla,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, Render,
    SharedString, SpringConfig, SpringState, StatefulInteractiveElement, Styled, Subscription,
    WeakEntity, Window, anchored, deferred, div, point, px, size, transparent_black,
};

use crate::{
    components::{
        morph_component::overlay::MorphShell,
        transition::{lerp_f32, lerp_hsla},
    },
    theme::ActiveTheme,
};

mod overlay;

pub const LAYER_MODAL: usize = 10;
pub const LAYER_CONFIRM: usize = 30;
pub const LAYER_SELECT: usize = 100;

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let u = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

pub fn morph_origin(
    bounds_cell: Rc<Cell<Option<Bounds<Pixels>>>>,
    child: impl IntoElement,
) -> gpui::Div {
    div()
        .on_children_prepainted(move |bounds, _, _| {
            if let Some(first) = bounds.first().copied() {
                bounds_cell.set(Some(first));
            }
        })
        .child(child)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MorphTransition {
    #[default]
    Crossfade,
    Direct,
}

#[derive(Default)]
struct MorphStack(Vec<EntityId>);

impl Global for MorphStack {}

fn push_morph_stack(id: EntityId, cx: &mut App) {
    if !cx.has_global::<MorphStack>() {
        cx.set_global(MorphStack::default());
    }
    let stack = cx.global_mut::<MorphStack>();
    stack.0.retain(|&existing| existing != id);
    stack.0.push(id);
}

fn remove_morph_stack(id: EntityId, cx: &mut App) {
    if cx.has_global::<MorphStack>() {
        cx.global_mut::<MorphStack>()
            .0
            .retain(|&existing| existing != id);
    }
}

fn is_top_morph(id: EntityId, cx: &App) -> bool {
    if !cx.has_global::<MorphStack>() {
        return true;
    }
    cx.global::<MorphStack>().0.last() == Some(&id)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MorphMotion {
    Smooth,
    Snappy,
    #[default]
    Expressive,
    Custom(SpringConfig),
}

impl MorphMotion {
    pub fn spring_config(self) -> SpringConfig {
        self.spring_config_for(false)
    }

    pub fn spring_config_for(self, closing: bool) -> SpringConfig {
        match self {
            Self::Smooth => SpringConfig::new(280.0, 28.0, 1.0),
            Self::Snappy => SpringConfig::new(420.0, 34.0, 1.0),
            Self::Expressive => {
                if closing {
                    SpringConfig::new(380.0, 39.0, 1.0)
                } else {
                    SpringConfig::new(340.0, 30.0, 1.0)
                }
            }
            Self::Custom(cfg) => cfg,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum MorphPlacement {
    #[default]
    Center,
    Popover {
        anchor: Anchor,
        offset: Point<Pixels>,
    },
    DrawerRight {
        width: f32,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct MorphSurface {
    pub bg: Hsla,
    pub border: Hsla,
    pub border_width: f32,
    pub radius: f32,
}

impl MorphSurface {
    pub fn circle(bg: impl Into<Hsla>, diameter: f32) -> Self {
        Self {
            bg: bg.into(),
            border: transparent_black(),
            border_width: 0.0,
            radius: diameter * 0.5,
        }
    }

    pub fn pill(bg: impl Into<Hsla>, border: impl Into<Hsla>, height: f32) -> Self {
        Self {
            bg: bg.into(),
            border: border.into(),
            border_width: 1.0,
            radius: height * 0.5,
        }
    }

    pub fn card(bg: impl Into<Hsla>, border: impl Into<Hsla>, radius: f32) -> Self {
        Self {
            bg: bg.into(),
            border: border.into(),
            border_width: 1.0,
            radius,
        }
    }

    pub fn elevated_card(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            bg: Hsla::from(theme.bg_elevated()),
            border: Hsla::from(theme.border()),
            border_width: 1.0,
            radius: 16.0,
        }
    }

    pub fn squircle_card(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            bg: Hsla::from(theme.bg_alt()),
            border: transparent_black(),
            border_width: 0.0,
            radius: 40.0,
        }
    }

    pub fn anchored_modal(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            bg: Hsla::from(theme.bg_elevated()),
            border: Hsla::from(theme.border()),
            border_width: 1.0,
            radius: 40.0,
        }
    }

    pub fn select_trigger(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            bg: Hsla::from(theme.bg_alt()),
            border: Hsla::from(theme.border()),
            border_width: 1.0,
            radius: 14.0,
        }
    }

    pub fn select_menu(cx: &App) -> Self {
        let theme = cx.theme();
        let (bg, border) = if cx.is_dark() {
            (
                theme.bg_hover(),
                Hsla::from(theme.color_muted()).opacity(0.32),
            )
        } else {
            (theme.bg_elevated(), Hsla::from(theme.border()))
        };
        Self {
            bg: Hsla::from(bg),
            border,
            border_width: 1.0,
            radius: 22.0,
        }
    }

    pub fn rdm_modal(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            bg: Hsla::from(theme.surface()),
            border: Hsla::from(theme.border()),
            border_width: 1.0,
            radius: 24.0,
        }
    }

    pub fn lerp(from: Self, to: Self, t: f32) -> Self {
        let clamped = t.clamp(0.0, 1.0);
        Self {
            bg: lerp_hsla(from.bg, to.bg, clamped),
            border: lerp_hsla(from.border, to.border, clamped),
            border_width: lerp_f32(from.border_width, to.border_width, clamped).max(0.0),
            radius: lerp_f32(from.radius, to.radius, clamped).max(0.0),
        }
    }
}

#[derive(Clone, Copy)]
pub struct MorphHeroFrame {
    pub progress: f32,
    pub clamped: f32,
    pub origin: Bounds<Pixels>,
    pub target: Bounds<Pixels>,
    pub current: Bounds<Pixels>,
}

type HeroFn = dyn Fn(MorphHeroFrame, &mut Window, &mut App) -> AnyElement;

#[derive(Clone)]
pub struct MorphHero(pub(super) Rc<HeroFn>);

impl MorphHero {
    pub fn new(
        builder: impl Fn(MorphHeroFrame, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self(Rc::new(builder))
    }
}

#[derive(Clone)]
pub struct MorphHandle {
    entity: WeakEntity<Morph>,
    origin_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    progress: Rc<Cell<f32>>,
}

impl MorphHandle {
    pub fn from_weak(entity: WeakEntity<Morph>) -> Self {
        Self {
            entity,
            origin_bounds: Rc::new(Cell::new(None)),
            progress: Rc::new(Cell::new(0.0)),
        }
    }

    pub fn open(&self, window: &mut Window, cx: &mut App) {
        let _ = self.entity.update(cx, |morph, cx| morph.open(window, cx));
    }

    pub fn close(&self, cx: &mut App) {
        let _ = self.entity.update(cx, |morph, cx| morph.close(cx));
    }

    pub fn close_immediate(&self, cx: &mut App) {
        let _ = self
            .entity
            .update(cx, |morph, cx| morph.close_immediate(cx));
    }

    pub fn close_fade(&self, cx: &mut App) {
        let _ = self
            .entity
            .update(cx, |morph, cx| morph.close_fade(None, cx));
    }

    pub fn close_fade_with(
        &self,
        on_finished: impl FnOnce(&mut Window, &mut App) + 'static,
        cx: &mut App,
    ) {
        let _ = self.entity.update(cx, |morph, cx| {
            morph.close_fade(Some(Box::new(on_finished)), cx)
        });
    }

    pub fn set_dismissible(&self, dismissible: bool, cx: &mut App) {
        let _ = self.entity.update(cx, |morph, _| {
            morph.dismissible = dismissible;
        });
    }

    pub fn is_open(&self, cx: &App) -> bool {
        self.entity
            .upgrade()
            .is_some_and(|e| e.read(cx).phase != MorphPhase::Closed)
    }

    pub fn origin_bounds(&self) -> Option<Bounds<Pixels>> {
        self.origin_bounds.get()
    }

    pub fn progress(&self) -> f32 {
        self.progress.get()
    }

    pub fn content_opacity(&self) -> f32 {
        smoothstep(0.48, 0.90, self.progress.get())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MorphPhase {
    Closed,
    Opening,
    Open,
    Closing,
    ClosingFade,
}

type FromBuilder = dyn Fn(MorphHandle, &mut Window, &mut App) -> AnyElement;
type ToBuilder = dyn Fn(MorphHandle, &mut Window, &mut App) -> AnyView;
type SurfaceBuilder = dyn Fn(&App) -> MorphSurface;
type CloseFinishedCallback = Box<dyn FnOnce(&mut Window, &mut App)>;
type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;
type ResetHandler = Rc<dyn Fn(&mut App)>;

pub struct Morph {
    id: SharedString,
    from_builder: Option<Rc<FromBuilder>>,
    to_builder: Option<Rc<ToBuilder>>,
    from_surface: Rc<SurfaceBuilder>,
    to_surface: Rc<SurfaceBuilder>,
    on_reset: Option<ResetHandler>,
    on_close: Option<CloseHandler>,
    hero: Option<MorphHero>,
    placement: MorphPlacement,
    motion: MorphMotion,
    transition: MorphTransition,
    backdrop_opacity: Option<f32>,
    priority: usize,
    trigger_on_click: bool,
    full_width: bool,
    phase: MorphPhase,
    spring: SpringState,
    last_frame: Option<Instant>,
    frame_scheduled: bool,
    dismissible: bool,
    origin_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    dynamic_origin: Option<(Bounds<Pixels>, Option<MorphSurface>)>,
    progress_cell: Rc<Cell<f32>>,
    to_view: Option<AnyView>,
    on_close_finished: Option<CloseFinishedCallback>,
    keystroke_sub: Option<Subscription>,
}

impl Morph {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            from_builder: None,
            to_builder: None,
            from_surface: Rc::new(MorphSurface::elevated_card),
            to_surface: Rc::new(MorphSurface::elevated_card),
            on_reset: None,
            on_close: None,
            hero: None,
            placement: MorphPlacement::Center,
            motion: MorphMotion::Expressive,
            transition: MorphTransition::Crossfade,
            backdrop_opacity: None,
            priority: LAYER_MODAL,
            trigger_on_click: false,
            full_width: false,
            phase: MorphPhase::Closed,
            spring: SpringState {
                position: 0.0,
                velocity: 0.0,
            },
            last_frame: None,
            frame_scheduled: false,
            dismissible: true,
            origin_bounds: Rc::new(Cell::new(None)),
            dynamic_origin: None,
            progress_cell: Rc::new(Cell::new(0.0)),
            to_view: None,
            on_close_finished: None,
            keystroke_sub: None,
        }
    }

    pub fn from(
        mut self,
        builder: impl Fn(MorphHandle, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.from_builder = Some(Rc::new(builder));
        self
    }

    pub fn to(
        mut self,
        builder: impl Fn(MorphHandle, &mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        self.to_builder = Some(Rc::new(builder));
        self
    }

    pub fn from_surface(mut self, builder: impl Fn(&App) -> MorphSurface + 'static) -> Self {
        self.from_surface = Rc::new(builder);
        self
    }

    pub fn to_surface(mut self, builder: impl Fn(&App) -> MorphSurface + 'static) -> Self {
        self.to_surface = Rc::new(builder);
        self
    }

    pub fn on_reset(mut self, handler: impl Fn(&mut App) + 'static) -> Self {
        self.on_reset = Some(Rc::new(handler));
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    pub fn full_width(mut self, enabled: bool) -> Self {
        self.full_width = enabled;
        self
    }

    pub fn is_open(&self) -> bool {
        self.phase != MorphPhase::Closed
    }

    fn reset_trigger(&self, cx: &mut App) {
        if let Some(handler) = &self.on_reset {
            handler(cx);
        }
    }

    pub fn hero(mut self, hero: MorphHero) -> Self {
        self.hero = Some(hero);
        self
    }

    pub fn placement(mut self, placement: MorphPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn motion(mut self, motion: MorphMotion) -> Self {
        self.motion = motion;
        self
    }

    pub fn transition(mut self, transition: MorphTransition) -> Self {
        self.transition = transition;
        self
    }

    pub fn backdrop_opacity(mut self, opacity: f32) -> Self {
        self.backdrop_opacity = Some(opacity.clamp(0.0, 1.0));
        self
    }

    pub fn priority(mut self, priority: usize) -> Self {
        self.priority = priority;
        self
    }

    pub fn trigger_on_click(mut self, enabled: bool) -> Self {
        self.trigger_on_click = enabled;
        self
    }

    fn handle(&self, cx: &Context<Self>) -> MorphHandle {
        MorphHandle {
            entity: cx.weak_entity(),
            origin_bounds: Rc::clone(&self.origin_bounds),
            progress: Rc::clone(&self.progress_cell),
        }
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dynamic_origin = None;
        self.open_inner(window, cx);
    }

    pub fn open_from(
        &mut self,
        origin: Option<Bounds<Pixels>>,
        from_surface: Option<MorphSurface>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dynamic_origin = origin.map(|bounds| (bounds, from_surface));
        self.open_inner(window, cx);
    }

    fn open_inner(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.phase {
            MorphPhase::Closed => {
                let Some(builder) = self.to_builder.clone() else {
                    return;
                };
                self.spring = SpringState {
                    position: 0.0,
                    velocity: 0.0,
                };
                self.progress_cell.set(0.0);
                let handle = self.handle(cx);
                self.reset_trigger(cx);
                self.to_view = Some(builder(handle, window, cx));
                self.phase = MorphPhase::Opening;
                self.last_frame = Some(Instant::now());
                push_morph_stack(cx.entity_id(), cx);
                self.keystroke_sub = Some(cx.observe_keystrokes(|this, event, _, cx| {
                    if event.keystroke.key == "escape"
                        && this.dismissible
                        && is_top_morph(cx.entity_id(), cx)
                    {
                        this.close(cx);
                    }
                }));
                cx.notify();
            }
            MorphPhase::Closing | MorphPhase::ClosingFade => {
                self.on_close_finished = None;
                self.phase = MorphPhase::Opening;
                self.last_frame = Some(Instant::now());
                push_morph_stack(cx.entity_id(), cx);
                cx.notify();
            }
            MorphPhase::Opening | MorphPhase::Open => {}
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if matches!(self.phase, MorphPhase::Opening | MorphPhase::Open) {
            self.reset_trigger(cx);
            self.phase = MorphPhase::Closing;
            self.last_frame = Some(Instant::now());
            cx.notify();
        }
    }

    pub fn close_immediate(&mut self, cx: &mut Context<Self>) {
        if self.phase != MorphPhase::Closed {
            self.reset_trigger(cx);
            self.phase = MorphPhase::Closed;
            self.spring = SpringState {
                position: 0.0,
                velocity: 0.0,
            };
            self.progress_cell.set(0.0);
            self.last_frame = None;
            self.to_view = None;
            self.keystroke_sub = None;
            self.on_close_finished = None;
            self.dynamic_origin = None;
            remove_morph_stack(cx.entity_id(), cx);
            cx.notify();
        }
    }

    pub fn close_fade(
        &mut self,
        on_finished: Option<CloseFinishedCallback>,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.phase, MorphPhase::Opening | MorphPhase::Open) {
            self.on_close_finished = on_finished;
            self.phase = MorphPhase::ClosingFade;
            self.last_frame = Some(Instant::now());
            cx.notify();
        } else if let Some(cb) = on_finished {
            self.on_close_finished = Some(cb);
            cx.notify();
        }
    }

    fn step_animation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_animating = matches!(
            self.phase,
            MorphPhase::Opening | MorphPhase::Closing | MorphPhase::ClosingFade
        );
        if !is_animating {
            return;
        }

        let target = if self.phase == MorphPhase::Opening {
            1.0
        } else {
            0.0
        };
        let now = Instant::now();
        let dt = self
            .last_frame
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.0, 0.05))
            .unwrap_or(0.016);

        let is_closing = self.phase != MorphPhase::Opening;
        let config = self.motion.spring_config_for(is_closing);
        let settled = if cx.reduce_motion() {
            self.spring = SpringState {
                position: target,
                velocity: 0.0,
            };
            true
        } else {
            self.spring = config.step(self.spring, target, dt);
            config.is_settled(self.spring, target, 0.002)
        };

        if settled {
            self.last_frame = None;
            match self.phase {
                MorphPhase::Opening => {
                    self.phase = MorphPhase::Open;
                    self.spring = SpringState {
                        position: 1.0,
                        velocity: 0.0,
                    };
                    self.progress_cell.set(1.0);
                    if let Some(view) = &self.to_view {
                        App::notify(cx, view.entity_id());
                    }
                }
                MorphPhase::Closing | MorphPhase::ClosingFade => {
                    self.phase = MorphPhase::Closed;
                    self.spring = SpringState {
                        position: 0.0,
                        velocity: 0.0,
                    };
                    self.progress_cell.set(0.0);
                    self.to_view = None;
                    self.keystroke_sub = None;
                    self.dynamic_origin = None;
                    remove_morph_stack(cx.entity_id(), cx);
                    let on_close_finished = self.on_close_finished.take();
                    let on_close = self.on_close.clone();
                    if on_close_finished.is_some() || on_close.is_some() {
                        cx.defer_in(window, move |_, window, cx| {
                            if let Some(cb) = on_close_finished {
                                cb(window, cx);
                            }
                            if let Some(handler) = on_close {
                                handler(window, cx);
                            }
                        });
                    }
                }
                _ => {}
            }
        } else {
            self.progress_cell.set(self.spring.position.clamp(0.0, 1.0));
            if let Some(view) = &self.to_view {
                App::notify(cx, view.entity_id());
            }
            self.last_frame = Some(now);
            if !self.frame_scheduled {
                self.frame_scheduled = true;
                cx.on_next_frame(window, |this, _, cx| {
                    this.frame_scheduled = false;
                    cx.notify();
                });
                window.request_animation_frame();
            }
        }
    }

    fn compute_opacities(&self, clamped: f32) -> (f32, f32, f32) {
        if self.phase == MorphPhase::ClosingFade {
            return (0.0, clamped, 0.0);
        }
        if self.phase == MorphPhase::Open {
            return (0.0, 1.0, 0.0);
        }
        if self.from_builder.is_none() {
            return if self.dynamic_origin.is_some() {
                (0.0, smoothstep(0.35, 0.85, clamped), 0.0)
            } else {
                (0.0, clamped, 0.0)
            };
        }
        match self.transition {
            MorphTransition::Direct => (0.0, 1.0, 0.0),
            MorphTransition::Crossfade => {
                if self.hero.is_some() {
                    let from_op = (1.0 - clamped / 0.18).clamp(0.0, 1.0);
                    let hero_in = ((clamped - 0.14) / 0.16).clamp(0.0, 1.0);
                    let hero_out = 1.0 - ((clamped - 0.44) / 0.18).clamp(0.0, 1.0);
                    let hero_op = hero_in * hero_out;
                    let to_op = ((clamped - 0.48) / 0.42).clamp(0.0, 1.0);
                    (from_op, to_op, hero_op)
                } else {
                    let from_op = 1.0 - smoothstep(0.0, 0.24, clamped);
                    let to_op = smoothstep(0.45, 0.88, clamped);
                    (from_op, to_op, 0.0)
                }
            }
        }
    }
}

impl Render for Morph {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.step_animation(window, cx);

        let handle = self.handle(cx);
        let is_closed = self.phase == MorphPhase::Closed;
        let origin_cell = Rc::clone(&self.origin_bounds);

        let mut measure_box = div().on_children_prepainted(move |bounds, _, _| {
            if let Some(first) = bounds.first().copied() {
                origin_cell.set(Some(first));
            }
        });
        if self.full_width {
            measure_box = measure_box.w_full().min_w_0();
        }

        let is_headless = self.from_builder.is_none();
        let trigger_slot = if is_headless {
            gpui::Empty.into_any_element()
        } else if is_closed {
            let trigger_el = self
                .from_builder
                .as_ref()
                .map(|builder| builder(handle.clone(), window, cx));
            measure_box = measure_box.children(trigger_el);
            if self.trigger_on_click {
                let open_handle = handle.clone();
                let mut wrapper = div()
                    .id(ElementId::Name(format!("{}-trigger", self.id).into()))
                    .cursor_pointer()
                    .on_click(move |_, window, cx| open_handle.open(window, cx))
                    .child(measure_box);
                if self.full_width {
                    wrapper = wrapper.w_full().min_w_0();
                }
                wrapper.into_any_element()
            } else {
                measure_box.into_any_element()
            }
        } else {
            let reserved = self
                .origin_bounds
                .get()
                .map(|b| b.size)
                .unwrap_or_else(|| size(px(0.), px(0.)));
            measure_box
                .child(div().w(reserved.width).h(reserved.height))
                .into_any_element()
        };

        let overlay =
            if self.phase != MorphPhase::Closed
                && let Some(to_view) = self.to_view.clone()
            {
                let viewport = window.viewport_size();
                let progress = self.spring.position;
                let clamped = progress.clamp(0.0, 1.0);
                let is_closing_fade = self.phase == MorphPhase::ClosingFade;
                let is_settled_open = self.phase == MorphPhase::Open;
                let (from_op, to_op, hero_op) = self.compute_opacities(clamped);

                let has_dynamic_origin = self.dynamic_origin.is_some();
                let origin = self
                    .dynamic_origin
                    .map(|(bounds, _)| bounds)
                    .or_else(|| self.origin_bounds.get())
                    .unwrap_or_else(|| Bounds {
                        origin: point(
                            viewport.width * 0.5 - px(26.),
                            viewport.height * 0.5 - px(26.),
                        ),
                        size: size(px(52.), px(52.)),
                    });

                let from_el = if !is_settled_open && !is_closing_fade && from_op > 0.01 {
                    self.from_builder.as_ref().map(|builder| {
                        let preview = builder(handle.clone(), window, cx);
                        div().opacity(from_op).child(preview).into_any_element()
                    })
                } else {
                    None
                };

                let to_surface = (self.to_surface)(cx);
                let to_el = Some(match self.placement {
                    MorphPlacement::DrawerRight { width } => div()
                        .id(ElementId::Name(format!("{}-scroll", self.id).into()))
                        .flex()
                        .flex_col()
                        .w(px(width).min(viewport.width))
                        .h(viewport.height)
                        .overflow_y_scroll()
                        .opacity(to_op)
                        .child(div().w_full().flex_shrink_0().child(to_view))
                        .into_any_element(),
                    MorphPlacement::Center | MorphPlacement::Popover { .. } => div()
                        .flex()
                        .max_w((viewport.width - px(48.)).max(px(120.)))
                        .max_h((viewport.height - px(48.)).max(px(120.)))
                        .opacity(to_op)
                        .child(to_view)
                        .into_any_element(),
                });

                let max_scrim =
                    self.backdrop_opacity.unwrap_or(match self.placement {
                        MorphPlacement::Popover { .. } => {
                            if cx.is_dark() {
                                0.20
                            } else {
                                0.06
                            }
                        }
                        MorphPlacement::Center | MorphPlacement::DrawerRight { .. } => {
                            if cx.is_dark() { 0.72 } else { 0.56 }
                        }
                    });
                let scrim = Hsla::from(cx.theme().background()).opacity(max_scrim * clamped);

                let from_surface = self
                    .dynamic_origin
                    .and_then(|(_, surface)| surface)
                    .unwrap_or_else(|| (self.from_surface)(cx));
                let shell = MorphShell {
                    origin,
                    placement: self.placement,
                    progress,
                    is_closing_fade,
                    is_headless: is_headless && !has_dynamic_origin,
                    is_settled_open,
                    from_surface,
                    to_surface,
                    from_el,
                    to_el,
                    hero_builder: self.hero.clone(),
                    hero_opacity: hero_op,
                };

                let radii = gpui_kit::component::window_corner_radii(window, cx);
                let backdrop = div()
                    .id(ElementId::Name(format!("{}-backdrop", self.id).into()))
                    .occlude()
                    .w(viewport.width)
                    .h(viewport.height)
                    .rounded_tl(radii.top_left)
                    .rounded_tr(radii.top_right)
                    .rounded_bl(radii.bottom_left)
                    .rounded_br(radii.bottom_right)
                    .bg(scrim)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        if this.dismissible {
                            this.close(cx);
                        }
                    }))
                    .child(shell);

                Some(
                    deferred(
                        anchored()
                            .position(point(px(0.), px(0.)))
                            .snap_to_window()
                            .child(backdrop),
                    )
                    .with_priority(self.priority),
                )
            } else {
                None
            };

        let mut root = div().child(trigger_slot).children(overlay);
        if self.full_width {
            root = root.w_full().min_w_0();
        }
        root
    }
}
