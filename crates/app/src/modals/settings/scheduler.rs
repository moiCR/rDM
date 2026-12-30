use std::sync::Arc;

use gpui::*;
use gpui_kit::component::{input::InputState, switch::Switch};
use rdm_config::{ConfigManager, QueueCompletionAction, SchedulerConfig};
use rdm_core::Core;

use super::{
    ModalPalette, SchedulerWidgets, SettingsModal, SettingsModalView, StepperConfig,
    action_from_key, action_key,
};
use crate::{
    components::{Input, OptionPill, Select, SelectOption},
    lang::ActiveLang,
    theme::ActiveTheme,
};

const DAY_KEYS: [&str; 7] = [
    "scheduler.day_mon",
    "scheduler.day_tue",
    "scheduler.day_wed",
    "scheduler.day_thu",
    "scheduler.day_fri",
    "scheduler.day_sat",
    "scheduler.day_sun",
];

fn format_time(hour: u8, minute: u8) -> String {
    format!("{:02}:{:02}", hour.min(23), minute.min(59))
}

fn parse_time(raw: &str) -> Option<(u8, u8)> {
    let trimmed = raw.trim();
    let (h, m) = trimmed.split_once(':')?;
    let hour = h.trim().parse::<u8>().ok()?;
    let minute = m.trim().parse::<u8>().ok()?;
    if hour <= 23 && minute <= 59 {
        Some((hour, minute))
    } else {
        None
    }
}

pub(super) fn build_widgets(
    sched: &SchedulerConfig,
    config_manager: &Arc<ConfigManager>,
    core: &Arc<Core>,
    window: &mut Window,
    cx: &mut Context<SettingsModalView>,
) -> SchedulerWidgets {
    let start_input = cx.new(|cx| {
        let mut s = InputState::new(window, cx).placeholder("00:00");
        s.set_value(
            format_time(sched.start_hour, sched.start_minute),
            window,
            cx,
        );
        s
    });
    let stop_input = cx.new(|cx| {
        let mut s = InputState::new(window, cx).placeholder("06:00");
        s.set_value(format_time(sched.stop_hour, sched.stop_minute), window, cx);
        s
    });
    let speed_input = cx.new(|cx| {
        let mb = if sched.speed_limit_bytes_per_sec > 0 {
            format!("{:.1}", sched.speed_limit_bytes_per_sec as f64 / 1048576.0)
        } else {
            "0".to_string()
        };
        let mut s = InputState::new(window, cx)
            .placeholder("0")
            .validate(|text, _| {
                text.is_empty()
                    || text.parse::<f64>().is_ok()
                    || (text.ends_with('.') && text[..text.len() - 1].parse::<f64>().is_ok())
            });
        s.set_value(mb, window, cx);
        s
    });

    let mut subs = Vec::new();

    let c_start = config_manager.clone();
    let core_start = core.clone();
    subs.push(window.observe(&start_input, cx, move |entity, _, cx| {
        let value = entity.read(cx).text().to_string();
        if let Some((hour, minute)) = parse_time(&value) {
            let _ = c_start.update_config(|cfg| {
                cfg.scheduler.start_hour = hour;
                cfg.scheduler.start_minute = minute;
            });
            core_start.notify_scheduler_config_changed();
        }
    }));

    let c_stop = config_manager.clone();
    let core_stop = core.clone();
    subs.push(window.observe(&stop_input, cx, move |entity, _, cx| {
        let value = entity.read(cx).text().to_string();
        if let Some((hour, minute)) = parse_time(&value) {
            let _ = c_stop.update_config(|cfg| {
                cfg.scheduler.stop_hour = hour;
                cfg.scheduler.stop_minute = minute;
            });
            core_stop.notify_scheduler_config_changed();
        }
    }));

    let c_speed = config_manager.clone();
    let core_speed = core.clone();
    subs.push(window.observe(&speed_input, cx, move |entity, _, cx| {
        let value = entity.read(cx).text().to_string();
        if let Ok(mb) = value.trim().parse::<f64>() {
            let bytes = (mb.max(0.0) * 1024.0 * 1024.0) as u64;
            let _ = c_speed.update_config(|cfg| {
                cfg.scheduler.speed_limit_bytes_per_sec = bytes;
            });
            core_speed.notify_scheduler_config_changed();
        }
    }));

    let weak_self = cx.weak_entity();
    let day_pills = (0..7)
        .map(|day_idx| {
            let label = cx.lang().get(DAY_KEYS[day_idx]);
            let c_day = config_manager.clone();
            let core_day = core.clone();
            let weak_pill = weak_self.clone();
            cx.new(|_| {
                OptionPill::new(
                    format!("scheduler-day-{day_idx}"),
                    label,
                    sched.days[day_idx],
                )
                .size(44.0, 32.0)
                .text_size(12.0)
                .on_click(move |_, cx| {
                    let mut next_selected = false;
                    let _ = c_day.update_config(|cfg| {
                        let next = !cfg.scheduler.days[day_idx];
                        cfg.scheduler.days[day_idx] = next;
                        next_selected = next;
                    });
                    core_day.notify_scheduler_config_changed();
                    let _ = weak_pill.update(cx, |this, cx| {
                        if let Some(pill) = this.scheduler_widgets.day_pills.get(day_idx) {
                            pill.update(cx, |p, cx| p.set_selected(next_selected, cx));
                        }
                    });
                })
            })
        })
        .collect();

    let action_options = vec![
        SelectOption::new("none", cx.lang().get("scheduler.action_none")),
        SelectOption::new("notify", cx.lang().get("scheduler.action_notify")),
        SelectOption::new("quit_app", cx.lang().get("scheduler.action_quit")),
        SelectOption::new("sleep", cx.lang().get("scheduler.action_sleep")),
        SelectOption::new("shutdown", cx.lang().get("scheduler.action_shutdown")),
    ];
    let c_action = config_manager.clone();
    let core_action = core.clone();
    let action_select = cx.new(|cx| {
        Select::new("scheduler-action-select", action_options, cx)
            .selected(action_key(sched.on_complete))
            .min_menu_width(180.0)
            .on_change(move |value, _, _| {
                let next: QueueCompletionAction = action_from_key(value.as_ref());
                let _ = c_action.update_config(|cfg| {
                    cfg.scheduler.on_complete = next;
                });
                core_action.notify_scheduler_config_changed();
            })
    });

    SchedulerWidgets {
        start_input,
        stop_input,
        speed_input,
        day_pills,
        action_select,
        _subs: subs,
    }
}

