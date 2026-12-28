use std::collections::HashMap;

use chrono::{DateTime, Local};
use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::component::button::ButtonRounded;
use gpui_pages::{Page, PageAnimation, PageOptions};
use uuid::Uuid;

use crate::{
    components::{
        IconButton,
        download_card::download_card_surface,
        morph_component::{Morph, MorphHandle, MorphPlacement, MorphSurface},
    },
    lang::ActiveLang,
    modals::notification_detail::NotificationDetailView,
    notifications::{AppNotification, NotificationKind, NotificationsModel},
    state::CoreContext,
    theme::ActiveTheme,
};

pub struct NotificationsPage {
    card_morphs: HashMap<Uuid, Entity<Morph>>,
    _notif_sub: Subscription,
}

impl NotificationsPage {
    fn sync_card_morphs(&mut self, model: &Entity<NotificationsModel>, cx: &mut Context<Self>) {
        let ids: Vec<Uuid> = model.read(cx).items().iter().map(|item| item.id).collect();
        let active: std::collections::HashSet<Uuid> = ids.iter().copied().collect();
        self.card_morphs
            .retain(|id, morph| active.contains(id) || morph.read(cx).is_open());

        for notif_id in ids {
            if self.card_morphs.contains_key(&notif_id) {
                continue;
            }
            let notif_key = notif_id.as_u64_pair().0;
            let model_for_card = model.clone();
            let morph = cx.new(|_| {
                Morph::new(format!("notification-card-morph-{notif_key}"))
                    .full_width(true)
                    .from(move |handle, _window, cx| {
                        let theme = cx.theme();
                        let item = model_for_card.read(cx).get(notif_id).cloned();
                        match item {
                            Some(item) => Self::render_card(
                                &item,
                                handle,
                                theme.surface(),
                                theme.surface_hover(),
                                theme.border(),
                                theme.text_color(),
                                theme.text_muted(),
                                theme.accent(),
                                theme.completed(),
                                theme.downloading(),
                                theme.error(),
                                cx,
                            )
                            .into_any_element(),
                            None => gpui::Empty.into_any_element(),
                        }
                    })
                    .from_surface(MorphSurface::rdm_modal)
                    .to(move |handle, _, cx| {
                        cx.new(|cx| NotificationDetailView::new(notif_id, handle, cx))
                            .into()
                    })
                    .to_surface(MorphSurface::rdm_modal)
                    .placement(MorphPlacement::Center)
            });
            self.card_morphs.insert(notif_id, morph);
        }
    }
}

impl Page for NotificationsPage {
    fn new(cx: &mut Context<Self>) -> Self {
        let notifications = cx.notifications().clone();
        let _notif_sub = cx.observe(&notifications, |this, model, cx| {
            this.sync_card_morphs(&model, cx);
            cx.notify();
        });
        let mut page = Self {
            card_morphs: HashMap::new(),
            _notif_sub,
        };
        page.sync_card_morphs(&notifications, cx);
        page
    }

    fn options() -> PageOptions {
        PageOptions::default().on_open(PageAnimation::SlideUpFade)
    }

    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let surface = theme.surface();
        let surface_hover = theme.surface_hover();
        let border = theme.border();
        let text_color = theme.text_color();
        let text_muted = theme.text_muted();

        let notifications_model = cx.notifications().clone();
        let cards: Vec<Entity<Morph>> = notifications_model
            .read(cx)
            .items()
            .iter()
            .filter_map(|item| self.card_morphs.get(&item.id).cloned())
            .collect();
        let unread = notifications_model.read(cx).unread_count();
        let is_empty = cards.is_empty();

        let mark_all_model = notifications_model.clone();
        let clear_model = notifications_model.clone();

