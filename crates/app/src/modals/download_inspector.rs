use std::rc::Rc;

use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::{
    base::{Disableable, Scrollbar, ScrollbarMode},
    component::input::InputState,
};
use rdm_core::task::{SegmentStatus, TaskStatus};
use uuid::Uuid;

use crate::{
    components::{
        Button, ButtonVariants, FocusTransition, IconButton, ProgressBar, Select, SelectOption,
        compact_field,
        download_card::{format_bytes, task_progress_percent, truncate_file_name},
        morph_component::{Morph, MorphHandle, MorphPlacement, MorphSurface},
        toaster::{NotifyType, ToasterExt},
    },
    lang::ActiveLang,
    modals::{OpenFileConfirmModal, delete_download::delete_download_morph},
    state::CoreContext,
    theme::ActiveTheme,
};

#[derive(Default)]
pub struct DownloadInspectorModalState {
    pub task_id: Option<Uuid>,
    pub morph: Option<WeakEntity<Morph>>,
}

impl Global for DownloadInspectorModalState {}

#[derive(Clone, Copy)]
struct InspectorPalette {
    surface: Rgba,
    card_surface: Rgba,
    surface_hover: Rgba,
    border: Rgba,
    text_color: Rgba,
    text_muted: Rgba,
    accent: Rgba,
    downloading: Rgba,
    paused: Rgba,
    completed: Rgba,
    error: Rgba,
}

pub struct DownloadInspectorView {
    task_id: Uuid,
    morph: MorphHandle,
    scroll_handle: ScrollHandle,
    delete_morph: Option<Entity<Morph>>,
    delete_task_file_name: String,
    category_select: Entity<Select>,
    editing_url: bool,
    url_input: Option<Entity<InputState>>,
    url_focus: FocusTransition,
    refreshing_url: bool,
    refresh_error: Option<SharedString>,
    _tasks_sub: Subscription,
}

impl DownloadInspectorView {
    pub fn new(task_id: Uuid, morph: MorphHandle, cx: &mut Context<Self>) -> Self {
        let tasks_model = cx.tasks_model().clone();
        let (file_name, current_category) = tasks_model
            .read(cx)
            .task(task_id)
            .map(|t| (t.file_name.clone(), t.category_id.clone()))
            .unwrap_or_default();

        let mut category_options = vec![SelectOption::new(
            "__none__",
            cx.lang().get("categories.uncategorized"),
        )];
        for cat in &cx.core().config().config().categories.items {
            category_options.push(SelectOption::new(cat.id.clone(), cat.name.clone()));
        }
        let selected_category = current_category.unwrap_or_else(|| "__none__".into());
        let category_model = tasks_model.clone();
        let category_select = cx.new(|cx| {
            Select::new(
                format!("inspector-category-{}", task_id.as_u64_pair().0),
                category_options,
                cx,
            )
            .selected(selected_category)
            .min_menu_width(170.0)
            .on_change(move |value, _, cx| {
                let next = if value.as_ref() == "__none__" {
                    None
                } else {
                    Some(value.to_string())
                };
                category_model.update(cx, |m, cx| m.set_task_category(task_id, next, cx));
            })
        });

        let parent_morph = morph.clone();
        let delete_morph = if !file_name.is_empty() {
            let task_key = task_id.as_u64_pair().0;
            Some(delete_download_morph(
                format!("inspector-delete-morph-{task_key}"),
                task_id,
                file_name.clone(),
                |cx| MorphSurface::circle(cx.theme().danger(), 34.0),
                move |handle, _window, cx| {
                    let danger_fg =
                        gpui_kit::component::ActiveTheme::theme(cx).button_danger_foreground;
                    Self::icon_action(
                        "inspector-delete-task",
                        "icons/trash.svg",
                        cx.lang().get("common.delete"),
                        danger_fg,
                    )
                    .danger()
                    .on_click(move |_, window, cx| {
                        handle.open(window, cx);
                    })
                    .into_any_element()
                },
                Some(Rc::new(move |_, cx| {
                    parent_morph.close_fade(cx);
                })),
                cx,
            ))
        } else {
            None
        };

        let _tasks_sub = cx.observe(&tasks_model, |_, _, cx| {
            cx.notify();
        });

        Self {
            task_id,
            morph,
            scroll_handle: ScrollHandle::new(),
            delete_morph,
            delete_task_file_name: file_name,
            category_select,
            editing_url: false,
            url_input: None,
            url_focus: FocusTransition::default(),
            refreshing_url: false,
            refresh_error: None,
            _tasks_sub,
        }
    }

