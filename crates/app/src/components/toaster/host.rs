use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Anchor, App, AppContext, Context, Entity, Global, Hsla, IntoElement, ParentElement, Render,
    SharedString, SpringConfig, SpringState, Styled, Subscription, Window, anchored, deferred, div,
    point, px,
};

use crate::{
    components::toaster::{
        LAYER_TOAST, NotifyPosition, NotifyType, ToastQueue, ToastSpec, toast_view::render_toast,
    },
    theme::ActiveTheme,
};

const MAX_TOASTS_PER_POSITION: usize = 4;
pub(super) const CIRCLE_START_SIZE: f32 = 22.0;
pub(super) const CIRCLE_SIZE: f32 = 46.0;
pub(super) const ICON_BADGE_SIZE: f32 = 32.0;
pub(super) const COLLAPSED_WIDTH: f32 = 340.0;
pub(super) const HOVER_WIDTH: f32 = 368.0;
pub(super) const HEIGHT_SINGLE: f32 = 54.0;
pub(super) const HEIGHT_WITH_DESC: f32 = 64.0;
const EXPAND_DELAY_SECS: f32 = 0.22;
const EDGE_MARGIN: f32 = 20.0;

const ALL_POSITIONS: [NotifyPosition; 5] = [
    NotifyPosition::TopLeft,
    NotifyPosition::TopCenter,
    NotifyPosition::TopRight,
    NotifyPosition::BottomLeft,
    NotifyPosition::BottomRight,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToastPhase {
    Entering,
    Visible,
    Exiting,
}

pub(super) struct ToastEntry {
    pub id: u64,
    pub kind: NotifyType,
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub position: NotifyPosition,
    pub duration: Duration,
    pub phase: ToastPhase,
    pub appear_spring: SpringState,
    pub enter_elapsed: f32,
    pub expand_spring: SpringState,
    pub hovered: bool,
    pub hover_spring: SpringState,
    pub measured_text_h: Rc<Cell<Option<f32>>>,
    pub visible_started: Option<Instant>,
    pub elapsed_visible: Duration,
    pub timer_gen: u64,
}

impl ToastEntry {
    fn new(id: u64, spec: ToastSpec, reduce_motion: bool) -> Self {
        let (phase, appear_pos, expand_pos) = if reduce_motion {
            (ToastPhase::Visible, 1.0, 1.0)
        } else {
            (ToastPhase::Entering, 0.0, 0.0)
        };
        Self {
            id,
            kind: spec.kind,
            title: spec.title,
            description: spec.description,
            position: spec.position,
            duration: spec.duration,
            phase,
            appear_spring: SpringState {
                position: appear_pos,
                velocity: 0.0,
            },
            enter_elapsed: 0.0,
            expand_spring: SpringState {
                position: expand_pos,
                velocity: 0.0,
            },
            hovered: false,
            hover_spring: SpringState {
                position: 0.0,
                velocity: 0.0,
            },
            measured_text_h: Rc::new(Cell::new(None)),
            visible_started: reduce_motion.then(Instant::now),
            elapsed_visible: Duration::ZERO,
            timer_gen: 0,
        }
    }

    fn remaining_duration(&self) -> Duration {
        self.duration.saturating_sub(self.elapsed_visible)
    }

    pub(super) fn is_bottom(&self) -> bool {
        matches!(
            self.position,
            NotifyPosition::BottomLeft | NotifyPosition::BottomRight
        )
    }

    pub(super) fn resolve_accent(&self, cx: &App) -> (Hsla, SharedString) {
        let theme = cx.theme();
        match &self.kind {
            NotifyType::Success => (
                theme.success().into(),
                SharedString::from("icons/check.svg"),
            ),
            NotifyType::Warning => (
                theme.warning().into(),
                SharedString::from("icons/alert_triangle.svg"),
            ),
            NotifyType::Error => (theme.danger().into(), SharedString::from("icons/x.svg")),
            NotifyType::Info => (theme.accent().into(), SharedString::from("icons/info.svg")),
            NotifyType::Custom { color, icon } => (
                *color,
                icon.clone()
                    .unwrap_or_else(|| SharedString::from("icons/info.svg")),
            ),
        }
    }
}

struct ToasterHostGlobal(Entity<ToasterHost>);

impl Global for ToasterHostGlobal {}

pub(super) fn init_host(cx: &mut App) -> Entity<ToasterHost> {
    if let Some(global) = cx.try_global::<ToasterHostGlobal>() {
        return global.0.clone();
    }
    if !cx.has_global::<ToastQueue>() {
        cx.set_global(ToastQueue::default());
    }
    let entity = cx.new(ToasterHost::new);
    cx.set_global(ToasterHostGlobal(entity.clone()));
    entity
}

pub(super) fn get_host(cx: &App) -> Option<Entity<ToasterHost>> {
    cx.try_global::<ToasterHostGlobal>().map(|g| g.0.clone())
}

pub(super) struct ToasterHost {
    toasts: Vec<ToastEntry>,
    next_id: u64,
    last_frame: Option<Instant>,
    frame_scheduled: bool,
    _queue_sub: Subscription,
}

impl ToasterHost {
    fn new(cx: &mut Context<Self>) -> Self {
        if !cx.has_global::<ToastQueue>() {
            cx.set_global(ToastQueue::default());
        }
        let queue_sub = cx.observe_global::<ToastQueue>(|this, cx| {
            this.drain_queue(cx);
        });

        let mut host = Self {
            toasts: Vec::new(),
            next_id: 1,
            last_frame: None,
            frame_scheduled: false,
            _queue_sub: queue_sub,
        };
        host.drain_queue(cx);
        host
    }

    pub(super) fn enqueue(&mut self, spec: ToastSpec, cx: &mut Context<Self>) {
        self.push_spec(spec, cx);
        cx.notify();
    }

    fn drain_queue(&mut self, cx: &mut Context<Self>) {
        let is_empty = cx
            .try_global::<ToastQueue>()
            .is_none_or(|queue| queue.pending.is_empty());
        if is_empty {
            return;
        }
        let pending = std::mem::take(&mut cx.global_mut::<ToastQueue>().pending);
        for spec in pending {
            self.push_spec(spec, cx);
        }
        cx.notify();
    }

    fn push_spec(&mut self, spec: ToastSpec, cx: &mut Context<Self>) {
        let reduce_motion = cx.reduce_motion();
        let pos = spec.position;
        let active_in_pos = self
            .toasts
            .iter()
            .filter(|t| t.position == pos && t.phase != ToastPhase::Exiting)
            .count();

        if active_in_pos >= MAX_TOASTS_PER_POSITION
            && let Some(oldest) = self
                .toasts
                .iter_mut()
                .find(|t| t.position == pos && t.phase != ToastPhase::Exiting)
        {
            oldest.phase = ToastPhase::Exiting;
            oldest.timer_gen += 1;
            oldest.visible_started = None;
        }

        let id = self.next_id;
        self.next_id += 1;
        let mut entry = ToastEntry::new(id, spec, reduce_motion);
        let schedule = if entry.phase == ToastPhase::Visible {
            entry.timer_gen += 1;
            Some((entry.id, entry.timer_gen, entry.duration))
        } else {
            None
        };
        self.toasts.push(entry);

        if let Some((id, timer_gen, delay)) = schedule {
            self.schedule_dismiss(id, timer_gen, delay, cx);
        }

        if self.last_frame.is_none() {
            self.last_frame = Some(Instant::now());
        }
    }

    fn schedule_dismiss(
        &mut self,
        id: u64,
        timer_gen: u64,
        delay: Duration,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |host, cx| {
                if let Some(entry) = host.toasts.iter_mut().find(|t| t.id == id)
                    && entry.phase == ToastPhase::Visible
                    && !entry.hovered
                    && entry.timer_gen == timer_gen
                {
                    entry.phase = ToastPhase::Exiting;
                    entry.timer_gen += 1;
                    entry.visible_started = None;
                    if host.last_frame.is_none() {
                        host.last_frame = Some(Instant::now());
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(entry) = self.toasts.iter_mut().find(|t| t.id == id)
            && entry.phase != ToastPhase::Exiting
        {
            entry.phase = ToastPhase::Exiting;
            entry.timer_gen += 1;
            entry.visible_started = None;
            if self.last_frame.is_none() {
                self.last_frame = Some(Instant::now());
            }
            cx.notify();
        }
    }

    pub(super) fn set_hovered(&mut self, id: u64, hovered: bool, cx: &mut Context<Self>) {
        let mut schedule: Option<(u64, Duration)> = None;
        let mut changed = false;

        if let Some(entry) = self.toasts.iter_mut().find(|t| t.id == id) {
            if entry.hovered == hovered {
                return;
            }
            entry.hovered = hovered;
            changed = true;

            if entry.phase == ToastPhase::Visible {
                if hovered {
                    if let Some(started) = entry.visible_started.take() {
                        entry.elapsed_visible =
                            entry.elapsed_visible.saturating_add(started.elapsed());
                    }
                    entry.timer_gen += 1;
                } else {
                    entry.visible_started = Some(Instant::now());
                    entry.timer_gen += 1;
                    let remaining = entry.remaining_duration();
                    if remaining.is_zero() {
                        entry.phase = ToastPhase::Exiting;
                        entry.visible_started = None;
                    } else {
                        schedule = Some((entry.timer_gen, remaining));
                    }
                }
            }
        }

        if let Some((timer_gen, remaining)) = schedule {
            self.schedule_dismiss(id, timer_gen, remaining, cx);
        }

        if changed {
            if self.last_frame.is_none() {
                self.last_frame = Some(Instant::now());
            }
            cx.notify();
        }
    }

    fn step_animations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.toasts.is_empty() {
            self.last_frame = None;
            return;
        }

        let now = Instant::now();
        let dt = self
            .last_frame
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(0.016);
        let reduce_motion = cx.reduce_motion();

        let appear_in_cfg = SpringConfig::new(420.0, 28.0, 1.0);
        let appear_out_cfg = SpringConfig::new(380.0, 32.0, 1.0);
        let expand_cfg = SpringConfig::new(320.0, 27.0, 1.0);
        let collapse_cfg = SpringConfig::new(380.0, 32.0, 1.0);
        let hover_cfg = SpringConfig::new(300.0, 28.0, 1.0);

        let mut needs_more_frames = false;
        let mut to_schedule = Vec::new();
        let mut remove_ids = Vec::new();

        for entry in &mut self.toasts {
            let hover_target = if entry.hovered && entry.phase != ToastPhase::Exiting {
                1.0
            } else {
                0.0
            };
            if reduce_motion {
                entry.hover_spring = SpringState {
                    position: hover_target,
                    velocity: 0.0,
                };
            } else if !hover_cfg.is_settled(entry.hover_spring, hover_target, 0.002) {
                entry.hover_spring = hover_cfg.step(entry.hover_spring, hover_target, dt);
                needs_more_frames = true;
            } else {
                entry.hover_spring = SpringState {
                    position: hover_target,
                    velocity: 0.0,
                };
            }

            match entry.phase {
                ToastPhase::Entering => {
                    if reduce_motion {
                        entry.appear_spring = SpringState {
                            position: 1.0,
                            velocity: 0.0,
                        };
                        entry.enter_elapsed = EXPAND_DELAY_SECS;
                        entry.expand_spring = SpringState {
                            position: 1.0,
                            velocity: 0.0,
                        };
                        entry.phase = ToastPhase::Visible;
                        if !entry.hovered {
                            entry.visible_started = Some(now);
                            entry.timer_gen += 1;
                            to_schedule.push((
                                entry.id,
                                entry.timer_gen,
                                entry.remaining_duration(),
                            ));
                        }
                        continue;
                    }

                    entry.enter_elapsed += dt;
                    entry.appear_spring = appear_in_cfg.step(entry.appear_spring, 1.0, dt);
                    let appear_settled = appear_in_cfg.is_settled(entry.appear_spring, 1.0, 0.002);

                    let expand_settled = if entry.enter_elapsed >= EXPAND_DELAY_SECS {
                        entry.expand_spring = expand_cfg.step(entry.expand_spring, 1.0, dt);
                        expand_cfg.is_settled(entry.expand_spring, 1.0, 0.002)
                    } else {
                        false
                    };

                    if appear_settled && expand_settled {
                        entry.appear_spring = SpringState {
                            position: 1.0,
                            velocity: 0.0,
                        };
                        entry.expand_spring = SpringState {
                            position: 1.0,
                            velocity: 0.0,
                        };
                        entry.phase = ToastPhase::Visible;
                        if !entry.hovered {
                            entry.visible_started = Some(now);
                            entry.timer_gen += 1;
                            to_schedule.push((
                                entry.id,
                                entry.timer_gen,
                                entry.remaining_duration(),
                            ));
                        }
                    } else {
                        needs_more_frames = true;
                    }
                }
                ToastPhase::Visible => {}
                ToastPhase::Exiting => {
                    if reduce_motion {
                        remove_ids.push(entry.id);
                        continue;
                    }

                    entry.expand_spring = collapse_cfg.step(entry.expand_spring, 0.0, dt);
                    if entry.expand_spring.position <= 0.18 {
                        entry.appear_spring = appear_out_cfg.step(entry.appear_spring, 0.0, dt);
                    }

                    if entry.expand_spring.position <= 0.02 && entry.appear_spring.position <= 0.02
                    {
                        remove_ids.push(entry.id);
                    } else {
                        needs_more_frames = true;
                    }
                }
            }
        }

        if !remove_ids.is_empty() {
            self.toasts.retain(|t| !remove_ids.contains(&t.id));
        }

        for (id, timer_gen, delay) in to_schedule {
            self.schedule_dismiss(id, timer_gen, delay, cx);
        }

        if needs_more_frames {
            self.last_frame = Some(now);
            if !self.frame_scheduled {
                self.frame_scheduled = true;
                cx.on_next_frame(window, |this, _, cx| {
                    this.frame_scheduled = false;
                    cx.notify();
                });
                window.request_animation_frame();
            }
        } else {
            self.last_frame = None;
        }
    }
}

impl Render for ToasterHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drain_queue(cx);
        self.step_animations(window, cx);

        if self.toasts.is_empty() {
            return div().into_any_element();
        }

        let viewport = window.viewport_size();
        let mut overlays = Vec::new();

        for position in ALL_POSITIONS {
            let mut items = Vec::new();
            for entry in &self.toasts {
                if entry.position == position {
                    let el = render_toast(entry, cx);
                    items.push(el);
                }
            }

            if items.is_empty() {
                continue;
            }

            let (anchor, pos_pt, stack) = match position {
                NotifyPosition::TopLeft => (
                    Anchor::TopLeft,
                    point(px(EDGE_MARGIN), px(EDGE_MARGIN)),
                    div().flex().flex_col().items_start(),
                ),
                NotifyPosition::TopCenter => (
                    Anchor::TopCenter,
                    point(viewport.width * 0.5, px(EDGE_MARGIN)),
                    div().flex().flex_col().items_center(),
                ),
                NotifyPosition::TopRight => (
                    Anchor::TopRight,
                    point(viewport.width - px(EDGE_MARGIN), px(EDGE_MARGIN)),
                    div().flex().flex_col().items_end(),
                ),
                NotifyPosition::BottomLeft => (
                    Anchor::BottomLeft,
                    point(px(EDGE_MARGIN), viewport.height - px(EDGE_MARGIN)),
                    div().flex().flex_col_reverse().items_start(),
                ),
                NotifyPosition::BottomRight => (
                    Anchor::BottomRight,
                    point(
                        viewport.width - px(EDGE_MARGIN),
                        viewport.height - px(EDGE_MARGIN),
                    ),
                    div().flex().flex_col_reverse().items_end(),
                ),
            };

            let stack = stack.gap(px(10.)).children(items);

            overlays.push(
                deferred(anchored().anchor(anchor).position(pos_pt).child(stack))
                    .with_priority(LAYER_TOAST),
            );
        }

        div().children(overlays).into_any_element()
    }
}
