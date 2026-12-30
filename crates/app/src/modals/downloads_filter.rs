use gpui::*;

use crate::{
    components::{
        Button, CircleActionButton, OptionPill, Select, SelectOption, TextButton,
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
    status_pills: Vec<(DownloadStatusFilter, Entity<OptionPill>)>,
    category_select: Entity<Select>,
    sort_select: Entity<Select>,
    close_button: Entity<CircleActionButton>,
    reset_button: Entity<TextButton>,
}

impl DownloadsFilterPopover {
    fn new(
        morph: MorphHandle,
        filter_entity: Entity<DownloadsFilterState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let current = filter_entity.read(cx).clone();
        let weak_self = cx.weak_entity();

        let status_pills = DownloadStatusFilter::ALL
            .into_iter()
            .map(|status| {
                let label = cx.lang().get(status.label_key());
                let entity_filter = filter_entity.clone();
                let weak_pills = weak_self.clone();
                let pill = cx.new(|_| {
                    OptionPill::new(
                        format!("filter-status-{}", status.key()),
                        label,
                        current.status == status,
                    )
                    .size(84.0, 30.0)
                    .text_size(12.0)
                    .on_click(move |_, cx| {
                        entity_filter.update(cx, |state, cx| {
                            state.status = status;
                            cx.notify();
                        });
                        let _ = weak_pills.update(cx, |this, cx| {
                            for (kind, pill) in &this.status_pills {
                                pill.update(cx, |p, cx| p.set_selected(*kind == status, cx));
                            }
                        });
                    })
                });
                (status, pill)
            })
            .collect();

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
                    for (kind, pill) in &this.status_pills {
                        pill.update(cx, |p, cx| {
                            p.set_selected(*kind == DownloadStatusFilter::All, cx)
                        });
                    }
                    this.category_select
                        .update(cx, |s, cx| s.set_selected(Some("__all__".into()), cx));
                    this.sort_select.update(cx, |s, cx| {
                        s.set_selected(Some(DownloadSortOrder::NewestFirst.key().into()), cx)
                    });
                });
            })
        });

        Self {
            morph,
            filter_entity,
            status_pills,
            category_select,
            sort_select,
            close_button,
            reset_button,
        }
    }

    fn close_children(&self, cx: &mut App) {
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
        let tasks_pause = cx.tasks_model().clone();
        let tasks_resume = cx.tasks_model().clone();
        let tasks_clear = cx.tasks_model().clone();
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
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(cx.lang().get("filter.status")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1p5()
                            .children(self.status_pills.iter().map(|(_, pill)| pill.clone())),
                    ),
            )
            .child(self.category_select.clone())
            .child(self.sort_select.clone())
            .child(div().h(px(1.0)).w_full().bg(border).opacity(0.6))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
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
                            .flex_wrap()
                            .gap_1p5()
                            .child(
                                Button::new("filter-pause-all")
                                    .label(cx.lang().get("filter.pause_all"))
                                    .rounded(px(20.0))
                                    .h(px(28.0))
                                    .on_click(move |_, _, cx| {
                                        tasks_pause.update(cx, |m, cx| m.pause_all_tasks(cx));
                                    }),
                            )
                            .child(
                                Button::new("filter-resume-all")
                                    .label(cx.lang().get("filter.resume_all"))
                                    .rounded(px(20.0))
                                    .h(px(28.0))
                                    .on_click(move |_, _, cx| {
                                        tasks_resume.update(cx, |m, cx| m.resume_all_tasks(cx));
                                    }),
                            )
                            .child(
                                Button::new("filter-clear-completed")
                                    .label(cx.lang().get("filter.clear_completed"))
                                    .rounded(px(20.0))
                                    .h(px(28.0))
                                    .on_click(move |_, _, cx| {
                                        tasks_clear.update(cx, |m, cx| m.clear_completed_tasks(cx));
                                    }),
                            ),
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