    fn begin_url_edit(&mut self, current_url: String, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = cx.lang().get("inspector.refresh_url_placeholder");
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder(placeholder);
            state.set_value(current_url, window, cx);
            state.focus(window, cx);
            state
        });
        self.url_input = Some(input);
        self.editing_url = true;
        self.refresh_error = None;
        cx.notify();
    }

    fn cancel_url_edit(&mut self, cx: &mut Context<Self>) {
        if self.refreshing_url {
            return;
        }
        self.editing_url = false;
        self.refresh_error = None;
        cx.notify();
    }

    fn submit_url_refresh(
        &mut self,
        auto_resume: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.refreshing_url {
            return;
        }
        let Some(input) = &self.url_input else {
            return;
        };
        let new_url = input.read(cx).value().trim().to_string();
        if new_url.is_empty() {
            self.refresh_error = Some(cx.lang().get("validation.url_required"));
            cx.notify();
            return;
        }
        self.refreshing_url = true;
        self.refresh_error = None;
        let task_id = self.task_id;
        let task = cx.tasks_model().clone().update(cx, |m, cx| {
            m.refresh_task_url(task_id, new_url, auto_resume, cx)
        });
        cx.notify();
        cx.spawn_in(window, async move |entity, cx| {
            let result = task.await;
            let _ = entity.update(cx, |this, cx| {
                this.refreshing_url = false;
                match result {
                    Ok(()) => {
                        this.editing_url = false;
                        this.refresh_error = None;
                        let title = cx.lang().get("toast.url_refreshed");
                        let desc = cx.lang().get("toast.url_refreshed_desc");
                        cx.toast(NotifyType::Success, title, desc).send();
                    }
                    Err(error) => {
                        this.refresh_error = Some(error.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn card(palette: InspectorPalette) -> Div {
        div()
            .flex()
            .flex_col()
            .rounded(px(24.0))
            .bg(palette.card_surface)
            .border_1()
            .border_color(palette.border)
            .px_4()
            .py_3()
    }

    fn divider(palette: InspectorPalette) -> Div {
        div().h(px(1.0)).w_full().bg(palette.border).opacity(0.6)
    }

    fn icon_action(
        id: impl Into<ElementId>,
        icon: &'static str,
        tooltip: SharedString,
        color: Hsla,
    ) -> Button {
        Button::new(id)
            .size(px(34.0))
            .p_0()
            .rounded(px(24.0))
            .tooltip(tooltip.clone())
            .accessibility_label(tooltip)
            .child(svg().path(icon).size(px(15.0)).text_color(color))
    }

    fn detail_row(label: SharedString, value: String, palette: InspectorPalette) -> Div {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .py_2()
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.text_muted)
                    .child(label),
            )
            .child(
                div()
                    .min_w_0()
                    .text_xs()
                    .text_color(palette.text_color)
                    .truncate()
                    .child(value),
            )
    }

    fn render_header(
        title: SharedString,
        status_color: Option<Rgba>,
        palette: InspectorPalette,
        morph: MorphHandle,
        cx: &App,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap_3()
            .pl_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .children(
                        status_color
                            .map(|color| div().size(px(8.0)).flex_none().rounded_full().bg(color)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.text_color)
                            .truncate()
                            .child(title),
                    ),
            )
            .child(
                IconButton::new("btn-close-download-inspector", "icons/x.svg")
                    .size(px(32.0))
                    .rounded(px(24.0))
                    .color(palette.text_muted)
                    .hover_bg(palette.surface_hover)
                    .tooltip(cx.lang().get("common.close"))
                    .on_click(move |_, _, cx| morph.close(cx)),
            )
    }
}

impl Render for DownloadInspectorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tasks_model = cx.tasks_model().clone();
        let task = tasks_model.read(cx).task(self.task_id).cloned();

        let theme = cx.theme();
        let component_theme = gpui_kit::component::ActiveTheme::theme(&**cx);
        let primary_fg = component_theme.button_primary_foreground;
        let palette = InspectorPalette {
            surface: theme.surface(),
            card_surface: theme
                .input_background()
                .unwrap_or_else(|| theme.background()),
            surface_hover: theme.surface_hover(),
            border: theme.border(),
            text_color: theme.text_color(),
            text_muted: theme.text_muted(),
            accent: theme.accent(),
            downloading: theme.downloading(),
            paused: theme.paused(),
            completed: theme.completed(),
            error: theme.error(),
        };
        let viewport = window.viewport_size();
        let scroll_handle = self.scroll_handle.clone();

        let modal_w = (viewport.width - px(48.0)).clamp(px(320.0), px(580.0));
        let modal_h = match task.as_ref() {
            Some(task) => {
                let mut h = 456.0_f32;
                if !task.segments.is_empty() {
                    h += 54.0;
                }
                if self.editing_url {
                    h += 92.0;
                }
                if matches!(
                    task.status,
                    TaskStatus::Failed(_) | TaskStatus::ConversionFailed(_)
                ) {
                    h += 104.0;
                }
                if task.checksum.is_some() {
                    h += 38.0;
                }
                if task.referer.is_some() {
                    h += 38.0;
                }
                px(h.min(640.0))
            }
            None => px(240.0),
        }
        .min((viewport.height - px(48.0)).max(px(180.0)));

        let (title, status_color, body, footer) = if let Some(task) = task {
            let task_id = task.id;
            let file_name = task.file_name.clone();
            let percent = task_progress_percent(&task);
            let (status_key, status_color) = match &task.status {
                TaskStatus::Downloading => ("status.downloading", palette.downloading),
                TaskStatus::Paused => ("status.paused", palette.paused),
                TaskStatus::Completed => ("status.completed", palette.completed),
                TaskStatus::Failed(_) => ("status.failed", palette.error),
                TaskStatus::ConversionFailed(_) => ("status.conversion_failed", palette.error),
                TaskStatus::Processing { .. } => ("status.processing", palette.downloading),
                TaskStatus::Connecting => ("status.connecting", palette.downloading),
                TaskStatus::Pending | TaskStatus::ConversionQueued => {
                    ("status.queued", palette.text_muted)
                }
                TaskStatus::Cancelled => ("status.cancelled", palette.text_muted),
            };
            let error_detail = match &task.status {
                TaskStatus::Failed(reason) | TaskStatus::ConversionFailed(reason) => {
                    Some(reason.clone())
                }
                _ => None,
            };

            let speed_text = if task.status == TaskStatus::Downloading {
                format!("{}/s", format_bytes(task.speed_bytes_per_sec))
            } else {
                "—".to_string()
            };
            let size_text = if task.total_size > 0 {
                format!(
                    "{} / {}",
                    format_bytes(task.downloaded_bytes),
                    format_bytes(task.total_size)
                )
            } else {
                format_bytes(task.downloaded_bytes)
            };
            let limit_text = if task.max_speed_bytes_per_sec == 0 {
                cx.lang().get("dashboard.unlimited").to_string()
            } else {
                format!("{}/s", format_bytes(task.max_speed_bytes_per_sec))
            };
            let checksum_text = task
                .checksum
                .as_ref()
                .map(|c| format!("{}:{}", c.algorithm.as_str(), c.value));
            let url_copy = task.url.clone();
            let path_str = task.output_path.to_string_lossy().to_string();

            let toggle_action = match task.status {
                TaskStatus::Downloading | TaskStatus::Connecting => {
                    Some((true, cx.lang().get("downloads.pause")))
                }
                TaskStatus::Paused | TaskStatus::Pending | TaskStatus::Failed(_) => {
                    Some((false, cx.lang().get("downloads.resume")))
                }
                _ => None,
            };

            let progress_card = Self::card(palette)
                .gap_2p5()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(status_color)
                                        .child(cx.lang().get(status_key)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_color)
                                        .child(format!("{percent:.1}%")),
                                ),
                        )
                        .child(
                            ProgressBar::new(("inspector-total", task_id.as_u64_pair().0), percent)
                                .height(px(6.0))
                                .color(status_color)
                                .track_color(palette.surface),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .text_color(palette.text_muted)
                                .child(size_text)
                                .child(speed_text),
                        ),
                )
                .when(!task.segments.is_empty(), |card| {
                    card.child(Self::divider(palette)).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.text_muted)
                                            .child(cx.lang().get("inspector.segments")),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(palette.text_muted)
                                            .child(format!("{}", task.segments.len())),
                                    ),
                            )
                            .child(div().flex().gap_1().w_full().children(
                                task.segments.iter().map(|segment| {
                                    let seg_color = match segment.status {
                                        SegmentStatus::Completed => palette.completed,
                                        SegmentStatus::Downloading => palette.downloading,
                                        SegmentStatus::Failed => palette.error,
                                        SegmentStatus::Pending => palette.text_muted,
                                    };
                                    div().flex_1().min_w_0().child(
                                        ProgressBar::new(
                                            (
                                                "inspector-seg",
                                                task_id
                                                    .as_u64_pair()
                                                    .0
                                                    .wrapping_add(segment.index as u64),
                                            ),
                                            segment.progress_percent(),
                                        )
                                        .height(px(6.0))
                                        .color(seg_color)
                                        .track_color(palette.surface),
                                    )
                                }),
                            )),
                    )
                });

            let can_refresh_url = matches!(
                task.status,
                TaskStatus::Paused
                    | TaskStatus::Pending
                    | TaskStatus::Failed(_)
                    | TaskStatus::Cancelled
            );
            let url_for_edit = task.url.clone();
            let editing_url = self.editing_url;
            let refreshing_url = self.refreshing_url;
            let refresh_error = self.refresh_error.clone();
            let url_editor = editing_url.then(|| {
                let input_el = self.url_input.as_ref().map(|input_state| {
                    compact_field(
                        "inspector-refresh-url-field",
                        cx.lang().get("inspector.url"),
                        input_state,
                        &mut self.url_focus,
                        window,
                        cx,
                    )
                });
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pb_2p5()
                    .children(input_el)
                    .children(refresh_error.map(|err| {
                        div()
                            .text_xs()
                            .text_color(palette.error)
                            .truncate()
                            .child(err)
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("inspector-refresh-cancel-btn")
                                    .ghost()
                                    .h(px(28.0))
                                    .rounded(px(16.0))
                                    .disabled(refreshing_url)
                                    .label(cx.lang().get("common.cancel"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_url_edit(cx);
                                    })),
                            )
                            .child(
                                Button::new("inspector-refresh-save-btn")
                                    .h(px(28.0))
                                    .rounded(px(16.0))
                                    .disabled(refreshing_url)
                                    .label(cx.lang().get("inspector.refresh_url_save"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_url_refresh(false, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("inspector-refresh-resume-btn")
                                    .primary()
                                    .h(px(28.0))
                                    .rounded(px(16.0))
                                    .disabled(refreshing_url)
                                    .label(cx.lang().get(if refreshing_url {
                                        "inspector.refresh_url_checking"
                                    } else {
                                        "inspector.refresh_url_resume"
                                    }))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_url_refresh(true, window, cx);
                                    })),
                            ),
                    )
            });

            let details_card = Self::card(palette)
                .py_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .py_2()
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_muted)
                                .child(cx.lang().get("inspector.url")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(palette.accent)
                                        .truncate()
                                        .child(task.url.clone()),
                                )
                                .when(can_refresh_url, |row| {
                                    row.child(
                                        IconButton::new(
                                            "inspector-refresh-url",
                                            "icons/refresh.svg",
                                        )
                                        .size(px(24.0))
                                        .icon_size(px(12.0))
                                        .rounded(px(20.0))
                                        .color(if editing_url {
                                            palette.accent
                                        } else {
                                            palette.text_muted
                                        })
                                        .hover_bg(palette.surface_hover)
                                        .tooltip(cx.lang().get("inspector.refresh_url"))
                                        .on_click(
                                            cx.listener(move |this, _, window, cx| {
                                                if this.editing_url {
                                                    this.cancel_url_edit(cx);
                                                } else {
                                                    this.begin_url_edit(
                                                        url_for_edit.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            }),
                                        ),
                                    )
                                })
                                .child(
                                    IconButton::new("inspector-copy-url", "icons/copy.svg")
                                        .size(px(24.0))
                                        .icon_size(px(12.0))
                                        .rounded(px(20.0))
                                        .color(palette.text_muted)
                                        .hover_bg(palette.surface_hover)
                                        .on_click(move |_, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                url_copy.clone(),
                                            ));
                                            let title = cx.lang().get("toast.url_copied");
                                            let desc = cx.lang().get("toast.url_copied_desc");
                                            cx.toast(NotifyType::Info, title, desc).send();
                                        }),
                                ),
                        ),
                )
                .children(url_editor)
                .child(Self::divider(palette))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .py_2()
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_muted)
                                .child(cx.lang().get("inspector.category")),
                        )
                        .child(div().w(px(180.0)).child(self.category_select.clone())),
                )
                .child(Self::divider(palette))
                .child(Self::detail_row(
                    cx.lang().get("inspector.path"),
                    path_str,
                    palette,
                ))
                .child(Self::divider(palette))
                .child(Self::detail_row(
                    cx.lang().get("inspector.connections"),
                    task.connections.to_string(),
                    palette,
                ))
                .child(Self::divider(palette))
                .child(Self::detail_row(
                    cx.lang().get("inspector.speed_limit"),
                    limit_text,
                    palette,
                ))
                .when_some(checksum_text, |list, checksum| {
                    list.child(Self::divider(palette)).child(Self::detail_row(
                        cx.lang().get("inspector.checksum"),
                        checksum,
                        palette,
                    ))
                })
                .when_some(task.referer.clone(), |list, referer| {
                    list.child(Self::divider(palette)).child(Self::detail_row(
                        cx.lang().get("inspector.referer"),
                        referer,
                        palette,
                    ))
                });

            let body_el = div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .id("inspector-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&scroll_handle)
                        .pr_2()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(progress_card)
                                .when_some(error_detail, |container, reason| {
                                    let reason_copy = reason.clone();
                                    container.child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap_2()
                                            .px_4()
                                            .py_3()
                                            .rounded(px(24.0))
                                            .bg(palette.error.opacity(0.1))
                                            .border_1()
                                            .border_color(palette.error.opacity(0.3))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(palette.error)
                                                            .child(
                                                                cx.lang()
                                                                    .get("inspector.error_log"),
                                                            ),
                                                    )
                                                    .child(
                                                        IconButton::new(
                                                            "inspector-copy-error",
                                                            "icons/copy.svg",
                                                        )
                                                        .size(px(24.0))
                                                        .icon_size(px(12.0))
                                                        .rounded(px(20.0))
                                                        .color(palette.error)
                                                        .hover_bg(palette.error.opacity(0.15))
                                                        .on_click(move |_, _, cx| {
                                                            cx.write_to_clipboard(
                                                                ClipboardItem::new_string(
                                                                    reason_copy.clone(),
                                                                ),
                                                            );
                                                            let title =
                                                                cx.lang().get("toast.error_copied");
                                                            let desc = cx
                                                                .lang()
                                                                .get("toast.error_copied_desc");
                                                            cx.toast(NotifyType::Info, title, desc)
                                                                .send();
                                                        }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(palette.text_color)
                                                    .child(reason),
                                            ),
                                    )
                                })
                                .child(details_card),
                        ),
                )
                .child(Scrollbar::vertical(&scroll_handle).mode(ScrollbarMode::Always))
                .into_any_element();

            let is_completed = task.status == TaskStatus::Completed;
            let can_delete = !matches!(task.status, TaskStatus::Processing { .. });
            let is_conversion_failed = matches!(task.status, TaskStatus::ConversionFailed(_));
            let delete_slot = if can_delete {
                self.delete_morph.clone()
            } else {
                None
            };

            let footer_el = div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .gap_2()
                .pt_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(is_completed, |row| {
                            let file_to_open = task.output_path.clone();
                            let file_to_reveal = task.output_path.clone();
                            row.child(
                                Self::icon_action(
                                    "inspector-open-file",
                                    "icons/external-link.svg",
                                    cx.lang().get("downloads.open_file"),
                                    primary_fg,
                                )
                                .primary()
                                .on_click(move |_, window, cx| {
                                    OpenFileConfirmModal::open_or_confirm(
                                        &file_to_open,
                                        window,
                                        cx,
                                    );
                                }),
                            )
                            .child(
                                Self::icon_action(
                                    "inspector-open-folder",
                                    "icons/folder-open.svg",
                                    cx.lang().get("downloads.reveal_file"),
                                    palette.text_color.into(),
                                )
                                .on_click(move |_, _, cx| {
                                    cx.reveal_path(&file_to_reveal);
                                }),
                            )
                        })
                        .when(is_conversion_failed, |row| {
                            let retry_model = tasks_model.clone();
                            row.child(
                                Self::icon_action(
                                    "inspector-retry-conversion",
                                    "icons/resume.svg",
                                    cx.lang().get("downloads.retry_conversion"),
                                    primary_fg,
                                )
                                .primary()
                                .on_click(move |_, _, cx| {
                                    retry_model.update(cx, |m, cx| m.retry_conversion(task_id, cx));
                                }),
                            )
                        })
                        .when_some(toggle_action, |row, (is_running, label)| {
                            let toggle_model = tasks_model.clone();
                            let icon = if is_running {
                                "icons/pause.svg"
                            } else {
                                "icons/resume.svg"
                            };
                            row.child(
                                Self::icon_action("inspector-toggle-task", icon, label, primary_fg)
                                    .primary()
                                    .on_click(move |_, _, cx| {
                                        toggle_model.update(cx, |m, cx| {
                                            if is_running {
                                                m.pause_task(task_id, cx);
                                            } else {
                                                m.resume_task(task_id, cx);
                                            }
                                        });
                                    }),
                            )
                        }),
                )
                .children(delete_slot)
                .into_any_element();

            let display_name = if file_name.is_empty() {
                self.delete_task_file_name.clone()
            } else {
                file_name
            };

            (
                SharedString::from(truncate_file_name(&display_name, 36)),
                Some(status_color),
                Some(body_el),
                Some(footer_el),
            )
        } else {
            (cx.lang().get("inspector.title"), None, None, None)
        };

        div()
            .id(SharedString::from(format!(
                "download-inspector-view-{}",
                self.task_id
            )))
            .w(modal_w)
            .h(modal_h)
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(Self::render_header(
                title,
                status_color,
                palette,
                self.morph.clone(),
                cx,
            ))
            .children(body)
            .children(footer)
    }
}

