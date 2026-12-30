use std::time::Instant;

use gpui::*;
use gpui_pages::{PageLayout, router};
use rdm_config::QueueCompletionAction;

use crate::{
    components::{Button, morph_component::Morph, toaster::Toaster},
    filters::{DownloadsFilterGlobal, DownloadsFilterState},
    lang::ActiveLang,
    layout::{
        NavigationStyle, SidebarState,
        sidebar::{Dock, Sidebar},
        titlebar::TitleBar,
        toggle_sidebar,
    },
    modals::{
        CommandPaletteModal, DownloadInspectorModal, NewDownloadModal, OpenFileConfirmModal,
        SettingsModal,
    },
    state::CoreContext,
    theme::ActiveTheme,
};

pub(crate) struct RootLayout {
    titlebar: Entity<TitleBar>,
    sidebar: Entity<Sidebar>,
    settings_morph: Entity<Morph>,
    inspector_morph: Entity<Morph>,
    open_file_confirm_morph: Entity<Morph>,
}

impl PageLayout for RootLayout {
    fn new(cx: &mut Context<Self>) -> Self {
        Toaster::init(cx);
        let filter_entity = cx.new(|_| DownloadsFilterState::default());
        cx.set_global(DownloadsFilterGlobal(filter_entity));
        let titlebar = cx.new(TitleBar::new);
        let sidebar = cx.new(Sidebar::new);
        let settings_morph = SettingsModal::create_morph(cx);
        let inspector_morph = DownloadInspectorModal::create_morph(cx);
        let open_file_confirm_morph = OpenFileConfirmModal::create_morph(cx);
        Self {
            titlebar,
            sidebar,
            settings_morph,
            inspector_morph,
            open_file_confirm_morph,
        }
    }

    fn on_mount(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(manager) = router(window, cx) {
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.bind_router(&manager, cx));
            self.titlebar
                .update(cx, |titlebar, cx| titlebar.bind_router(&manager, cx));
        }
    }

    fn render(
        &mut self,
        child: AnyView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let dock = NavigationStyle::from_key(&cx.core().config().ui_config().sidebar_style)
            == NavigationStyle::Dock;
        self.titlebar
            .update(cx, |bar, _| bar.set_show_sidebar_toggle(!dock));
        let collapsed = cx
            .try_global::<SidebarState>()
            .map(|state| state.collapsed)
            .unwrap_or(false);

        let focus_handle = window
            .use_keyed_state("app-layout-focus", cx, |window, cx| {
                let handle = cx.focus_handle();
                let initial_focus = handle.clone();
                window.defer(cx, move |window, cx| {
                    if window.focused(cx).is_none() {
                        window.focus(&initial_focus, cx);
                    }
                });
                handle
            })
            .read(cx)
            .clone();

        let spring_config = SpringConfig::new(200.0, 24.0, 1.0);
        let collapse_spring = SpringAnimation::new(spring_config).to(!collapsed);
        let radii = gpui_kit::component::window_corner_radii(window, cx);

        let pending_power = cx.tasks_model().read(cx).pending_power_action().cloned();
        let power_banner = pending_power.map(|pending| {
            let secs = pending
                .deadline
                .saturating_duration_since(Instant::now())
                .as_secs();
            let action_label = match pending.action {
                QueueCompletionAction::QuitApp => cx.lang().get("scheduler.action_quit"),
                QueueCompletionAction::Sleep => cx.lang().get("scheduler.action_sleep"),
                QueueCompletionAction::Shutdown => cx.lang().get("scheduler.action_shutdown"),
                _ => SharedString::default(),
            };
            let msg = cx.lang().get_with(
                "scheduler.countdown_banner",
                &[
                    ("action", action_label.as_ref()),
                    ("seconds", &secs.to_string()),
                ],
            );
            let tasks_cancel = cx.tasks_model().clone();
            let warning = cx.theme().warning();
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .py_2()
                .mx_5()
                .mt_2()
                .rounded(px(14.0))
                .bg(warning.opacity(0.14))
                .border_1()
                .border_color(warning.opacity(0.35))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().text_color())
                        .child(msg),
                )
                .child(
                    Button::new("btn-cancel-power-action")
                        .label(cx.lang().get("common.cancel"))
                        .rounded(px(16.0))
                        .h(px(26.0))
                        .on_click(move |_, _, cx| {
                            tasks_cancel.update(cx, |m, cx| m.cancel_pending_power_action(cx));
                        }),
                )
        });

        div()
            .relative()
            .track_focus(&focus_handle)
            .key_context("AppLayout")
            .on_key_down(move |event, window, cx| {
                let cmd = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
                if !dock && cmd && event.keystroke.key.eq_ignore_ascii_case("b") {
                    toggle_sidebar(window, cx);
                } else if cmd && event.keystroke.key.eq_ignore_ascii_case("n") {
                    NewDownloadModal::open(None, window, cx);
                    cx.stop_propagation();
                } else if cmd && event.keystroke.key.eq_ignore_ascii_case("k") {
                    CommandPaletteModal::open(window, cx);
                    cx.stop_propagation();
                }
            })
            .flex()
            .flex_col()
            .size_full()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .font_family("Geist")
            .bg(cx.theme().background())
            .text_color(cx.theme().text_color())
            .child(self.titlebar.clone())
            .children(power_banner)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children((!dock).then(|| {
                        div()
                            .id("sidebar-container")
                            .overflow_hidden()
                            .h_full()
                            .child(self.sidebar.clone())
                            .with_spring(
                                "sidebar-collapse-animation",
                                collapse_spring,
                                move |this, phase| {
                                    let width = phase.interpolate_clamped(px(0.0), px(200.0));
                                    this.w(width)
                                },
                            )
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .size_full()
                            .overflow_hidden()
                            .child(child),
                    ),
            )
            .children(dock.then_some(Dock))
            .child(self.settings_morph.clone())
            .child(self.inspector_morph.clone())
            .child(self.open_file_confirm_morph.clone())
            .child(Toaster::new())
    }
}
