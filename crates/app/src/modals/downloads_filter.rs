use gpui::*;
use rdm_core::task::TaskStatus;

use crate::{
    components::{
        CircleActionButton, Select, SelectOption, TextButton,
        morph_component::{Morph, MorphHandle, MorphPlacement, MorphSurface},
    },
    filters::{DownloadSortOrder, DownloadStatusFilter, DownloadsFilterState, downloads_filter},
    lang::ActiveLang,
    state::CoreContext,
    theme::ActiveTheme,
};

struct DownloadsFilterPopover {
    morph: MorphHandle,
    filter_entity: Entity<DownloadsFilterState>,
    status_select: Entity<Select>,
    category_select: Entity<Select>,
    sort_select: Entity<Select>,
    pause_all_button: Entity<CircleActionButton>,
    resume_all_button: Entity<CircleActionButton>,
    clear_completed_button: Entity<CircleActionButton>,
    close_button: Entity<CircleActionButton>,
    reset_button: Entity<TextButton>,
    _tasks_sub: Subscription,
}

impl DownloadsFilterPopover {
    fn new(
        morph: MorphHandle,
        filter_entity: Entity<DownloadsFilterState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let current = filter_entity.read(cx).clone();
        let weak_self = cx.weak_entity();

        let status_options = DownloadStatusFilter::ALL
            .into_iter()
            .map(|status| SelectOption::new(status.key(), cx.lang().get(status.label_key())))
            .collect();
        let status_filter = filter_entity.clone();
        let status_select = cx.new(|cx| {
            Select::new("filter-status-select", status_options, cx)
                .label(cx.lang().get("filter.status"))
                .selected(current.status.key())
                .on_change(move |value, _, cx| {
                    let next = DownloadStatusFilter::from_key(value.as_ref());
                    status_filter.update(cx, |state, cx| {
                        state.status = next;
                        cx.notify();
                    });
                })
        });

        let mut category_options = vec![
            SelectOption::new("__all__", cx.lang().get("filter.category_all")),
            SelectOption::new("", cx.lang().get("categories.uncategorized")),
        ];
        for category in &cx.core().config().config().categories.items {
            category_options.push(SelectOption::new(
                category.id.clone(),
                category.name.clone(),
            ));
        }
        let selected_category = current.category.clone().unwrap_or_else(|| "__all__".into());
        let category_filter = filter_entity.clone();
        let category_select = cx.new(|cx| {
            Select::new("filter-category-select", category_options, cx)
                .label(cx.lang().get("filter.category"))
                .selected(selected_category)
                .on_change(move |value, _, cx| {
                    let next = if value.as_ref() == "__all__" {
                        None
                    } else {
                        Some(value.to_string())
                    };
                    category_filter.update(cx, |state, cx| {
                        state.category = next;
                        cx.notify();
                    });
                })
        });

        let sort_options = DownloadSortOrder::ALL
            .into_iter()
            .map(|sort| SelectOption::new(sort.key(), cx.lang().get(sort.label_key())))
            .collect();
        let sort_filter = filter_entity.clone();
        let sort_select = cx.new(|cx| {
            Select::new("filter-sort-select", sort_options, cx)
                .label(cx.lang().get("filter.sort"))
                .selected(current.sort.key())
                .on_change(move |value, _, cx| {
                    let next = DownloadSortOrder::from_key(value.as_ref());
                    sort_filter.update(cx, |state, cx| {
                        state.sort = next;
                        cx.notify();
                    });
                })
        });

        let close_weak = weak_self.clone();
        let close_button = cx.new(|_| {
            CircleActionButton::new("filter-close", "icons/x.svg")
                .subtle()
                .compact(28.0, 13.0)
                .on_click(move |_, cx| {
                    let _ = close_weak.update(cx, |this, cx| {
                        this.close_children(cx);
                        this.morph.close(cx);
                    });
                })
        });

        let reset_filter = filter_entity.clone();
        let reset_weak = weak_self;
        let reset_label = cx.lang().get("filter.reset");
        let reset_button = cx.new(|_| {
            TextButton::new("filter-reset", reset_label).on_click(move |_, cx| {
                reset_filter.update(cx, |state, cx| {
                    state.reset();
                    cx.notify();
                });
                let _ = reset_weak.update(cx, |this, cx| {
                    this.status_select.update(cx, |s, cx| {
                        s.set_selected(Some(DownloadStatusFilter::All.key().into()), cx)
                    });
                    this.category_select
                        .update(cx, |s, cx| s.set_selected(Some("__all__".into()), cx));
                    this.sort_select.update(cx, |s, cx| {
                        s.set_selected(Some(DownloadSortOrder::NewestFirst.key().into()), cx)
                    });
                });
            })
        });

        let tasks_model = cx.tasks_model().clone();
        let _tasks_sub = cx.observe(&tasks_model, |_, _, cx| cx.notify());

        let pause_model = tasks_model.clone();
        let pause_tooltip = cx.lang().get("filter.pause_all");
        let pause_all_button = cx.new(|_| {
            CircleActionButton::new("filter-pause-all", "icons/pause.svg")
                .subtle()
                .compact(30.0, 14.0)
                .tooltip(pause_tooltip)
                .on_click(move |_, cx| {
                    pause_model.update(cx, |m, cx| m.pause_all_tasks(cx));
                })
        });

        let resume_model = tasks_model.clone();
        let resume_tooltip = cx.lang().get("filter.resume_all");
        let resume_all_button = cx.new(|_| {
            CircleActionButton::new("filter-resume-all", "icons/resume.svg")
                .subtle()
                .compact(30.0, 14.0)
                .tooltip(resume_tooltip)
                .on_click(move |_, cx| {
                    resume_model.update(cx, |m, cx| m.resume_all_tasks(cx));
                })
        });

        let clear_model = tasks_model;
        let clear_tooltip = cx.lang().get("filter.clear_completed");
        let clear_completed_button = cx.new(|_| {
            CircleActionButton::new("filter-clear-completed", "icons/eraser.svg")
                .subtle()
                .compact(30.0, 14.0)
                .tooltip(clear_tooltip)
                .on_click(move |_, cx| {
                    clear_model.update(cx, |m, cx| m.clear_completed_tasks(cx));
                })
        });

        Self {
            morph,
            filter_entity,
            status_select,
            category_select,
            sort_select,
            pause_all_button,
            resume_all_button,
            clear_completed_button,
            close_button,
            reset_button,
            _tasks_sub,
        }
    }