pub struct DownloadInspectorModal;

impl DownloadInspectorModal {
    pub fn create_morph(cx: &mut App) -> Entity<Morph> {
        let morph = cx.new(|_| {
            Morph::new("download-inspector-headless-morph")
                .to(|handle, _, cx| {
                    let task_id = cx
                        .try_global::<DownloadInspectorModalState>()
                        .and_then(|state| state.task_id)
                        .unwrap_or_else(Uuid::nil);
                    cx.new(|cx| DownloadInspectorView::new(task_id, handle, cx))
                        .into()
                })
                .to_surface(MorphSurface::rdm_modal)
                .placement(MorphPlacement::Center)
                .on_close(|_, cx| {
                    if cx.has_global::<DownloadInspectorModalState>() {
                        cx.update_global::<DownloadInspectorModalState, _>(|state, _| {
                            state.task_id = None;
                        });
                    }
                })
        });
        cx.set_global(DownloadInspectorModalState {
            task_id: None,
            morph: Some(morph.downgrade()),
        });
        morph
    }

    pub fn open(task_id: Uuid, window: &mut Window, cx: &mut App) {
        if !cx.has_global::<DownloadInspectorModalState>() {
            return;
        }
        let weak_morph = cx.global::<DownloadInspectorModalState>().morph.clone();
        cx.update_global::<DownloadInspectorModalState, _>(|state, _| {
            state.task_id = Some(task_id);
        });
        if let Some(morph) = weak_morph.and_then(|w| w.upgrade()) {
            morph.update(cx, |m, cx| m.open(window, cx));
        }
    }
}
