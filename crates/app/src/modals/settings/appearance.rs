use std::sync::Arc;

use gpui::{prelude::FluentBuilder as _, *};

use super::{ModalPalette, SettingsFormState, SettingsModal};
use crate::{
    components::{ActionTooltip, Select},
    lang::{ActiveLang, Lang},
    layout::NavigationStyle,
    state::CoreContext,
    theme::{ActiveTheme, ThemeManager, parse_hex_color},
};

impl SettingsModal {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_appearance(
        current_theme: &str,
        navigation_style: NavigationStyle,
        current_accent: &str,
        state: Entity<SettingsFormState>,
        language_select: Entity<Select>,
        palette: ModalPalette,
        config: Arc<rdm_config::ConfigManager>,
        cx: &App,
    ) -> Div {
        let accents = [
            "", "#9e9e9e", "#1e1e1e", "#ef4444", "#f97316", "#10b981", "#4422ff", "#9900ff",
            "#ff0099", "#e07070",
        ];

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                Self::card(palette)
                    .child(Self::render_language(
                        state.clone(),
                        language_select,
                        palette,
                        cx,
                    ))
                    .child(Self::divider(palette))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .py_2p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text_color)
                                    .child(cx.lang().get("settings.navigation")),
                            )
                            .child(
                                Self::segmented_track(palette)
                                    .child(Self::navigation_button(
                                        NavigationStyle::Normal,
                                        cx.lang().get("settings.normal"),
                                        navigation_style,
                                        palette,
                                        config.clone(),
                                    ))
                                    .child(Self::navigation_button(
                                        NavigationStyle::Dock,
                                        cx.lang().get("settings.dock"),
                                        navigation_style,
                                        palette,
                                        config.clone(),
                                    )),
                            ),
                    )
                    .child(Self::divider(palette))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .py_2p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text_color)
                                    .child(cx.lang().get("settings.theme")),
                            )
                            .child(
                                Self::segmented_track(palette)
                                    .child(Self::theme_icon_button(
                                        "dark",
                                        "icons/moon.svg",
                                        current_theme,
                                        state.clone(),
                                        palette,
                                        config.clone(),
                                    ))
                                    .child(Self::theme_icon_button(
                                        "light",
                                        "icons/sun.svg",
                                        current_theme,
                                        state.clone(),
                                        palette,
                                        config.clone(),
                                    )),
                            ),
                    ),
            )
            .child(
                Self::card(palette)
                    .py_3()
                    .gap_2p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.text_color)
                            .child(cx.lang().get("settings.theme_color")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .children(accents.iter().map(|&hex| {
                                Self::accent_swatch(
                                    hex,
                                    current_accent,
                                    palette,
                                    state.clone(),
                                    config.clone(),
                                )
                            })),
                    ),
            )
    }

    fn render_language(
        state: Entity<SettingsFormState>,
        language_select: Entity<Select>,
        palette: ModalPalette,
        cx: &App,
    ) -> Div {
        let pending = state.read(cx).language_pending;
        let error = state.read(cx).language_error.clone();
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
                    .flex_wrap()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.text_color)
                            .child(cx.lang().get("settings.language")),
                    )
                    .child(
                        div()
                            .w(px(156.0))
                            .when(pending, |el| el.opacity(0.5))
                            .child(language_select),
                    ),
            )
            .children(pending.then(|| {
                div()
                    .text_xs()
                    .text_color(palette.text_muted)
                    .child(cx.lang().get("settings.saving_language"))
            }))
            .children(error.map(|error| {
                div().text_xs().text_color(cx.theme().error()).child(
                    cx.lang()
                        .get_with("settings.language_error", &[("error", &error)]),
                )
            }))
    }

    pub(super) fn change_language(
        code: &str,
        state: Entity<SettingsFormState>,
        config: Arc<rdm_config::ConfigManager>,
        cx: &mut App,
    ) {
        if state.read(cx).language_pending || cx.lang().code() == code {
            return;
        }
        let code = code.to_owned();
        state.update(cx, |state, _| {
            state.language_pending = true;
            state.language_error = None;
        });
        let work = cx
            .tasks_model()
            .read(cx)
            .tokio_handle()
            .spawn_blocking(move || {
                let previous = config.ui_config().language;
                if let Err(error) = config.update_ui_config(|ui| ui.language = code.clone()) {
                    config.update_ui_config_in_memory(|ui| ui.language = previous);
                    return Err(error.to_string());
                }
                Ok(code)
            });
        cx.refresh_windows();
        cx.spawn(async move |cx| {
            let result = work
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            state.update(cx, |state, cx| {
                state.language_pending = false;
                state.language_error = match result {
                    Ok(code) => cx
                        .global_mut::<Lang>()
                        .set_language(&code)
                        .err()
                        .map(|error| error.to_string()),
                    Err(error) => Some(error),
                };
                cx.refresh_windows();
            });
        })
        .detach();
    }

    fn accent_swatch(
        hex: &'static str,
        current: &str,
        palette: ModalPalette,
        state: Entity<SettingsFormState>,
        config: Arc<rdm_config::ConfigManager>,
    ) -> impl IntoElement {
        let is_selected = current.eq_ignore_ascii_case(hex);
        let is_default = hex.is_empty();
        let color = parse_hex_color(hex).unwrap_or(palette.primary.fill);
        let outline = palette.text_color;
        let surface = linear_gradient(
            145.0,
            linear_color_stop(color.blend(rgb(0xffffff).opacity(0.18)), 0.0),
            linear_color_stop(color.blend(rgb(0x000000).opacity(0.20)), 1.0),
        );
        let edge = color.blend(outline.opacity(0.24));
        let selection = outline.opacity(0.8);

        let swatch = div()
            .id(if is_default {
                ElementId::Name("color-theme-default".into())
            } else {
                ElementId::Name(format!("color-{hex}").into())
            })
            .size(px(32.0))
            .rounded_full()
            .border_2()
            .border_color(selection.opacity(if is_selected { 1.0 } else { 0.0 }))
            .p(px(2.0))
            .cursor_pointer()
            .hover(move |s| {
                s.border_color(if is_selected {
                    selection
                } else {
                    outline.opacity(0.4)
                })
            })
            .on_click(move |_event, window, cx| {
                state.update(cx, |f, _| {
                    f.accent_color = hex.to_string();
                });
                let _ = config.update_ui_config(|ui| {
                    ui.accent_color = hex.to_string();
                });
                cx.update_global::<ThemeManager, _>(|mgr, _| {
                    mgr.set_accent_hex(hex);
                });
                window.refresh();
            })
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .bg(surface)
                    .border_1()
                    .border_color(edge),
            );

        if is_default {
            swatch.tooltip(|_, cx| {
                let label = cx.lang().get("settings.theme_color");
                cx.new(|_| ActionTooltip::new(label)).into()
            })
        } else {
            swatch
        }
    }

    fn navigation_button(
        style: NavigationStyle,
        label: SharedString,
        current: NavigationStyle,
        palette: ModalPalette,
        config: Arc<rdm_config::ConfigManager>,
    ) -> impl IntoElement {
        let style_key = style.key();
        let selected = current == style;
        div()
            .id(ElementId::Name(format!("btn-style-{style_key}").into()))
            .flex()
            .items_center()
            .justify_center()
            .h(px(28.0))
            .px_3()
            .rounded(px(20.0))
            .text_xs()
            .font_weight(if selected {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .text_color(if selected {
                palette.text_color
            } else {
                palette.text_muted
            })
            .when(selected, |el| el.bg(palette.surface_hover))
            .cursor_pointer()
            .when(!selected, |el| {
                el.hover(move |s| s.text_color(palette.text_color))
            })
            .on_click(move |_event, window, cx| {
                if NavigationStyle::from_key(&config.ui_config().sidebar_style) == style {
                    return;
                }
                config.update_ui_config_in_memory(|ui| {
                    ui.sidebar_style = style_key.to_string();
                });
                let config = config.clone();
                cx.tasks_model()
                    .read(cx)
                    .tokio_handle()
                    .spawn_blocking(move || {
                        if let Err(error) = config.save() {
                            eprintln!("No se pudo guardar el modo de navegación: {error}");
                        }
                    });
                window.refresh();
            })
            .child(label)
    }

    fn theme_icon_button(
        mode: &'static str,
        icon_path: &'static str,
        current: &str,
        state: Entity<SettingsFormState>,
        palette: ModalPalette,
        config: Arc<rdm_config::ConfigManager>,
    ) -> impl IntoElement {
        let is_selected = current == mode;
        let state_click = state.clone();
        div()
            .id(ElementId::Name(format!("btn-theme-{mode}").into()))
            .flex()
            .items_center()
            .justify_center()
            .h(px(28.0))
            .w(px(36.0))
            .rounded(px(20.0))
            .when(is_selected, |el| el.bg(palette.surface_hover))
            .cursor_pointer()
            .on_click(move |_event, window, cx| {
                state_click.update(cx, |f, _| {
                    f.theme = mode.to_string();
                });
                let _ = config.update_ui_config(|ui| {
                    ui.theme = mode.to_string();
                });
                ThemeManager::apply_mode(mode, cx);
                window.refresh();
            })
            .child(
                svg()
                    .path(icon_path)
                    .size(px(15.0))
                    .text_color(if is_selected {
                        palette.text_color
                    } else {
                        palette.text_muted
                    }),
            )
    }
}
