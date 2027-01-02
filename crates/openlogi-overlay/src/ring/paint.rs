//! The ring's look: pale, slightly see-through bubbles that float over whatever
//! is on the desktop, and a purple one where the pointer aims.

use gpui::{
    BoxShadow, Div, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Point, Rgba,
    SharedString, Styled, canvas, div, point, prelude::FluentBuilder as _, px, svg,
};
use openlogi_ipc::ActionRingValue;
use openlogi_ui::action_icons::RING_CANCEL_ICON;
use openlogi_ui::color::{neutral, ring_accent};

use crate::slider;

use super::layout::{
    Geometry, Grow, LABEL_LINE_HEIGHT, LABEL_LINES, LABEL_MAX_HEIGHT, LABEL_PADDING_Y, LabelPlace,
};

/// Lighter than any page by its shadow, and cool, so it also reads over white.
const BUBBLE: Hsla = hsla_const(0.63, 0.45, 0.975, 0.92);
const EMPTY_BUBBLE: Hsla = hsla_const(0.63, 0.45, 0.975, 0.28);
const GLYPH: Hsla = neutral(0.07, 1.0);
const SELECTED_GLYPH: Hsla = neutral(1.0, 1.0);
const SHADOW: Hsla = neutral(0.0, 0.16);
const CANCEL: Hsla = hsla_const(0.63, 0.35, 0.95, 0.66);
const CANCEL_AIMED: Hsla = hsla_const(0.96, 0.62, 0.72, 0.86);
const LABEL_FILL: Hsla = neutral(1.0, 1.0);
const LABEL_TEXT: Hsla = neutral(0.10, 1.0);
const LABEL_SHADOW: Hsla = neutral(0.0, 0.22);
const LABEL_PADDING_X: f32 = 8.0;
/// Too faint to see, and enough for macOS to give the ring the click: at 1/255
/// alpha it reached the app under the ring, at 0.01 the ring held it (measured
/// on macOS 27).
const FOOTPRINT: Hsla = neutral(0.5, 0.01);

const fn hsla_const(h: f32, s: f32, l: f32, a: f32) -> Hsla {
    Hsla { h, s, l, a }
}

fn mix(from: Hsla, to: Hsla, share: f32) -> Hsla {
    let (from, to) = (Rgba::from(from), Rgba::from(to));
    let between = |from: f32, to: f32| (to - from).mul_add(share, from);
    Rgba {
        r: between(from.r, to.r),
        g: between(from.g, to.g),
        b: between(from.b, to.b),
        a: between(from.a, to.a),
    }
    .into()
}

fn disc(geometry: Geometry, (x, y): (f32, f32), size: f32) -> Div {
    let middle = geometry.window / 2.0;
    div()
        .absolute()
        .left(px(middle + x - size / 2.0))
        .top(px(middle + y - size / 2.0))
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
}

pub(super) struct Bubble<'a> {
    pub(super) at: (f32, f32),
    pub(super) icon: SharedString,
    /// From idle at `0.0` to aimed at at `1.0`.
    pub(super) highlight: f32,
    /// From not there at `0.0` to fully drawn at `1.0`.
    pub(super) presence: f32,
    pub(super) scale: f32,
    /// Drawn in place of the icon.
    pub(super) value: Option<&'a ActionRingValue>,
}

