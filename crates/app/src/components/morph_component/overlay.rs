use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, BorderStyle, Bounds, BoxShadow, ContentMask, Corners, Edges,
    Element, GlobalElementId, HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId,
    ParentElement, Pixels, Position, Size, Style, Styled, Window, div, point, px, quad, size,
    transparent_black,
};

use crate::{
    components::{
        morph_component::{MorphHero, MorphHeroFrame, MorphPlacement, MorphSurface},
        transition::lerp_f32,
    },
    theme::ActiveTheme,
};

pub(super) struct MorphShell {
    pub origin: Bounds<Pixels>,
    pub placement: MorphPlacement,
    pub progress: f32,
    pub is_closing_fade: bool,
    pub is_headless: bool,
    pub is_settled_open: bool,
    pub from_surface: MorphSurface,
    pub to_surface: MorphSurface,
    pub from_el: Option<AnyElement>,
    pub to_el: Option<AnyElement>,
    pub hero_builder: Option<MorphHero>,
    pub hero_opacity: f32,
}

pub(super) struct MorphShellLayout {
    current_bounds: Bounds<Pixels>,
    to_size: Size<Pixels>,
    from_size: Size<Pixels>,
    hero_el: Option<AnyElement>,
}

fn compute_target_bounds(
    placement: MorphPlacement,
    origin: Bounds<Pixels>,
    to_size: Size<Pixels>,
    viewport: Size<Pixels>,
) -> Bounds<Pixels> {
    let margin = px(16.);
    match placement {
        MorphPlacement::Center => Bounds {
            origin: point(
                (viewport.width - to_size.width) * 0.5,
                (viewport.height - to_size.height) * 0.5,
            ),
            size: to_size,
        },
        MorphPlacement::Popover { anchor, offset } => {
            let anchor_pt = origin.corner(anchor) + offset;
            let raw = Bounds::from_anchor_and_size(anchor, anchor_pt, to_size);
            let max_x = (viewport.width - to_size.width - margin).max(margin);
            let max_y = (viewport.height - to_size.height - margin).max(margin);
            let x = raw.origin.x.max(margin).min(max_x);
            let y = raw.origin.y.max(margin).min(max_y);
            Bounds {
                origin: point(x, y),
                size: to_size,
            }
        }
        MorphPlacement::DrawerRight { width } => {
            let drawer_w = px(width).min(viewport.width);
            Bounds {
                origin: point(viewport.width - drawer_w, px(0.)),
                size: size(drawer_w, viewport.height),
            }
        }
    }
}

fn lerp_bounds(origin: Bounds<Pixels>, target: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    let t = t.max(0.0);
    let ox = f32::from(origin.origin.x);
    let oy = f32::from(origin.origin.y);
    let ow = f32::from(origin.size.width);
    let oh = f32::from(origin.size.height);

    let tx = f32::from(target.origin.x);
    let ty = f32::from(target.origin.y);
    let tw = f32::from(target.size.width);
    let th = f32::from(target.size.height);

    Bounds {
        origin: point(px(lerp_f32(ox, tx, t)), px(lerp_f32(oy, ty, t))),
        size: size(
            px(lerp_f32(ow, tw, t).max(1.0)),
            px(lerp_f32(oh, th, t).max(1.0)),
        ),
    }
}

fn scale_bounds_centered(target: Bounds<Pixels>, factor: f32) -> Bounds<Pixels> {
    let tw = f32::from(target.size.width);
    let th = f32::from(target.size.height);
    let nw = (tw * factor).max(1.0);
    let nh = (th * factor).max(1.0);
    Bounds {
        origin: point(
            target.origin.x + px((tw - nw) * 0.5),
            target.origin.y + px((th - nh) * 0.5),
        ),
        size: size(px(nw), px(nh)),
    }
}

impl Element for MorphShell {
    type RequestLayoutState = MorphShellLayout;
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let viewport = window.viewport_size();
        let clamped = self.progress.clamp(0.0, 1.0);

        let available_for_to = match self.placement {
            MorphPlacement::DrawerRight { width } => size(
                AvailableSpace::Definite(px(width).min(viewport.width)),
                AvailableSpace::Definite(viewport.height),
            ),
            MorphPlacement::Center | MorphPlacement::Popover { .. } => {
                size(AvailableSpace::MaxContent, AvailableSpace::MaxContent)
            }
        };

        let to_size = if let Some(to_el) = self.to_el.as_mut() {
            to_el.layout_as_root(available_for_to, window, cx)
        } else {
            size(px(0.), px(0.))
        };

        let target_bounds = compute_target_bounds(self.placement, self.origin, to_size, viewport);
        let current_bounds = if self.is_closing_fade || (self.is_headless && !self.is_settled_open)
        {
            scale_bounds_centered(target_bounds, lerp_f32(0.94, 1.0, clamped))
        } else if self.is_settled_open {
            target_bounds
        } else {
            lerp_bounds(self.origin, target_bounds, self.progress)
        };