    fn close_children(&self, cx: &mut App) {
        self.status_select.update(cx, |s, cx| s.close_immediate(cx));
        self.category_select
            .update(cx, |s, cx| s.close_immediate(cx));
        self.sort_select.update(cx, |s, cx| s.close_immediate(cx));
    }
}

impl Render for DownloadsFilterPopover {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let text_color = theme.color();
        let muted = theme.color_muted();
        let border = theme.border();
        let (has_active_tasks, has_paused_tasks, has_completed_tasks) = {
            let tasks = cx.tasks_model().read(cx).tasks();
            let active = tasks.iter().any(|task| {
                matches!(
                    task.status,
                    TaskStatus::Downloading | TaskStatus::Connecting | TaskStatus::Pending
                )
            });
            let paused = tasks.iter().any(|task| task.status == TaskStatus::Paused);
            let completed = tasks
                .iter()
                .any(|task| task.status == TaskStatus::Completed);
            (active, paused, completed)
        };
        let pause_tooltip = cx.lang().get("filter.pause_all");
        let resume_tooltip = cx.lang().get("filter.resume_all");
        let clear_tooltip = cx.lang().get("filter.clear_completed");
        self.pause_all_button.update(cx, |b, _| {
            b.sync("icons/pause.svg", pause_tooltip, !has_active_tasks)
        });
        self.resume_all_button.update(cx, |b, _| {
            b.sync("icons/resume.svg", resume_tooltip, !has_paused_tasks)
        });
        self.clear_completed_button.update(cx, |b, _| {
            b.sync("icons/eraser.svg", clear_tooltip, !has_completed_tasks)
        });
        let has_active = self.filter_entity.read(cx).is_active();

        div()
            .id("downloads-filter-popover")
            .w(px(308.0))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text_color)
                            .child(cx.lang().get("filter.title")),
                    )
                    .child(self.close_button.clone()),
            )
            .child(self.status_select.clone())
            .child(self.category_select.clone())
            .child(self.sort_select.clone())
            .child(div().h(px(1.0)).w_full().bg(border).opacity(0.6))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(cx.lang().get("filter.actions")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(self.pause_all_button.clone())
                            .child(self.resume_all_button.clone())
                            .child(self.clear_completed_button.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt_1()
                    .child(if has_active {
                        self.reset_button.clone().into_any_element()
                    } else {
                        div().into_any_element()
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(cx.lang().get("filter.auto_applied")),
                    ),
            )
    }
}

pub struct DownloadsFilterModal;

impl DownloadsFilterModal {
    pub fn create_morph(cx: &mut App) -> Entity<Morph> {
        let tooltip = cx.lang().get("filter.title");
        cx.new(|cx| {
            let open_handle = MorphHandle::from_weak(cx.weak_entity());
            let btn = cx.new(|_| {
                CircleActionButton::new("downloads-filter-btn", "icons/sliders.svg")
                    .subtle()
                    .compact(30.0, 14.0)
                    .tooltip(tooltip)
                    .on_click(move |window, cx| open_handle.open(window, cx))
            });
            let btn_from = btn.clone();
            let btn_reset = btn;

            Morph::new("downloads-filter-morph")
                .from(move |_, _, cx| {
                    let is_active =
                        downloads_filter(cx).is_some_and(|entity| entity.read(cx).is_active());
                    let accent = cx.theme().accent();
                    div()
                        .relative()
                        .child(btn_from.clone())
                        .children(is_active.then(|| {
                            div()
                                .absolute()
                                .top(px(2.0))
                                .right(px(2.0))
                                .size(px(7.0))
                                .rounded_full()
                                .bg(accent)
                        }))
                        .into_any_element()
                })
                .from_surface(|cx| MorphSurface::circle(cx.theme().bg_alt(), 30.0))
                .on_reset(move |cx| {
                    btn_reset.update(cx, |b, cx| b.reset_interaction(cx));
                })
                .to(move |handle, _, cx| {
                    let filter_entity = downloads_filter(cx)
                        .unwrap_or_else(|| cx.new(|_| DownloadsFilterState::default()));
                    cx.new(|cx| DownloadsFilterPopover::new(handle, filter_entity, cx))
                        .into()
                })
                .to_surface(|cx| {
                    MorphSurface::card(cx.theme().bg_elevated(), cx.theme().border(), 22.0)
                })
                .placement(MorphPlacement::Popover {
                    anchor: Anchor::TopRight,
                    offset: point(px(0.0), px(6.0)),
                })
                .backdrop_opacity(0.08)
        })
    }
}
