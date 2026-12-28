use std::time::Duration;

use gpui::{
    App, BorrowAppContext, Empty, Global, Hsla, IntoElement, RenderOnce, SharedString, Window,
};

use crate::components::toaster::host::{get_host, init_host};

mod host;
mod toast_view;

pub const LAYER_TOAST: usize = 200;
const DEFAULT_DURATION: Duration = Duration::from_millis(4200);

#[derive(Clone, Debug)]
pub enum NotifyType {
    Success,
    Warning,
    Error,
    Info,
    Custom {
        color: Hsla,
        icon: Option<SharedString>,
    },
}

impl NotifyType {
    pub fn custom(color: impl Into<Hsla>) -> Self {
        Self::Custom {
            color: color.into(),
            icon: None,
        }
    }

    pub fn custom_with_icon(color: impl Into<Hsla>, icon: impl Into<SharedString>) -> Self {
        Self::Custom {
            color: color.into(),
            icon: Some(icon.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NotifyPosition {
    TopLeft,
    #[default]
    TopCenter,
    TopRight,
    BottomLeft,
    BottomRight,
}

pub(super) struct ToastSpec {
    pub kind: NotifyType,
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub position: NotifyPosition,
    pub duration: Duration,
}

#[derive(Default)]
pub(super) struct ToastQueue {
    pub pending: Vec<ToastSpec>,
}

impl Global for ToastQueue {}

pub struct ToastBuilder<'a> {
    cx: &'a mut App,
    kind: NotifyType,
    title: SharedString,
    description: Option<SharedString>,
    position: NotifyPosition,
    duration: Duration,
}

impl<'a> ToastBuilder<'a> {
    pub fn position(mut self, position: NotifyPosition) -> Self {
        self.position = position;
        self
    }

    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    pub fn send(self) {
        let spec = ToastSpec {
            kind: self.kind,
            title: self.title,
            description: self.description,
            position: self.position,
            duration: self.duration,
        };
        if let Some(host) = get_host(self.cx) {
            host.update(self.cx, |host, cx| host.enqueue(spec, cx));
            return;
        }
        if !self.cx.has_global::<ToastQueue>() {
            self.cx.set_global(ToastQueue::default());
        }
        self.cx.update_global::<ToastQueue, _>(|queue, _| {
            queue.pending.push(spec);
        });
    }
}

pub trait ToasterExt {
    fn toast(
        &mut self,
        kind: NotifyType,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> ToastBuilder<'_>;
}

impl ToasterExt for App {
    fn toast(
        &mut self,
        kind: NotifyType,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> ToastBuilder<'_> {
        let desc_shared: SharedString = description.into();
        let description = if desc_shared.trim().is_empty() {
            None
        } else {
            Some(desc_shared)
        };

        ToastBuilder {
            cx: self,
            kind,
            title: title.into(),
            description,
            position: NotifyPosition::default(),
            duration: DEFAULT_DURATION,
        }
    }
}

#[derive(IntoElement)]
pub struct Toaster;

impl Toaster {
    pub fn new() -> Self {
        Self
    }

    pub fn init(cx: &mut App) {
        init_host(cx);
    }
}

impl Default for Toaster {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Toaster {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        match get_host(cx) {
            Some(host) => host.into_any_element(),
            None => Empty.into_any_element(),
        }
    }
}