        div()
            .flex()
            .flex_col()
            .size_full()
            .text_color(text_color)
            .p_5()
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .rounded(px(16.0))
                    .bg(surface)
                    .border_1()
                    .border_color(border)
                    .overflow_hidden()
                    .when(is_empty, |panel| {
                        panel.items_center().justify_center().child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_2()
                                .child(
                                    svg()
                                        .path("icons/bell.svg")
                                        .size_8()
                                        .text_color(text_muted),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(text_color)
                                        .child(cx.lang().get("notifications.empty_title")),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(text_muted)
                                        .child(cx.lang().get("notifications.empty_subtitle")),
                                ),
                        )
                    })
                    .when(!is_empty, |panel| {
                        let has_unread = unread > 0;
                        panel
                            .child(
                                div()
                                    .id("notifications-cards-scroll")
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_y_scroll()
                                    .px_5()
                                    .pt_5()
                                    .pb_16()
                                    .child(div().w_full().flex().flex_col().gap_3().children(cards)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .right_0()
                                    .h(px(20.0))
                                    .bg(linear_gradient(
                                        180.0,
                                        linear_color_stop(surface, 0.0),
                                        linear_color_stop(surface.opacity(0.0), 1.0),
                                    )),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .right_0()
                                    .h(px(56.0))
                                    .bg(linear_gradient(
                                        180.0,
                                        linear_color_stop(surface.opacity(0.0), 0.0),
                                        linear_color_stop(surface, 1.0),
                                    )),
                            )
                            .child(
                                div()
                                    .id("notifications-actions-dock")
                                    .absolute()
                                    .right_4()
                                    .bottom_4()
                                    .occlude()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .p_1()
                                    .rounded_full()
                                    .bg(linear_gradient(
                                        180.0,
                                        linear_color_stop(surface_hover, 0.0),
                                        linear_color_stop(surface, 1.0),
                                    ))
                                    .border_1()
                                    .border_color(border)
                                    .shadow_lg()
                                    .child(
                                        IconButton::new(
                                            "notifications-mark-all-read",
                                            "icons/check-check.svg",
                                        )
                                        .size(px(34.0))
                                        .icon_size(px(16.0))
                                        .rounded(ButtonRounded::Size(px(99.0)))
                                        .color(if has_unread { text_color } else { text_muted })
                                        .hover_bg(surface_hover)
                                        .disabled(!has_unread)
                                        .tooltip(cx.lang().get("notifications.mark_all_read"))
                                        .on_click(move |_, _, cx| {
                                            mark_all_model.update(cx, |m, cx| m.mark_all_read(cx));
                                        }),
                                    )
                                    .child(
                                        IconButton::new(
                                            "notifications-clear-all",
                                            "icons/eraser.svg",
                                        )
                                        .size(px(34.0))
                                        .icon_size(px(16.0))
                                        .rounded(ButtonRounded::Size(px(99.0)))
                                        .color(text_muted)
                                        .hover_bg(surface_hover)
                                        .tooltip(cx.lang().get("notifications.clear_all"))
                                        .on_click(move |_, _, cx| {
                                            clear_model.update(cx, |m, cx| m.clear(cx));
                                        }),
                                    ),
                            )
                    }),
            )
    }
}

impl NotificationsPage {
    #[allow(clippy::too_many_arguments)]
    fn render_card(
        item: &AppNotification,
        morph_handle: MorphHandle,
        surface: Rgba,
        surface_hover: Rgba,
        border: Rgba,
        text_color: Rgba,
        text_muted: Rgba,
        accent: Rgba,
        completed: Rgba,
        downloading: Rgba,
        error_color: Rgba,
        cx: &App,
    ) -> impl IntoElement {
        let notif_id = item.id;
        let notif_key = notif_id.as_u64_pair().0;

        let (badge_color, title, subtitle) = match &item.kind {
            NotificationKind::DownloadStarted { file_name, .. } => (
                downloading,
                cx.lang().get("notifications.download_started"),
                file_name.clone(),
            ),
            NotificationKind::DownloadCompleted { file_name, .. } => (
                completed,
                cx.lang().get("notifications.download_completed"),
                file_name.clone(),
            ),
            NotificationKind::DownloadFailed {
                file_name, error, ..
            } => (
                error_color,
                cx.lang().get("notifications.download_failed"),
                format!("{file_name} — {error}"),
            ),
            NotificationKind::UpdateAvailable { info } => (
                accent,
                cx.lang()
                    .get_with("titlebar.update_available", &[("version", &info.version)]),
                cx.lang().get("notifications.view_changelog").to_string(),
            ),
        };

        let timestamp = DateTime::from_timestamp(item.created_at, 0)
            .map(|dt| dt.with_timezone(&Local).format("%H:%M · %d/%m").to_string())
            .unwrap_or_default();

        download_card_surface(surface, surface_hover, border)
            .id(("notification-card", notif_key))
            .relative()
            .cursor_pointer()
            .w_full()
            .min_w_0()
            .p_4()
            .flex()
            .flex_col()
            .gap_2p5()
            .on_click(move |_, window, cx| {
                let notifications = cx.notifications().clone();
                notifications.update(cx, |model, cx| {
                    model.mark_read(notif_id, cx);
                });
                morph_handle.open(window, cx);
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(div().size_2().rounded_full().flex_shrink_0().bg(badge_color))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(text_color)
                                    .truncate()
                                    .child(title),
                            ),
                    )
                    .when(!item.read, |row| {
                        row.child(div().size_2().rounded_full().flex_shrink_0().bg(accent))
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(text_muted)
                    .truncate()
                    .child(subtitle),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt_1()
                    .text_xs()
                    .text_color(text_muted)
                    .child(timestamp)
                    .child(cx.lang().get("notifications.open_detail")),
            )
    }
}
