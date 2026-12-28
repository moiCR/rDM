use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, ElementId, Empty, FontWeight, Hsla, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, StatefulInteractiveElement, Styled, Window,
    div, px, svg, transparent_black,
};

use crate::{
    components::transition::{InteractionTransition, InteractiveState, lerp_hsla},
    lang::ActiveLang,
    state::{CoreContext, UpdaterStatus},
    theme::ActiveTheme,
};

const ANIM_DURATION: Duration = Duration::from_millis(160);

pub struct UpdateBanner {
    dismissed_version: Option<String>,
    action_interaction: InteractionTransition,
    action_prev: Option<InteractiveState>,
    action_curr: InteractiveState,
    action_gen: usize,
    dismiss_interaction: InteractionTransition,
    dismiss_prev: Option<InteractiveState>,
    dismiss_curr: InteractiveState,
    dismiss_gen: usize,
}

impl UpdateBanner {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            dismissed_version: None,
            action_interaction: InteractionTransition::default(),
            action_prev: None,
            action_curr: InteractiveState::Idle,
            action_gen: 0,
            dismiss_interaction: InteractionTransition::default(),
            dismiss_prev: None,
            dismiss_curr: InteractiveState::Idle,
            dismiss_gen: 0,
        }
    }

    fn action_bg(state: InteractiveState, cx: &App) -> Hsla {
        let theme = cx.theme();
        match state {
            InteractiveState::Idle => Hsla::from(theme.accent()),
            InteractiveState::Hovered | InteractiveState::Pressed => {
                Hsla::from(theme.accent_hover())
            }
        }
    }

    fn dismiss_bg(state: InteractiveState, cx: &App) -> Hsla {
        let theme = cx.theme();
        match state {
            InteractiveState::Idle => transparent_black(),
            InteractiveState::Hovered => Hsla::from(theme.bg_hover()).opacity(0.65),
            InteractiveState::Pressed => Hsla::from(theme.bg_active()).opacity(0.65),
        }
    }
}

impl Render for UpdateBanner {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = cx.tasks_model().read(cx).updater_status().clone();

        let (version, title, subtitle, action_label, is_relaunch, can_dismiss, is_busy) =
            match &status {
                UpdaterStatus::Available(pending) => {
                    if self.dismissed_version.as_deref() == Some(pending.info.version.as_str()) {
                        return Empty.into_any_element();
                    }
                    (
                        pending.info.version.clone(),
                        format!("rDM v{}", pending.info.version),
                        cx.lang().get("updater.banner_available"),
                        Some(cx.lang().get("updater.install")),
                        false,
                        true,
                        false,
                    )
                }
                UpdaterStatus::Downloading {
                    info,
                    downloaded_bytes,
                    total_bytes,
                } => {
                    let pct = downloaded_bytes
                        .saturating_mul(100)
                        .checked_div(*total_bytes)
                        .map_or(0, |v| v.min(100));
                    (
                        info.version.clone(),
                        format!("rDM v{}", info.version),
                        cx.lang().get_with(
                            "updater.banner_downloading",
                            &[("percent", &pct.to_string())],
                        ),
                        None,
                        false,
                        false,
                        true,
                    )
                }
                UpdaterStatus::Verifying { info } => (
                    info.version.clone(),
                    format!("rDM v{}", info.version),
                    cx.lang().get("updater.verifying"),
                    None,
                    false,
                    false,
                    true,
                ),
                UpdaterStatus::Installing { info } => (
                    info.version.clone(),
                    format!("rDM v{}", info.version),
                    cx.lang().get("updater.installing"),
                    None,
                    false,
                    false,
                    true,
                ),
                UpdaterStatus::ReadyToRestart { version } => (
                    version.clone(),
                    format!("rDM v{version}"),
                    cx.lang().get("updater.banner_ready"),
                    Some(cx.lang().get("updater.restart_app")),
                    true,
                    false,
                    false,
                ),
                _ => return Empty.into_any_element(),
            };

        let (_, next_action) = self.action_interaction.states();
        if self.action_prev.is_none() {
            self.action_prev = Some(next_action);
            self.action_curr = next_action;
        } else if self.action_curr != next_action {
            self.action_prev = Some(self.action_curr);
            self.action_curr = next_action;
            self.action_gen += 1;
        }

