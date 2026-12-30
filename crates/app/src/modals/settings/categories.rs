use std::sync::Arc;

use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::component::switch::Switch;

use super::{ModalPalette, SettingsModal, SettingsModalView};
use crate::{
    components::{Button, IconButton, Input},
    lang::ActiveLang,
    theme::ActiveTheme,
};

pub(super) fn render_categories(
    view: &SettingsModalView,
    palette: ModalPalette,
    config_manager: &Arc<rdm_config::ConfigManager>,
    cx: &mut Context<SettingsModalView>,
) -> Div {
    let categories = config_manager.config().categories;
    let cfg_master = config_manager.clone();
    let error_color = cx.theme().error();

    let master_card = SettingsModal::card(palette).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .py_2p5()
            .child(SettingsModal::row_label(
                cx.lang().get("categories.auto_organize"),
                cx.lang().get("categories.auto_organize_hint"),
                palette,
            ))
            .child(
                Switch::new("categories-master-toggle")
                    .checked(categories.enabled)
                    .accessibility_label(cx.lang().get("categories.auto_organize"))
                    .on_change(move |checked, window, _cx| {
                        let _ = cfg_master.update_config(|cfg| {
                            cfg.categories.enabled = *checked;
                        });
                        window.refresh();
                    }),
            ),
    );

    let editor = view.category_editor.active.then(|| {
        let is_edit = view.category_editor.editing_id.is_some();
        let error = view.category_editor.error.clone();
        let folder_text = view.category_editor.directory.to_string_lossy().to_string();

        SettingsModal::card(palette)
            .py_3()
            .gap_2p5()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.text_color)
                    .child(cx.lang().get(if is_edit {
                        "categories.edit_title"
                    } else {
                        "categories.add_title"
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(34.0))
                    .px_3()
                    .rounded(px(20.0))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.border)
                    .child(
                        Input::new(&view.category_editor.name_input)
                            .id("category-editor-name")
                            .appearance(false)
                            .text_size(px(13.0))
                            .text_color(palette.text_color)
                            .h(px(24.0))
                            .w_full(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(34.0))
                    .px_3()
                    .rounded(px(20.0))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.border)
                    .child(
                        Input::new(&view.category_editor.extensions_input)
                            .id("category-editor-extensions")
                            .appearance(false)
                            .text_size(px(13.0))
                            .text_color(palette.text_color)
                            .h(px(24.0))
                            .w_full(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .h(px(34.0))
                    .pl_3()
                    .pr_1()
                    .rounded(px(20.0))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(palette.text_color)
                            .child(folder_text),
                    )
                    .child(
                        IconButton::new("category-editor-browse", "icons/folder-open.svg")
                            .size(px(26.0))
                            .icon_size(px(14.0))
                            .rounded(px(18.0))
                            .color(palette.text_muted)
                            .hover_bg(palette.surface_hover)
                            .tooltip(cx.lang().get("new_download.choose_directory"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.browse_category_folder(window, cx);
                            })),
                    ),
            )
            .children(error.map(|err| div().text_xs().text_color(error_color).child(err)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        SettingsModal::action_button(
                            "category-editor-cancel",
                            cx.lang().get("common.cancel"),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_category_edit(cx);
                        })),
                    )
                    .child(
                        SettingsModal::action_button(
                            "category-editor-save",
                            cx.lang().get("categories.save"),
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_category(cx);
                        })),
                    ),
            )
    });

    let mut list_card = SettingsModal::card(palette);
    for (index, category) in categories.items.into_iter().enumerate() {
        if index > 0 {
            list_card = list_card.child(SettingsModal::divider(palette));
        }
        let cat_id_toggle = category.id.clone();
        let cat_id_delete = category.id.clone();
        let cat_for_edit = category.clone();
        let cfg_toggle = config_manager.clone();
        let cfg_delete = config_manager.clone();
        let ext_summary = if category.extensions.is_empty() {
            cx.lang().get("categories.no_extensions").to_string()
        } else {
            category.extensions.join(", ")
        };
        let path_summary = category.directory.to_string_lossy().to_string();
        let subtitle = format!("{ext_summary} · {path_summary}");
        let is_builtin = category.builtin;
        let is_enabled = category.enabled;
        let master_enabled = categories.enabled;

        list_card = list_card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .py_2p5()
                .when(!master_enabled, |row| row.opacity(0.6))
                .child(SettingsModal::row_label(
                    category.name.into(),
                    subtitle.into(),
                    palette,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .flex_shrink_0()
                        .child(
                            IconButton::new(
                                SharedString::from(format!("cat-edit-{}", category.id)),
                                "icons/settings.svg",
                            )
                            .size(px(28.0))
                            .icon_size(px(13.0))
                            .rounded(px(16.0))
                            .color(palette.text_muted)
                            .hover_bg(palette.surface_hover)
                            .tooltip(cx.lang().get("categories.edit_title"))
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.begin_edit_category(cat_for_edit.clone(), window, cx);
                                },
                            )),
                        )
                        .when(!is_builtin, |row| {
                            row.child(
                                IconButton::new(
                                    SharedString::from(format!("cat-del-{}", category.id)),
                                    "icons/trash.svg",
                                )
                                .size(px(28.0))
                                .icon_size(px(13.0))
                                .rounded(px(16.0))
                                .color(error_color)
                                .hover_bg(error_color.opacity(0.14))
                                .tooltip(cx.lang().get("common.delete"))
                                .on_click(move |_, window, _| {
                                    let id = cat_id_delete.clone();
                                    let _ = cfg_delete.update_config(|cfg| {
                                        cfg.categories.items.retain(|item| item.id != id);
                                    });
                                    window.refresh();
                                }),
                            )
                        })
                        .child(
                            Switch::new(SharedString::from(format!("cat-toggle-{}", category.id)))
                                .checked(is_enabled)
                                .on_change(move |checked, window, _| {
                                    let id = cat_id_toggle.clone();
                                    let _ = cfg_toggle.update_config(|cfg| {
                                        if let Some(item) =
                                            cfg.categories.items.iter_mut().find(|c| c.id == id)
                                        {
                                            item.enabled = *checked;
                                        }
                                    });
                                    window.refresh();
                                }),
                        ),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(master_card)
        .children(editor)
        .child(list_card)
        .child(
            div().flex().justify_end().child(
                Button::new("btn-add-category")
                    .label(cx.lang().get("categories.add_button"))
                    .rounded(px(24.0))
                    .h(px(32.0))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.begin_create_category(window, cx);
                    })),
            ),
        )
}
