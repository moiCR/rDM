use std::rc::Rc;

use gpui::*;
use gpui_kit::component::switch::Switch;
use uuid::Uuid;

use crate::{
    components::{
        PrimaryButton, TextButton,
        button::ActionHandler,
        morph_component::{LAYER_CONFIRM, Morph, MorphHandle, MorphPlacement, MorphSurface},
    },
    lang::ActiveLang,
    state::CoreContext,
    theme::ActiveTheme,
};

pub struct DeleteDownloadView {
    task_id: Uuid,
    file_name: String,
    delete_file: bool,
    cancel_btn: Entity<TextButton>,
    confirm_btn: Entity<PrimaryButton>,
}

impl DeleteDownloadView {
    pub fn new(
        task_id: Uuid,
        file_name: String,
        morph: MorphHandle,
        on_deleted: Option<ActionHandler>,
        cx: &mut Context<Self>,
    ) -> Self {
        let cancel_label = cx.lang().get("common.cancel");
        let delete_label = cx.lang().get("common.delete");

        let cancel_morph = morph.clone();
        let cancel_btn = cx.new(|_| {
            TextButton::new(format!("btn-cancel-delete-{task_id}"), cancel_label).on_click(
                move |_, cx| {
                    cancel_morph.close(cx);
                },
            )
        });

        let weak_self = cx.weak_entity();
        let confirm_morph = morph;
        let confirm_btn = cx.new(|_| {
            PrimaryButton::new(format!("btn-confirm-delete-{task_id}"), delete_label)
                .danger()
                .height(34.0)
                .on_click(move |window, cx| {
                    let delete_file = weak_self
                        .read_with(cx, |this, _| this.delete_file)
                        .unwrap_or(false);
                    let model = cx.tasks_model().clone();
                    model.update(cx, |m, cx| {
                        m.delete_task(task_id, delete_file, cx);
                    });
                    if let Some(handler) = &on_deleted {
                        handler(window, cx);
                    }
                    confirm_morph.close_fade(cx);
                })
        });

        Self {
            task_id,
            file_name,
            delete_file: false,
            cancel_btn,
            confirm_btn,
        }
    }
}

impl Render for DeleteDownloadView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let field_background = theme
            .input_background()
            .unwrap_or_else(|| theme.surface_hover());
        let border = theme.border();
        let text_color = theme.text_color();
        let text_muted = theme.text_muted();
        let viewport = window.viewport_size();
        let width = (viewport.width - px(48.0)).clamp(px(280.0), px(460.0));
        let delete_file = self.delete_file;
        let task_id = self.task_id;

        div()
            .id(SharedString::from(format!(
                "delete-download-view-{task_id}"
            )))
            .w(width)
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div().flex().flex_none().items_center().px_1().child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(text_color)
                        .child(cx.lang().get("downloads.delete")),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .rounded(px(20.0))
                    .bg(field_background)
                    .border_1()
                    .border_color(border)
                    .px_4()
                    .py_3()
                    .child(
                        div()
                            .id(SharedString::from(format!("delete-file-label-{task_id}")))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.delete_file = !this.delete_file;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(text_color)
                                    .truncate()
                                    .child(self.file_name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(text_muted)
                                    .child(cx.lang().get("downloads.delete_file")),
                            ),
                    )
                    .child(
                        Switch::new(SharedString::from(format!("delete-file-switch-{task_id}")))
                            .checked(delete_file)
                            .accessibility_label(cx.lang().get("downloads.delete_file"))
                            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                this.delete_file = *checked;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_end()
                    .gap_3()
                    .child(self.cancel_btn.clone())
                    .child(div().min_w(px(104.0)).child(self.confirm_btn.clone())),
            )
    }
}

pub fn delete_download_morph(
    id: impl Into<SharedString>,
    task_id: Uuid,
    file_name: String,
    from_surface: impl Fn(&App) -> MorphSurface + 'static,
    trigger: impl Fn(MorphHandle, &mut Window, &mut App) -> AnyElement + 'static,
    on_deleted: Option<ActionHandler>,
    cx: &mut App,
) -> Entity<Morph> {
    let id = id.into();
    let file_name = Rc::new(file_name);
    cx.new(|_| {
        Morph::new(id)
            .from(trigger)
            .from_surface(from_surface)
            .to(move |handle, _, cx| {
                let name = (*file_name).clone();
                let deleted = on_deleted.clone();
                cx.new(|cx| DeleteDownloadView::new(task_id, name, handle, deleted, cx))
                    .into()
            })
            .to_surface(MorphSurface::rdm_modal)
            .placement(MorphPlacement::Center)
            .priority(LAYER_CONFIRM)
    })
}