        let (_, next_dismiss) = self.dismiss_interaction.states();
        if self.dismiss_prev.is_none() {
            self.dismiss_prev = Some(next_dismiss);
            self.dismiss_curr = next_dismiss;
        } else if self.dismiss_curr != next_dismiss {
            self.dismiss_prev = Some(self.dismiss_curr);
            self.dismiss_curr = next_dismiss;
            self.dismiss_gen += 1;
        }

        let from_action = Self::action_bg(self.action_prev.unwrap_or(next_action), cx);
        let to_action = Self::action_bg(next_action, cx);
        let action_gen = self.action_gen;
        let action_anim = action_gen > 0 && self.action_interaction.is_animating(ANIM_DURATION);

        let from_dismiss = Self::dismiss_bg(self.dismiss_prev.unwrap_or(next_dismiss), cx);
        let to_dismiss = Self::dismiss_bg(next_dismiss, cx);
        let dismiss_gen = self.dismiss_gen;
        let dismiss_anim = dismiss_gen > 0 && self.dismiss_interaction.is_animating(ANIM_DURATION);

        let theme = cx.theme();
        let card_bg = Hsla::from(theme.bg_elevated());
        let border = Hsla::from(theme.border()).opacity(0.65);
        let fg = Hsla::from(theme.color());
        let muted = Hsla::from(theme.color_muted());
        let accent_fg = Hsla::from(theme.accent_fg());

        let dismiss_btn = can_dismiss.then(|| {
            let icon_box = div()
                .size(px(22.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .child(svg().path("icons/x.svg").size(px(12.)).text_color(muted));

            let visual = if !dismiss_anim {
                icon_box.bg(to_dismiss).into_any_element()
            } else {
                icon_box
                    .with_animation(
                        ElementId::Name(format!("update-dismiss-anim-{dismiss_gen}").into()),
                        Animation::new(ANIM_DURATION).with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                        move |el, delta| el.bg(lerp_hsla(from_dismiss, to_dismiss, delta)),
                    )
                    .into_any_element()
            };

            let dismissed_ver = version.clone();
            div()
                .id("update-banner-dismiss")
                .cursor_pointer()
                .flex_shrink_0()
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if this.dismiss_interaction.set_hovered(*hovered) {
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.dismiss_interaction.set_pressed(true) {
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.dismiss_interaction.set_pressed(false) {
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.dismiss_interaction.set_pressed(false) {
                            cx.notify();
                        }
                    }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.dismissed_version = Some(dismissed_ver.clone());
                    cx.notify();
                }))
                .child(visual)
        });

        let action_btn = action_label.map(|label| {
            let btn_box = div()
                .w_full()
                .h(px(30.))
                .rounded(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(accent_fg)
                .child(label);

            let visual = if !action_anim {
                btn_box.bg(to_action).into_any_element()
            } else {
                btn_box
                    .with_animation(
                        ElementId::Name(format!("update-action-anim-{action_gen}").into()),
                        Animation::new(ANIM_DURATION).with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                        move |el, delta| el.bg(lerp_hsla(from_action, to_action, delta)),
                    )
                    .into_any_element()
            };

            div()
                .id("update-banner-action")
                .w_full()
                .cursor_pointer()
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if this.action_interaction.set_hovered(*hovered) {
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.action_interaction.set_pressed(true) {
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.action_interaction.set_pressed(false) {
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.action_interaction.set_pressed(false) {
                            cx.notify();
                        }
                    }),
                )
                .on_click(move |_, _, cx| {
                    if is_relaunch {
                        crate::state::relaunch_app(cx);
                    } else {
                        let tasks = cx.tasks_model().clone();
                        tasks.update(cx, |m, cx| m.install_update(cx));
                    }
                })
                .child(visual)
        });

        div()
            .w_full()
            .mb(px(8.))
            .p(px(10.))
            .rounded(px(14.))
            .bg(card_bg)
            .border_1()
            .border_color(border)
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        svg()
                                            .path(if is_busy {
                                                "icons/refresh.svg"
                                            } else {
                                                "icons/download.svg"
                                            })
                                            .size(px(13.))
                                            .flex_shrink_0()
                                            .text_color(theme.accent()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .truncate()
                                            .child(title),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(muted)
                                    .truncate()
                                    .child(subtitle),
                            ),
                    )
                    .children(dismiss_btn),
            )
            .children(action_btn)
            .into_any_element()
    }
}
