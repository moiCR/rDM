mod calendar;

use std::{cell::Cell, rc::Rc};

use gpui::{prelude::FluentBuilder as _, *};
use gpui_pages::{Page, PageAnimation, PageOptions};
use rdm_core::task::TaskStatus;
use smallvec::SmallVec;

use crate::{
    components::{
        ButtonRounded, IconButton, ProgressBar,
        download_card::{download_card_surface, format_bytes, task_progress_percent},
        morph_component::{MorphSurface, morph_origin},
    },
    lang::ActiveLang,
    modals::{SettingsModal, SettingsTab},
    state::{CoreContext, DownloadHistory, TaskSnapshot},
    theme::{ActiveTheme, Theme},
};

use calendar::download_calendar;

const ACTIVITY_LIMIT: usize = 5;

#[derive(Default)]
struct DashboardSummary<'a> {
    speed: u64,
    transferred: u64,
    downloading: usize,
    queued: usize,
    processing: usize,
    failed: usize,
    active: SmallVec<[&'a TaskSnapshot; 16]>,
}

impl<'a> DashboardSummary<'a> {
    fn from_tasks(tasks: &'a [TaskSnapshot]) -> Self {
        let mut summary = Self::default();

        for task in tasks {
            summary.transferred = summary.transferred.saturating_add(task.downloaded_bytes);
            match task.status {
                TaskStatus::Downloading | TaskStatus::Connecting => {
                    summary.downloading += 1;
                    summary.speed = summary.speed.saturating_add(task.speed_bytes_per_sec);
                    summary.active.push(task);
                }
                TaskStatus::Processing { .. } => {
                    summary.processing += 1;
                    summary.active.push(task);
                }
                TaskStatus::Pending | TaskStatus::ConversionQueued => summary.queued += 1,
                TaskStatus::Failed(_) | TaskStatus::ConversionFailed(_) => summary.failed += 1,
                TaskStatus::Paused | TaskStatus::Completed | TaskStatus::Cancelled => {}
            }
        }
        summary.active.sort_unstable_by(|left, right| {
            left.file_name
                .cmp(&right.file_name)
                .then(left.id.cmp(&right.id))
        });
        summary
    }
}

pub struct HomePage;

impl Page for HomePage {
    fn new(_: &mut Context<Self>) -> Self {
        Self
    }

    fn options() -> PageOptions {
        PageOptions::default().on_open(PageAnimation::SlideUpFade)
    }

    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let tasks = cx.tasks_model().read(cx);
        let summary = DashboardSummary::from_tasks(tasks.tasks());
        let speed_limit = cx.core().config().config().max_speed_bytes_per_sec;

        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(theme.text_color())
            .py_5()
            .child(
                div()
                    .id("dashboard-scroll")
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .w_full()
                            .flex_1()
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .px_5()
                            .child(Self::metrics(&summary, speed_limit, theme, cx))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .flex_grow_1()
                                    .flex_shrink_0()
                                    .gap_3()
                                    .child(Self::task_panel(&summary, theme, cx))
                                    .child(Self::transfer_panel(&summary, theme, cx)),
                            )
                            .child(Self::history_panel(tasks.download_history(), theme, cx)),
                    ),
            )
    }
}

impl HomePage {
    fn panel(theme: &dyn Theme) -> Div {
        download_card_surface(theme.surface(), theme.surface_hover(), theme.border())
            .flex()
            .flex_col()
    }

