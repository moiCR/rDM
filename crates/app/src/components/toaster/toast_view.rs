use std::rc::Rc;

use gpui::{
    BoxShadow, Context, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, StatefulInteractiveElement, Styled, div, point, px, svg,
};

use crate::{
    components::{
        morph_component::smoothstep,
        toaster::host::{
            CIRCLE_SIZE, CIRCLE_START_SIZE, COLLAPSED_WIDTH, HEIGHT_SINGLE, HEIGHT_WITH_DESC,
            HOVER_WIDTH, ICON_BADGE_SIZE, ToastEntry, ToasterHost,
        },
        transition::{lerp_f32, lerp_hsla},
    },
    theme::ActiveTheme,
};

fn estimate_wrapped_text_height(title: &str, description: Option<&str>) -> f32 {
    let title_lines = (title.chars().count().max(1) as f32 / 32.0).ceil();
    let title_h = title_lines * 20.0;
    let Some(desc) = description else {
        return title_h;
    };

    let desc_lines: f32 = desc
        .split('\n')
        .map(|segment| (segment.chars().count().max(1) as f32 / 36.0).ceil())
        .sum();
    title_h + 2.0 + desc_lines * 17.0
}

pub(super) fn render_toast(
    entry: &ToastEntry,
    cx: &mut Context<ToasterHost>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let is_dark = cx.is_dark();
    let (accent, icon_path) = entry.resolve_accent(cx);

    let appear = entry.appear_spring.position.clamp(0.0, 1.0);
    let expand = entry.expand_spring.position.clamp(0.0, 1.0);
    let hover = entry.hover_spring.position.clamp(0.0, 1.0);

    let circle_d = lerp_f32(CIRCLE_START_SIZE, CIRCLE_SIZE, appear);
    let has_desc = entry.description.is_some();
    let collapsed_h = if has_desc {
        HEIGHT_WITH_DESC
    } else {
        HEIGHT_SINGLE
    };

    let est_text_h =
        estimate_wrapped_text_height(entry.title.as_ref(), entry.description.as_deref());
    let measured_h = entry.measured_text_h.get().unwrap_or(est_text_h);
    let expanded_h = (measured_h + 26.0).max(collapsed_h);

    let target_w = lerp_f32(COLLAPSED_WIDTH, HOVER_WIDTH, hover);
    let target_h = lerp_f32(collapsed_h, expanded_h, hover);

    let cur_w = lerp_f32(circle_d, target_w, expand);
    let cur_h = lerp_f32(circle_d, target_h, expand);
    let cur_radius = lerp_f32(circle_d * 0.5, lerp_f32(22.0, 20.0, hover), expand);

    let slide_dir = if entry.is_bottom() { 1.0 } else { -1.0 };
    let slide_y = slide_dir * 14.0 * (1.0 - appear);

    let inner_w = (cur_w - 2.0).max(0.0);
    let inner_h = (cur_h - 2.0).max(0.0);

    let badge_d = lerp_f32(18.0, ICON_BADGE_SIZE, appear);
    let icon_svg_size = lerp_f32(10.0, 16.0, appear);
    let icon_glide = smoothstep(0.0, 0.72, expand);
    let icon_x = lerp_f32((inner_w - badge_d) * 0.5, 11.0, icon_glide);
    let icon_y_centered = (inner_h - badge_d) * 0.5;
    let icon_y_top = 13.0_f32.min(icon_y_centered);
    let icon_y = lerp_f32(icon_y_centered, icon_y_top, hover * expand);

    let content_op = smoothstep(0.32, 0.86, expand);
    let content_w = (target_w - 66.0).max(120.0);
    let content_left = 53.0 + 8.0 * (1.0 - content_op);
    let collapsed_text_h = if has_desc { 38.0 } else { 20.0 };
    let content_top = lerp_f32((collapsed_h - 2.0 - collapsed_text_h) * 0.5, 12.0, hover);

    let base_border = if is_dark {
        Hsla::from(theme.color_muted()).opacity(0.18)
    } else {
        Hsla::from(theme.border()).opacity(0.90)
    };
    let hover_border = accent.opacity(if is_dark { 0.44 } else { 0.50 });
    let border_color = lerp_hsla(base_border, hover_border, hover);

    let close_color = lerp_hsla(
        Hsla::from(theme.color_muted()).opacity(0.55),
        Hsla::from(theme.color()),
        hover,
    );

    let shadow_alpha = appear * (0.85 + 0.15 * expand);
    let shadows = if is_dark {
        vec![
            BoxShadow {
                color: Hsla::black().opacity(0.36 * shadow_alpha),
                offset: point(px(0.), px(6.)),
                blur_radius: px(16.),
                spread_radius: px(-2.),
                inset: false,
            },
            BoxShadow {
                color: Hsla::black().opacity(0.48 * shadow_alpha),
                offset: point(px(0.), px(14.)),
                blur_radius: px(32.),
                spread_radius: px(-4.),
                inset: false,
            },
        ]
    } else {
        vec![BoxShadow {
            color: Hsla::black().opacity(0.15 * shadow_alpha),
            offset: point(px(0.), px(10.)),
            blur_radius: px(28.),
            spread_radius: px(-4.),
            inset: false,
        }]
    };

    let icon_badge = div()
        .absolute()
        .left(px(icon_x))
        .top(px(icon_y))
        .size(px(badge_d))
        .rounded_full()
        .bg(accent.opacity(if is_dark { 0.20 } else { 0.14 }))
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(icon_path)
                .size(px(icon_svg_size))
                .text_color(accent),
        );

    let is_expanded_text = hover > 0.02;
    let text_col_width = (content_w - 30.0).max(80.0);

    let title_el = if is_expanded_text {
        div()
            .w_full()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.color())
            .child(entry.title.clone())
            .into_any_element()
    } else {
        div()
            .w_full()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.color())
            .child(entry.title.clone())
            .into_any_element()
    };

    let desc_el = entry.description.as_ref().map(|desc| {
        if is_expanded_text {
            div()
                .w_full()
                .text_xs()
                .text_color(theme.color_muted())
                .child(desc.clone())
                .into_any_element()
        } else {
            div()
                .w_full()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_xs()
                .text_color(theme.color_muted())
                .child(desc.clone())
                .into_any_element()
        }
    });

    let measured_cell = Rc::clone(&entry.measured_text_h);
    let text_col = div()
        .w(px(text_col_width))
        .flex_shrink_0()
        .on_children_prepainted(move |bounds, _, _| {
            if is_expanded_text && let Some(first) = bounds.first() {
                measured_cell.set(Some(f32::from(first.size.height)));
            }
        })
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(title_el)
                .children(desc_el),
        );

    let content_row = div()
        .absolute()
        .left(px(content_left))
        .top(px(content_top))
        .w(px(content_w))
        .opacity(content_op)
        .flex()
        .flex_row()
        .justify_between()
        .gap(px(8.))
        .map_align(is_expanded_text)
        .child(text_col)
        .child(
            div()
                .size(px(22.))
                .flex_shrink_0()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path("icons/x.svg")
                        .size(px(13.))
                        .text_color(close_color),
                ),
        );

    let toast_id = entry.id;

    let pill = div()
        .id(ElementId::Name(format!("toast-item-{toast_id}").into()))
        .relative()
        .top(px(slide_y))
        .w(px(cur_w))
        .h(px(cur_h))
        .rounded(px(cur_radius))
        .overflow_hidden()
        .bg(theme.bg_elevated())
        .border_1()
        .border_color(border_color)
        .shadow(shadows)
        .opacity(appear)
        .cursor_pointer()
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            this.set_hovered(toast_id, *hovered, cx);
        }))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.dismiss(toast_id, cx);
        }))
        .child(icon_badge)
        .child(content_row);

    div().w(px(HOVER_WIDTH)).flex().justify_center().child(pill)
}

trait AlignExt: Styled + Sized {
    fn map_align(self, top: bool) -> Self {
        if top {
            self.items_start()
        } else {
            self.items_center()
        }
    }
}

impl AlignExt for gpui::Div {}