pub(super) fn render_scheduler(
    view: &SettingsModalView,
    palette: ModalPalette,
    config_manager: &Arc<ConfigManager>,
    core: &Arc<Core>,
    cx: &App,
) -> Div {
    let sched = config_manager.config().scheduler;
    let is_active = core.is_scheduler_active();
    let active_color = if is_active {
        cx.theme().completed()
    } else {
        palette.text_muted
    };

    let cfg_toggle = config_manager.clone();
    let core_toggle = core.clone();
    let cfg_pause = config_manager.clone();
    let core_pause = core.clone();

    let time_box = |id: &'static str, input: &Entity<InputState>| {
        div()
            .w(px(76.0))
            .h(px(32.0))
            .px_2p5()
            .rounded(px(20.0))
            .bg(palette.surface)
            .border_1()
            .border_color(palette.border)
            .flex()
            .items_center()
            .child(
                Input::new(input)
                    .id(id)
                    .appearance(false)
                    .text_size(px(13.0))
                    .text_color(palette.text_color)
                    .text_align(TextAlign::Center)
                    .h(px(24.0))
                    .w_full(),
            )
    };

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            SettingsModal::card(palette)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .py_2p5()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_color)
                                                .child(cx.lang().get("scheduler.enabled")),
                                        )
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_full()
                                                .bg(active_color.opacity(0.15))
                                                .text_size(px(10.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(active_color)
                                                .child(cx.lang().get(if is_active {
                                                    "scheduler.status_active"
                                                } else {
                                                    "scheduler.status_inactive"
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(palette.text_muted)
                                        .child(cx.lang().get("scheduler.enabled_hint")),
                                ),
                        )
                        .child(
                            Switch::new("scheduler-enabled-toggle")
                                .checked(sched.enabled)
                                .accessibility_label(cx.lang().get("scheduler.enabled"))
                                .on_change(move |checked, window, _| {
                                    let _ = cfg_toggle.update_config(|cfg| {
                                        cfg.scheduler.enabled = *checked;
                                    });
                                    core_toggle.notify_scheduler_config_changed();
                                    window.refresh();
                                }),
                        ),
                )
                .child(SettingsModal::divider(palette))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .py_2p5()
                        .child(SettingsModal::row_label(
                            cx.lang().get("scheduler.window"),
                            cx.lang().get("scheduler.window_hint"),
                            palette,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(time_box(
                                    "scheduler-start-time",
                                    &view.scheduler_widgets.start_input,
                                ))
                                .child(div().text_xs().text_color(palette.text_muted).child("–"))
                                .child(time_box(
                                    "scheduler-stop-time",
                                    &view.scheduler_widgets.stop_input,
                                )),
                        ),
                )
                .child(SettingsModal::divider(palette))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .py_2p5()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_color)
                                .child(cx.lang().get("scheduler.days")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1p5()
                                .children(view.scheduler_widgets.day_pills.clone()),
                        ),
                ),
        )
        .child(
            SettingsModal::card(palette)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .py_2p5()
                        .child(SettingsModal::row_label(
                            cx.lang().get("scheduler.pause_outside"),
                            cx.lang().get("scheduler.pause_outside_hint"),
                            palette,
                        ))
                        .child(
                            Switch::new("scheduler-pause-outside")
                                .checked(sched.pause_outside_window)
                                .accessibility_label(cx.lang().get("scheduler.pause_outside"))
                                .on_change(move |checked, window, _| {
                                    let _ = cfg_pause.update_config(|cfg| {
                                        cfg.scheduler.pause_outside_window = *checked;
                                    });
                                    core_pause.notify_scheduler_config_changed();
                                    window.refresh();
                                }),
                        ),
                )
                .child(SettingsModal::divider(palette))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .py_2p5()
                        .child(SettingsModal::row_label(
                            cx.lang().get("scheduler.speed_limit"),
                            cx.lang().get("scheduler.speed_limit_hint"),
                            palette,
                        ))
                        .child(SettingsModal::stepper(
                            StepperConfig {
                                dec_id: "scheduler-speed-dec",
                                input_id: "scheduler-speed-input",
                                inc_id: "scheduler-speed-inc",
                                input_width: px(44.0),
                                suffix: Some("MB/s"),
                            },
                            &view.scheduler_widgets.speed_input,
                            palette,
                            {
                                let speed = view.scheduler_widgets.speed_input.clone();
                                move |_, window, cx| {
                                    speed.update(cx, |state, cx| {
                                        let current =
                                            state.value().trim().parse::<f64>().unwrap_or(0.0);
                                        let next = (current - 1.0).max(0.0);
                                        state.set_value(format!("{next:.1}"), window, cx);
                                    });
                                    window.refresh();
                                }
                            },
                            {
                                let speed = view.scheduler_widgets.speed_input.clone();
                                move |_, window, cx| {
                                    speed.update(cx, |state, cx| {
                                        let current =
                                            state.value().trim().parse::<f64>().unwrap_or(0.0);
                                        let next = (current + 1.0).min(1000.0);
                                        state.set_value(format!("{next:.1}"), window, cx);
                                    });
                                    window.refresh();
                                }
                            },
                        )),
                )
                .child(SettingsModal::divider(palette))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .py_2p5()
                        .child(SettingsModal::row_label(
                            cx.lang().get("scheduler.on_complete"),
                            cx.lang().get("scheduler.on_complete_hint"),
                            palette,
                        ))
                        .child(
                            div()
                                .w(px(190.0))
                                .child(view.scheduler_widgets.action_select.clone()),
                        ),
                ),
        )
}