    fn label(text: SharedString, theme: &dyn Theme) -> Div {
        div()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.text_muted())
            .child(text)
    }

    fn value(value: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(32.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(value.into())
    }

    fn metric(theme: &dyn Theme) -> Div {
        Self::panel(theme)
            .flex_1()
            .min_w(px(156.0))
            .min_h(px(112.0))
            .justify_between()
            .gap_2()
            .p_4()
    }

    fn metrics(
        summary: &DashboardSummary<'_>,
        speed_limit: u64,
        theme: &dyn Theme,
        cx: &App,
    ) -> Div {
        let muted = theme.text_muted();
        let speed_limit = if speed_limit == 0 {
            cx.lang().get("dashboard.unlimited").to_string()
        } else {
            format!("{}/s", format_bytes(speed_limit))
        };

        div()
            .flex()
            .flex_wrap()
            .flex_grow_1()
            .flex_shrink_0()
            .gap_3()
            .child(
                Self::metric(theme)
                    .child(Self::label(cx.lang().get("dashboard.engine"), theme))
                    .child(Self::value(cx.lang().get("dashboard.ready")))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(concat!("rDM ", env!("CARGO_PKG_VERSION"))),
                    ),
            )
            .child(
                Self::metric(theme)
                    .child(Self::label(cx.lang().get("dashboard.limit"), theme))
                    .child(Self::value(speed_limit))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(cx.lang().get("dashboard.global_speed")),
                            )
                            .child({
                                let origin_bounds = Rc::new(Cell::new(None));
                                let click_bounds = Rc::clone(&origin_bounds);
                                let surface_hover = theme.surface_hover();
                                morph_origin(
                                    origin_bounds,
                                    IconButton::new(
                                        "dashboard-speed-settings",
                                        "icons/settings.svg",
                                    )
                                    .size(px(22.0))
                                    .icon_size(px(13.0))
                                    .rounded(ButtonRounded::Size(px(5.0)))
                                    .color(muted)
                                    .hover_bg(surface_hover)
                                    .tooltip(cx.lang().get("dashboard.adjust_limit"))
                                    .on_click(move |_, window, cx| {
                                        let surface = MorphSurface::card(
                                            surface_hover,
                                            transparent_black(),
                                            5.0,
                                        );
                                        SettingsModal::open_from(
                                            SettingsTab::default(),
                                            click_bounds.get(),
                                            Some(surface),
                                            window,
                                            cx,
                                        );
                                    }),
                                )
                            }),
                    ),
            )
            .child(
                Self::metric(theme)
                    .child(Self::label(cx.lang().get("dashboard.download"), theme))
                    .child(Self::value(format!("{}/s", format_bytes(summary.speed))))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(cx.lang().get("dashboard.current_speed")),
                    ),
            )
            .child(
                Self::metric(theme)
                    .child(Self::label(cx.lang().get("dashboard.errors"), theme))
                    .child(
                        Self::value(summary.failed.to_string())
                            .when(summary.failed > 0, |value| value.text_color(theme.error())),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(if summary.failed > 0 {
                                cx.lang().get("dashboard.failed_tasks")
                            } else {
                                cx.lang().get("dashboard.no_errors")
                            }),
                    ),
            )
    }

    fn task_panel(summary: &DashboardSummary<'_>, theme: &dyn Theme, cx: &App) -> Div {
        let counts = [
            (cx.lang().get("dashboard.downloading"), summary.downloading),
            (cx.lang().get("dashboard.queued"), summary.queued),
            (cx.lang().get("dashboard.processing"), summary.processing),
        ];
        let hidden_count = summary.active.len().saturating_sub(ACTIVITY_LIMIT);
        Self::panel(theme)
            .flex_1()
            .min_w(px(265.0))
            .justify_between()
            .gap_3()
            .p_4()
            .child(Self::label(cx.lang().get("dashboard.active_tasks"), theme))
            .child(Self::value(summary.active.len().to_string()))
            .child(div().flex().gap_3().children(counts.map(|(label, count)| {
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(count.to_string()),
                    )
                    .child(div().text_xs().text_color(theme.text_muted()).child(label))
            })))
            .when(!summary.active.is_empty(), |panel| {
                panel.child(
                    div()
                        .id("dashboard-active-tasks")
                        .flex_1()
                        .min_h(px(54.0))
                        .max_h(px(260.0))
                        .overflow_y_scroll()
                        .children(
                            summary
                                .active
                                .iter()
                                .take(ACTIVITY_LIMIT)
                                .map(|task| Self::activity_row(task, theme, cx)),
                        )
                        .when(hidden_count > 0, |list| {
                            list.child(div().py_2().text_xs().text_color(theme.text_muted()).child(
                                cx.lang().get_with(
                                    "dashboard.hidden_tasks",
                                    &[("count", &hidden_count.to_string())],
                                ),
                            ))
                        }),
                )
            })
    }

    fn transfer_panel(summary: &DashboardSummary<'_>, theme: &dyn Theme, cx: &App) -> Div {
        Self::panel(theme)
            .flex_1()
            .min_w(px(265.0))
            .justify_between()
            .gap_3()
            .p_4()
            .child(Self::label(cx.lang().get("dashboard.transfer"), theme))
            .child(Self::value(format_bytes(summary.transferred)))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted())
                    .child(cx.lang().get("dashboard.transferred_hint")),
            )
    }

    fn history_panel(history: Option<&DownloadHistory>, theme: &dyn Theme, cx: &App) -> Div {
        Self::panel(theme)
            .flex_shrink_0()
            .px_4()
            .py_3()
            .when_some(history, |panel, history| {
                panel.child(download_calendar(history, theme, cx.lang()))
            })
    }

    fn activity_row(task: &TaskSnapshot, theme: &dyn Theme, cx: &App) -> Div {
        let muted = theme.text_muted();
        let progress = task_progress_percent(task);
        let status = match task.status {
            TaskStatus::Connecting => cx.lang().get("dashboard.connecting").to_string(),
            TaskStatus::Processing { .. } => cx.lang().get("dashboard.processing").to_string(),
            _ => format!("{}/s", format_bytes(task.speed_bytes_per_sec)),
        };
        let show_percent = task.total_size > 0 && matches!(task.status, TaskStatus::Downloading);

        div()
            .border_t_1()
            .border_color(theme.border())
            .py_2()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child(task.file_name.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(muted)
                            .child(status),
                    ),
            )
            .when(
                task.total_size > 0 || matches!(task.status, TaskStatus::Processing { .. }),
                |row| {
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div().flex_1().child(
                                    ProgressBar::new(
                                        ("dashboard-progress", task.id.as_u64_pair().0),
                                        progress,
                                    )
                                    .height(px(4.0))
                                    .color(theme.accent()),
                                ),
                            )
                            .when(show_percent, |progress_row| {
                                progress_row.child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(format!("{progress:.0}%")),
                                )
                            }),
                    )
                },
            )
    }
}