pub(super) fn bubble(geometry: Geometry, bubble: Bubble<'_>) -> Div {
    let size = geometry.slot * bubble.scale;
    let fill = mix(BUBBLE, ring_accent(), bubble.highlight);
    let glyph = mix(GLYPH, SELECTED_GLYPH, bubble.highlight);
    disc(geometry, bubble.at, size)
        .bg(fill.opacity(bubble.presence))
        .shadow(vec![BoxShadow {
            color: SHADOW.opacity(bubble.presence),
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(5.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .map(|disc| match bubble.value {
            Some(value) => disc.child(slider::face(value, size)),
            None => disc.child(
                svg()
                    .path(bubble.icon)
                    .size(px(geometry.glyph))
                    .flex_none()
                    .text_color(glyph.opacity(bubble.presence)),
            ),
        })
}

pub(super) fn empty_bubble(geometry: Geometry, at: (f32, f32), presence: f32) -> Div {
    disc(geometry, at, geometry.slot).bg(EMPTY_BUBBLE.opacity(presence))
}

pub(super) fn cancel_bubble(geometry: Geometry, aimed: bool, presence: f32) -> Div {
    let fill = if aimed { CANCEL_AIMED } else { CANCEL };
    disc(geometry, (0.0, 0.0), geometry.cancel * presence)
        .bg(fill.opacity(presence))
        // At its own size from the start the mark would stick out of the circle.
        .when(presence > 0.6, |cancel| {
            cancel.child(
                svg()
                    .path(RING_CANCEL_ICON)
                    .size(px(geometry.cancel_glyph))
                    .flex_none()
                    .text_color(GLYPH.opacity(presence)),
            )
        })
}

pub(super) fn footprint(geometry: Geometry) -> Div {
    disc(geometry, (0.0, 0.0), geometry.footprint()).bg(FOOTPRINT)
}

/// The short arc outside a slot at `at` that says it is a folder. Its pale edge
/// keeps it readable over a dark desktop.
pub(super) fn folder_mark(
    geometry: Geometry,
    at: (f32, f32),
    presence: f32,
) -> impl IntoElement + use<> {
    const HALF_SPREAD: f32 = 0.34;
    let radius = geometry.slot / 2.0 + 4.5;
    let direction = at.1.atan2(at.0);
    let middle = geometry.window / 2.0;
    let on_arc = move |turned: f32, radius: f32| -> Point<Pixels> {
        let (sin, cos) = (direction + turned).sin_cos();
        point(
            px(cos.mul_add(radius, middle + at.0)),
            px(sin.mul_add(radius, middle + at.1)),
        )
    };
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            for (width, spread, color) in
                [(4.5, HALF_SPREAD + 0.05, BUBBLE), (2.0, HALF_SPREAD, GLYPH)]
            {
                let mut path = PathBuilder::stroke(px(width));
                path.move_to(bounds.origin + on_arc(-spread, radius));
                // The tangents at both ends meet here.
                let control = on_arc(0.0, radius / spread.cos());
                path.curve_to(
                    bounds.origin + on_arc(spread, radius),
                    bounds.origin + control,
                );
                if let Ok(path) = path.build() {
                    window.paint_path(path, color.opacity(presence));
                }
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size(px(geometry.window))
}

pub(super) fn label(geometry: Geometry, place: LabelPlace, text: SharedString) -> Div {
    let middle = geometry.window / 2.0;
    let bubble = div()
        .max_w(px(place.width))
        .px(px(LABEL_PADDING_X))
        .py(px(LABEL_PADDING_Y))
        .rounded(px(5.0))
        .bg(LABEL_FILL)
        .shadow(vec![BoxShadow {
            color: LABEL_SHADOW,
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(6.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .text_xs()
        .line_height(px(LABEL_LINE_HEIGHT))
        .text_color(LABEL_TEXT)
        .line_clamp(LABEL_LINES)
        .text_ellipsis()
        .child(text);
    div()
        .absolute()
        .left(px(middle + place.left))
        .top(px(middle + place.top))
        .w(px(place.width))
        .h(px(LABEL_MAX_HEIGHT))
        .flex()
        .map(|region| match place.horizontal {
            Grow::Before => region.justify_end(),
            Grow::Centred => region.justify_center(),
            Grow::After => region.justify_start(),
        })
        .map(|region| match place.vertical {
            Grow::Before => region.items_end(),
            Grow::Centred => region.items_center(),
            Grow::After => region.items_start(),
        })
        .child(bubble)
}
