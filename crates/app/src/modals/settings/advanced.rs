use std::sync::Arc;

use gpui::*;
use gpui_kit::{base::Disableable, component::switch::Switch};

#[cfg(any(windows, target_os = "linux"))]
use super::{DesktopPreference, DesktopPreferences};
use super::{ModalPalette, SettingsInputs, SettingsModal};
use crate::{
    components::{Input, ProgressBar},
    lang::ActiveLang,
    state::{CoreContext, UpdaterStatus},
    theme::ActiveTheme,
};

impl SettingsModal {
    pub(super) fn render_advanced(
        inputs: &SettingsInputs,
        palette: ModalPalette,
        config_manager: &Arc<rdm_config::ConfigManager>,
        auto_check: bool,
        cx: &App,
    ) -> Div {
        let user_agent_card = Self::card(palette)
            .py_3()
            .gap_2p5()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_sm()
                            .text_color(palette.text_color)
                            .child(cx.lang().get("settings.user_agent")),
                    )
                    .child({
                        let ua_entity = inputs.user_agent.clone();
                        let cfg_reset = config_manager.clone();
                        div()
                            .id("btn-reset-user-agent")
                            .cursor_pointer()
                            .text_xs()
                            .text_color(palette.accent)
                            .hover(move |s| s.underline())
                            .on_click(move |_event, window, cx| {
                                let default_ua = rdm_config::get_user_agent();
                                let _ = cfg_reset.update_config(|c| {
                                    c.user_agent = default_ua.clone();
                                });
                                ua_entity.update(cx, |s, cx| {
                                    s.set_value(default_ua, window, cx);
                                });
                                window.refresh();
                            })
                            .child(cx.lang().get("settings.restore_default"))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(34.0))
                    .px_3()
                    .rounded(px(24.0))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.border)
                    .on_mouse_down(MouseButton::Left, {
                        let ua = inputs.user_agent.clone();
                        move |_, window, cx| {
                            ua.update(cx, |s, cx| s.focus(window, cx));
                        }
                    })
                    .child(
                        Input::new(&inputs.user_agent)
                            .id("input-user-agent")
                            .appearance(false)
                            .cleanable(true)
                            .text_size(px(13.0))
                            .text_color(palette.text_color)
                            .h(px(26.0))
                            .w_full(),
                    ),
            );

        let system_card = {
            let cfg_auto_check = config_manager.clone();
            let card = Self::card(palette).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .py_2p5()
                    .child(Self::row_label(
                        cx.lang().get("settings.auto_updates"),
                        cx.lang().get("settings.auto_updates_hint"),
                        palette,
                    ))
                    .child(
                        Switch::new("btn-toggle-auto-check")
                            .checked(auto_check)
                            .accessibility_label(cx.lang().get("settings.auto_updates"))
                            .on_change(move |checked, window, _cx| {
                                let _ = cfg_auto_check.update_ui_config(|u| {
                                    u.auto_check_updates = *checked;
                                });
                                window.refresh();
                            }),
                    ),
            );

            #[cfg(any(windows, target_os = "linux"))]
            let card = card
                .child(Self::divider(palette))
                .child(Self::render_desktop_preferences(palette, cx));

            card
        };

        let tools_card = Self::card(palette)
            .child({
                use rdm_core::engine::FfmpegStatus;
                let status = cx.tasks_model().read(cx).ffmpeg_status();
                let message: SharedString = match status {
                    FfmpegStatus::Idle => cx.lang().get("ffmpeg.hint"),
                    FfmpegStatus::Checking => cx.lang().get("ffmpeg.checking"),
                    FfmpegStatus::Ready => cx.lang().get("ffmpeg.ready"),
                    FfmpegStatus::Error(error) => {
                        format!("{} {error}", cx.lang().get("ffmpeg.error")).into()
                    }
                    FfmpegStatus::Downloading {
                        downloaded_bytes,
                        total_bytes,
                    } => {
                        if *total_bytes > 0 {
                            format!(
                                "{} {}%",
                                cx.lang().get("ffmpeg.downloading"),
                                downloaded_bytes.saturating_mul(100) / total_bytes
                            )
                            .into()
                        } else {
                            format!(
                                "{} {} KiB",
                                cx.lang().get("ffmpeg.downloading"),
                                downloaded_bytes / 1024
                            )
                            .into()
                        }
                    }
                };
                let busy = matches!(
                    status,
                    FfmpegStatus::Checking | FfmpegStatus::Downloading { .. }
                );
                let ready = matches!(status, FfmpegStatus::Ready);
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .py_2p5()
                    .child(Self::row_label("FFmpeg".into(), message, palette))
                    .child({
                        let tasks_model = cx.tasks_model().clone();
                        Self::action_button(
                            "settings-ffmpeg-download",
                            cx.lang().get(if busy {
                                "ffmpeg.checking"
                            } else if ready {
                                "ffmpeg.check"
                            } else {
                                "ffmpeg.download"
                            }),
                            false,
                        )
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            tasks_model.update(cx, |model, cx| model.prepare_ffmpeg(cx));
                            window.refresh();
                        })
                    })
            })
            .child(Self::divider(palette))
            .child({
                use rdm_core::engine::YtDlpStatus;
                let status = cx.tasks_model().read(cx).ytdlp_status();
                let message: SharedString = match status {
                    YtDlpStatus::Idle => cx.lang().get("ytdlp.hint"),
                    YtDlpStatus::Checking => cx.lang().get("ytdlp.checking"),
                    YtDlpStatus::Ready => cx.lang().get("ytdlp.ready"),
                    YtDlpStatus::Error(error) => {
                        format!("{} {error}", cx.lang().get("ytdlp.error")).into()
                    }
                    YtDlpStatus::Downloading {
                        downloaded_bytes,
                        total_bytes,
                    } => {
                        if *total_bytes > 0 {
                            format!(
                                "{} {}%",
                                cx.lang().get("ytdlp.downloading"),
                                downloaded_bytes.saturating_mul(100) / total_bytes
                            )
                            .into()
                        } else {
                            format!(
                                "{} {} KiB",
                                cx.lang().get("ytdlp.downloading"),
                                downloaded_bytes / 1024
                            )
                            .into()
                        }
                    }
                };
                let busy = matches!(
                    status,
                    YtDlpStatus::Checking | YtDlpStatus::Downloading { .. }
                );
                let ready = matches!(status, YtDlpStatus::Ready);
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .py_2p5()
                    .child(Self::row_label("yt-dlp".into(), message, palette))
                    .child({
                        let tasks_model = cx.tasks_model().clone();
                        Self::action_button(
                            "settings-ytdlp-download",
                            cx.lang().get(if busy {
                                "ytdlp.checking"
                            } else if ready {
                                "ytdlp.check"
                            } else {
                                "ytdlp.download"
                            }),
                            false,
                        )
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            tasks_model.update(cx, |model, cx| model.prepare_ytdlp(cx));
                            window.refresh();
                        })
                    })
            })
            .child(Self::divider(palette))
            .child({
                let enabled = cx.core().config().ui_config().system_notifications;
                let config = cx.core().config().clone();
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .py_2p5()
                    .child(Self::row_label(
                        cx.lang().get("settings.system_notifications"),
                        cx.lang().get("settings.system_notifications_hint"),
                        palette,
                    ))
                    .child(
                        Switch::new("settings-toggle-system-notifications")
                            .checked(enabled)
                            .accessibility_label(cx.lang().get("settings.system_notifications"))
                            .on_change(move |checked, window, _cx| {
                                let _ = config.update_ui_config(|ui| {
                                    ui.system_notifications = *checked;
                                });
                                window.refresh();
                            }),
                    )
            })
            .child(Self::divider(palette))
            .child({
                let updater_status = cx.tasks_model().read(cx).updater_status().clone();
                let status_text: SharedString = match &updater_status {
                    UpdaterStatus::Idle => cx.lang().get("updater.idle"),
                    UpdaterStatus::Checking => cx.lang().get("updater.checking"),
                    UpdaterStatus::UpToDate => cx.lang().get("updater.up_to_date"),
                    UpdaterStatus::Available(pending) => cx
                        .lang()
                        .get_with("updater.available", &[("version", &pending.info.version)]),
                    UpdaterStatus::Downloading {
                        downloaded_bytes,
                        total_bytes,
                        ..
                    } => {
                        if *total_bytes > 0 {
                            let percent = ((*downloaded_bytes as f64 / *total_bytes as f64)
                                * 100.0)
                                .clamp(0.0, 100.0);
                            cx.lang().get_with(
                                "updater.progress",
                                &[
                                    (
                                        "downloaded",
                                        &format!("{:.1}", *downloaded_bytes as f64 / 1048576.0),
                                    ),
                                    ("total", &format!("{:.1}", *total_bytes as f64 / 1048576.0)),
                                    ("percent", &format!("{percent:.0}")),
                                ],
                            )
                        } else {
                            cx.lang().get_with(
                                "updater.progress_unknown",
                                &[(
                                    "downloaded",
                                    &format!("{:.1}", *downloaded_bytes as f64 / 1048576.0),
                                )],
                            )
                        }
                    }
                    UpdaterStatus::Verifying { .. } => cx.lang().get("updater.verifying"),
                    UpdaterStatus::Installing { .. } => cx.lang().get("updater.installing"),
                    UpdaterStatus::ReadyToRestart { .. } => cx.lang().get("updater.banner_ready"),
                    UpdaterStatus::Error { message, .. } => cx
                        .lang()
                        .get_with("updater.error", &[("error", &cx.lang().get(message))]),
                };
                let download_progress = match &updater_status {
                    UpdaterStatus::Downloading {
                        downloaded_bytes,
                        total_bytes,
                        ..
                    } if *total_bytes > 0 => Some(
                        ((*downloaded_bytes as f64 / *total_bytes as f64) * 100.0).clamp(0.0, 100.0)
                            as f32,
                    ),
                    _ => None,
                };
                let release_link = match &updater_status {
                    UpdaterStatus::Available(pending) if pending.info.can_auto_install() => {
                        Some(pending.info.html_url.clone())
                    }
                    UpdaterStatus::Error { release_url, .. } => release_url.clone(),
                    _ => None,
                };

                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .py_2p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_3()
                            .child(Self::row_label(
                                cx.lang().get_with(
                                    "updater.title",
                                    &[("version", rdm_core::updater::current_version())],
                                ),
                                status_text,
                                palette,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .children(release_link.map(|url| {
                                        Self::action_button(
                                            "btn-view-release",
                                            cx.lang().get("updater.view_release"),
                                            false,
                                        )
                                        .on_click(move |_, _, cx| cx.open_url(&url))
                                    }))
                                    .child(match &updater_status {
                                        UpdaterStatus::Available(pending) => {
                                            if pending.info.can_auto_install() {
                                                let tasks_model = cx.tasks_model().clone();
                                                Self::action_button(
                                                    "btn-install-update",
                                                    cx.lang().get("updater.install"),
                                                    true,
                                                )
                                                .on_click(move |_, window, cx| {
                                                    tasks_model.update(cx, |model, cx| {
                                                        model.install_update(cx);
                                                    });
                                                    window.refresh();
                                                })
                                            } else {
                                                let url = pending.info.html_url.clone();
                                                Self::action_button(
                                                    "btn-view-release-primary",
                                                    cx.lang().get("updater.view_release"),
                                                    true,
                                                )
                                                .on_click(move |_, _, cx| cx.open_url(&url))
                                            }
                                        }
                                        UpdaterStatus::ReadyToRestart { .. } => {
                                            Self::action_button(
                                                "btn-restart-update",
                                                cx.lang().get("updater.restart_app"),
                                                true,
                                            )
                                            .on_click(|_, _, cx| crate::state::relaunch_app(cx))
                                        }
                                        UpdaterStatus::Checking
                                        | UpdaterStatus::Downloading { .. }
                                        | UpdaterStatus::Verifying { .. }
                                        | UpdaterStatus::Installing { .. } => Self::action_button(
                                            "btn-checking-update",
                                            cx.lang().get("updater.busy"),
                                            false,
                                        )
                                        .disabled(true),
                                        UpdaterStatus::Idle
                                        | UpdaterStatus::UpToDate
                                        | UpdaterStatus::Error { .. } => {
                                            let tasks_model = cx.tasks_model().clone();
                                            Self::action_button(
                                                "btn-check-updates",
                                                cx.lang().get("updater.check"),
                                                false,
                                            )
                                            .on_click(
                                                move |_, window, cx| {
                                                    tasks_model.update(cx, |model, cx| {
                                                        model.check_for_updates(cx);
                                                    });
                                                    window.refresh();
                                                },
                                            )
                                        }
                                    }),
                            ),
                    )
                    .children(download_progress.map(|percent| {
                        ProgressBar::new("settings-update-progress", percent).color(palette.accent)
                    }))
            });

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(user_agent_card)
            .child(system_card)
            .child(tools_card)
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn render_desktop_preferences(palette: ModalPalette, cx: &App) -> Div {
        let preferences = cx.global::<DesktopPreferences>().0.read(cx);
        let error_color = cx.theme().error();
        let rows = [
            (
                DesktopPreference::Startup,
                &preferences.startup,
                "startup",
                if cfg!(windows) {
                    cx.lang().get("settings.startup_windows")
                } else {
                    cx.lang().get("settings.startup")
                },
                cx.lang().get("settings.startup_hint"),
            ),
            (
                DesktopPreference::CloseToTray,
                &preferences.close_to_tray,
                "close-to-tray",
                cx.lang().get("settings.close_to_tray"),
                cx.lang().get("settings.close_to_tray_hint"),
            ),
        ];

        let mut content = div().flex().flex_col();
        for (index, (setting, preference, id, title, description)) in rows.into_iter().enumerate() {
            if index > 0 {
                content = content.child(Self::divider(palette));
            }
            let control: AnyElement = match (preference.value, preference.pending) {
                (Some(checked), pending) => Switch::new(id)
                    .checked(checked)
                    .disabled(pending)
                    .accessibility_label(title.clone())
                    .on_change(move |_, _, cx| setting.change(cx))
                    .into_any_element(),
                (None, true) => Self::action_button(id, cx.lang().get("common.processing"), false)
                    .disabled(true)
                    .into_any_element(),
                (None, false) => Self::action_button(id, cx.lang().get("common.retry"), false)
                    .on_click(move |_, _, cx| setting.change(cx))
                    .into_any_element(),
            };
            content =
                content.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .py_2p5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_4()
                                .child(Self::row_label(title, description, palette))
                                .child(control),
                        )
                        .children(preference.error.as_ref().map(|error| {
                            div().text_xs().text_color(error_color).child(error.clone())
                        })),
                );
        }

        content
    }
}
