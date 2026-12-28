use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, ElementId, Hsla, IntoElement, ParentElement, Rgba, Styled, div, px,
};

#[derive(Default)]
pub struct StateTransition {
    was_active: bool,
    generation: usize,
}

impl StateTransition {
    pub fn sync(&mut self, active: bool) {
        if self.was_active != active {
            self.was_active = active;
            self.generation += 1;
        }
    }

    pub fn generation(&self) -> usize {
        self.generation
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InteractiveState {
    #[default]
    Idle,
    Hovered,
    Pressed,
}

#[derive(Default)]
pub struct InteractionTransition {
    hovered: bool,
    pressed: bool,
    prev: InteractiveState,
    current: InteractiveState,
    generation: usize,
    changed_at: Option<Instant>,
}

impl InteractionTransition {
    pub fn set_hovered(&mut self, hovered: bool) -> bool {
        self.hovered = hovered;
        if !hovered {
            self.pressed = false;
        }
        self.update()
    }

    pub fn set_pressed(&mut self, pressed: bool) -> bool {
        self.pressed = pressed;
        self.update()
    }

    fn update(&mut self) -> bool {
        let next = if self.pressed {
            InteractiveState::Pressed
        } else if self.hovered {
            InteractiveState::Hovered
        } else {
            InteractiveState::Idle
        };

        if next != self.current {
            self.prev = self.current;
            self.current = next;
            self.generation += 1;
            self.changed_at = Some(Instant::now());
            true
        } else {
            false
        }
    }

    pub fn is_animating(&self, duration: Duration) -> bool {
        self.prev != self.current && self.changed_at.is_some_and(|t| t.elapsed() < duration)
    }

    pub fn reset(&mut self) -> bool {
        let changed = self.hovered
            || self.pressed
            || self.prev != InteractiveState::Idle
            || self.current != InteractiveState::Idle
            || self.changed_at.is_some();
        self.hovered = false;
        self.pressed = false;
        self.prev = InteractiveState::Idle;
        self.current = InteractiveState::Idle;
        self.changed_at = None;
        changed
    }

    pub fn states(&self) -> (InteractiveState, InteractiveState) {
        (self.prev, self.current)
    }

    pub fn generation(&self) -> usize {
        self.generation
    }
}

pub fn lerp_rgba(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let a = lerp_f32(from.a, to.a, t);
    if a <= 1e-5 {
        return Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
    }
    Rgba {
        r: (lerp_f32(from.r * from.a, to.r * to.a, t) / a).clamp(0.0, 1.0),
        g: (lerp_f32(from.g * from.a, to.g * to.a, t) / a).clamp(0.0, 1.0),
        b: (lerp_f32(from.b * from.a, to.b * to.a, t) / a).clamp(0.0, 1.0),
        a: a.clamp(0.0, 1.0),
    }
}

pub fn lerp_hsla(from: Hsla, to: Hsla, t: f32) -> Hsla {
    Hsla::from(lerp_rgba(Rgba::from(from), Rgba::from(to), t))
}

pub fn lerp_f32(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

pub fn fade_reveal(
    id: impl Into<ElementId>,
    delay_ms: u64,
    duration_ms: u64,
    offset_x: f32,
    content: impl IntoElement,
) -> impl IntoElement {
    let total_ms = (delay_ms + duration_ms).max(1);
    let total = total_ms as f32;
    let delay = delay_ms as f32;
    let duration = duration_ms.max(1) as f32;

    div().child(content).with_animation(
        id,
        Animation::new(Duration::from_millis(total_ms)),
        move |el, delta| {
            let elapsed = delta * total;
            let raw_t = ((elapsed - delay) / duration).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - raw_t).powi(4);
            el.opacity(eased).ml(px(offset_x * (1.0 - eased)))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_clears_stuck_hover_and_pressed_state() {
        let mut t = InteractionTransition::default();
        assert!(!t.reset());

        assert!(t.set_hovered(true));
        assert!(t.set_pressed(true));
        assert_eq!(
            t.states(),
            (InteractiveState::Hovered, InteractiveState::Pressed)
        );
        assert!(t.is_animating(Duration::from_millis(200)));

        assert!(t.reset());
        assert_eq!(t.states(), (InteractiveState::Idle, InteractiveState::Idle));
        assert!(!t.is_animating(Duration::from_millis(200)));
        assert!(!t.reset());
    }

    #[test]
    fn is_animating_expires_after_duration() {
        let mut t = InteractionTransition::default();
        assert!(t.set_hovered(true));
        assert!(!t.is_animating(Duration::ZERO));
        assert!(t.is_animating(Duration::from_secs(5)));
    }
}
