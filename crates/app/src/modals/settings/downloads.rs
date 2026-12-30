use std::sync::Arc;

use gpui::*;

use super::{ModalPalette, SettingsInputs, SettingsModal, StepperConfig};
use crate::{
    components::{IconButton, Input},
    lang::ActiveLang,
};

impl SettingsModal {
    pub(super) fn render_downloads(
        inputs: &SettingsInputs,
        palette: ModalPalette,
        config_manager: &Arc<rdm_config::ConfigManager>,
        cx: &App,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                Self::card(palette)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .py_2p5()
                            .child(Self::row_label(
                                cx.lang().get("settings.speed_limit"),
                                cx.lang().get("settings.speed_limit_hint"),
                                palette,
                            ))
                            .child(Self::stepper(
                                StepperConfig {
                                    dec_id: "btn-speed-dec",
                                    input_id: "input-speed-limit",
                                    inc_id: "btn-speed-inc",
                                    input_width: px(44.0),
                                    suffix: Some("MB/s"),
                                },
                                &inputs.speed,
                                palette,
                                {
                                    let speed = inputs.speed.clone();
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
                                    let speed = inputs.speed.clone();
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
                    .child(Self::divider(palette))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .py_2p5()
                            .child(Self::row_label(
                                cx.lang().get("settings.connections"),
                                cx.lang().get("settings.connections_hint"),
                                palette,
                            ))
                            .child(Self::stepper(
                                StepperConfig {
                                    dec_id: "btn-conn-dec",
                                    input_id: "input-connections",
                                    inc_id: "btn-conn-inc",
                                    input_width: px(38.0),
                                    suffix: None,
                                },
                                &inputs.connections,
                                palette,
                                {
                                    let conn = inputs.connections.clone();
                                    move |_, window, cx| {
                                        conn.update(cx, |state, cx| {
                                            let current =
                                                state.value().trim().parse::<usize>().unwrap_or(8);
                                            let next = current.saturating_sub(1).clamp(1, 32);
                                            state.set_value(next.to_string(), window, cx);
                                        });
                                        window.refresh();
                                    }
                                },
                                {
                                    let conn = inputs.connections.clone();
                                    move |_, window, cx| {
                                        conn.update(cx, |state, cx| {
                                            let current =
                                                state.value().trim().parse::<usize>().unwrap_or(8);
                                            let next = (current + 1).clamp(1, 32);
                                            state.set_value(next.to_string(), window, cx);
                                        });
                                        window.refresh();
                                    }
                                },
                            )),
                    )
                    .child(Self::divider(palette))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .py_2p5()
                            .child(Self::row_label(
                                cx.lang().get("settings.concurrent_downloads"),
                                cx.lang().get("settings.concurrent_downloads_hint"),
                                palette,
                            ))
                            .child(Self::stepper(
                                StepperConfig {
                                    dec_id: "btn-concurrent-dec",
                                    input_id: "input-max-concurrent",
                                    inc_id: "btn-concurrent-inc",
                                    input_width: px(38.0),
                                    suffix: None,
                                },
                                &inputs.max_concurrent,
                                palette,
                                {
                                    let conc = inputs.max_concurrent.clone();
                                    move |_, window, cx| {
                                        conc.update(cx, |state, cx| {
                                            let current =
                                                state.value().trim().parse::<usize>().unwrap_or(3);
                                            let next = current.saturating_sub(1).clamp(1, 16);
                                            state.set_value(next.to_string(), window, cx);
                                        });
                                        window.refresh();
                                    }
                                },
                                {
                                    let conc = inputs.max_concurrent.clone();
                                    move |_, window, cx| {
                                        conc.update(cx, |state, cx| {
                                            let current =
                                                state.value().trim().parse::<usize>().unwrap_or(3);
                                            let next = (current + 1).clamp(1, 16);
                                            state.set_value(next.to_string(), window, cx);
                                        });
                                        window.refresh();
                                    }
                                },
                            )),
                    ),
            )
            .child(
                Self::card(palette)
                    .py_3()
                    .gap_2p5()
                    .child(Self::row_label(
                        cx.lang().get("settings.directory"),
                        cx.lang().get("settings.directory_hint"),
                        palette,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .h(px(34.0))
                            .pl_3()
                            .pr_1()
                            .rounded(px(24.0))
                            .bg(palette.surface)
                            .border_1()
                            .border_color(palette.border)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .on_mouse_down(MouseButton::Left, {
                                        let dir = inputs.download_dir.clone();
                                        move |_, window, cx| {
                                            dir.update(cx, |s, cx| s.focus(window, cx));
                                        }
                                    })
                                    .child(
                                        Input::new(&inputs.download_dir)
                                            .id("input-download-dir")
                                            .appearance(false)
                                            .cleanable(false)
                                            .text_size(px(13.0))
                                            .text_color(palette.text_color)
                                            .h(px(26.0))
                                            .w_full(),
                                    ),
                            )
                            .child({
                                let dir_entity = inputs.download_dir.clone();
                                let cfg_dir = config_manager.clone();
                                IconButton::new("btn-browse-download-dir", "icons/folder-open.svg")
                                    .size(px(26.0))
                                    .icon_size(px(14.0))
                                    .rounded(px(20.0))
                                    .hover_bg(palette.surface_hover)
                                    .color(palette.text_muted)
                                    .tooltip(cx.lang().get("new_download.choose_directory"))
                                    .on_click(move |_event, window, cx| {
                                        let prompt = cx.prompt_for_paths(PathPromptOptions {
                                            files: false,
                                            directories: true,
                                            multiple: false,
                                            prompt: Some(
                                                cx.lang().get("new_download.select_directory"),
                                            ),
                                        });
                                        let dir_target = dir_entity.clone();
                                        let cfg_target = cfg_dir.clone();
                                        window
                                            .spawn(cx, async move |cx| {
                                                if let Ok(Ok(Some(paths))) = prompt.await
                                                    && let Some(first) = paths.into_iter().next()
                                                {
                                                    let path_str =
                                                        first.to_string_lossy().to_string();
                                                    let path_buf = first.clone();
                                                    let _ = cfg_target.update_config(|c| {
                                                        c.download_dir = path_buf;
                                                    });
                                                    let _ = cx.update(|window, cx| {
                                                        dir_target.update(cx, |s, cx| {
                                                            s.set_value(path_str, window, cx);
                                                        });
                                                        window.refresh();
                                                    });
                                                }
                                            })
                                            .detach();
                                    })
                            }),
                    ),
            )
    }
}