        let from_size = if let Some(from_el) = self.from_el.as_mut() {
            from_el.layout_as_root(
                size(
                    AvailableSpace::Definite(self.origin.size.width),
                    AvailableSpace::Definite(self.origin.size.height),
                ),
                window,
                cx,
            )
        } else {
            size(px(0.), px(0.))
        };

        let hero_el = if !self.is_settled_open
            && !self.is_closing_fade
            && self.hero_opacity > 0.01
            && let Some(hero) = &self.hero_builder
        {
            let frame = MorphHeroFrame {
                progress: self.progress,
                clamped,
                origin: self.origin,
                target: target_bounds,
                current: current_bounds,
            };
            let content = Rc::clone(&hero.0)(frame, window, cx);
            let mut wrapped = div()
                .opacity(self.hero_opacity)
                .child(content)
                .into_any_element();
            wrapped.layout_as_root(
                size(
                    AvailableSpace::Definite(viewport.width),
                    AvailableSpace::Definite(viewport.height),
                ),
                window,
                cx,
            );
            Some(wrapped)
        } else {
            None
        };

        let style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        let layout_id = window.request_layout(style, [], cx);

        (
            layout_id,
            MorphShellLayout {
                current_bounds,
                to_size,
                from_size,
                hero_el,
            },
        )
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let cb = state.current_bounds;
        window.insert_hitbox(cb, HitboxBehavior::BlockMouse);

        let mask = if self.is_settled_open {
            None
        } else {
            Some(ContentMask { bounds: cb })
        };

        window.with_content_mask(mask, |window| {
            if let Some(from_el) = self.from_el.as_mut() {
                let from_origin = point(
                    cb.origin.x + (cb.size.width - state.from_size.width) * 0.5,
                    cb.origin.y + (cb.size.height - state.from_size.height) * 0.5,
                );
                from_el.prepaint_at(from_origin, window, cx);
            }

            if let Some(to_el) = self.to_el.as_mut() {
                let to_origin = match self.placement {
                    MorphPlacement::Center => point(
                        cb.origin.x + (cb.size.width - state.to_size.width) * 0.5,
                        cb.origin.y + (cb.size.height - state.to_size.height) * 0.5,
                    ),
                    MorphPlacement::Popover { .. } | MorphPlacement::DrawerRight { .. } => point(
                        cb.origin.x + (cb.size.width - state.to_size.width) * 0.5,
                        cb.origin.y,
                    ),
                };
                to_el.prepaint_at(to_origin, window, cx);
            }

            if let Some(hero_el) = state.hero_el.as_mut() {
                hero_el.prepaint_at(point(px(0.), px(0.)), window, cx);
            }
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let cb = state.current_bounds;
        let clamped = self.progress.clamp(0.0, 1.0);

        let surface = if self.is_closing_fade || self.is_headless {
            MorphSurface {
                bg: self.to_surface.bg.opacity(clamped),
                border: self.to_surface.border.opacity(clamped),
                border_width: self.to_surface.border_width,
                radius: self.to_surface.radius,
            }
        } else {
            MorphSurface::lerp(self.from_surface, self.to_surface, clamped)
        };

        if clamped > 0.01 {
            let shadows = if cx.is_dark() {
                vec![
                    BoxShadow {
                        color: Hsla::black().opacity(0.38 * clamped),
                        offset: point(px(0.), px(6.)),
                        blur_radius: px(16.),
                        spread_radius: px(-2.),
                        inset: false,
                    },
                    BoxShadow {
                        color: Hsla::black().opacity(0.52 * clamped),
                        offset: point(px(0.), px(18.)),
                        blur_radius: px(44.),
                        spread_radius: px(-4.),
                        inset: false,
                    },
                ]
            } else {
                vec![BoxShadow {
                    color: Hsla::black().opacity(0.18 * clamped),
                    offset: point(px(0.), px(12.)),
                    blur_radius: px(34.),
                    spread_radius: px(-4.),
                    inset: false,
                }]
            };
            window.paint_drop_shadows(cb, Corners::all(px(surface.radius.max(0.0))), &shadows);
        }

        let corner_radii = Corners::all(px(surface.radius.max(0.0)));
        window.paint_quad(quad(
            cb,
            corner_radii,
            surface.bg,
            Edges::all(px(0.)),
            transparent_black(),
            BorderStyle::Solid,
        ));

        let mask = if self.is_settled_open {
            None
        } else {
            Some(ContentMask { bounds: cb })
        };

        window.with_content_mask(mask, |window| {
            if let Some(from_el) = self.from_el.as_mut() {
                from_el.paint(window, cx);
            }

            if let Some(to_el) = self.to_el.as_mut() {
                to_el.paint(window, cx);
            }

            if let Some(hero_el) = state.hero_el.as_mut() {
                hero_el.paint(window, cx);
            }
        });

        if surface.border_width > 0.0 {
            window.paint_quad(quad(
                cb,
                corner_radii,
                transparent_black(),
                Edges::all(px(surface.border_width.max(0.0))),
                surface.border,
                BorderStyle::Solid,
            ));
        }
    }
}
