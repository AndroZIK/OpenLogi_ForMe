//! How the ring draws the value of a slider in its slot.

use gpui::{
    FontWeight, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Point, SharedString, Styled,
    canvas, div, point, px,
};
use openlogi_ipc::ActionRingValue;
use openlogi_ui::color::{neutral, ring_accent};

/// Darker than the rest of the slot, which has the accent. The text has to be
/// readable on both.
const FILL_L: f32 = 0.44;
const TEXT: Hsla = neutral(1.0, 1.0);

/// The size of a value's text as a share of its slot's diameter, for as many
/// letters as fit at that size. A longer text is smaller.
const TEXT_SIZE: f32 = 0.28;
const LETTERS: f32 = 5.0;

/// Straight pieces the round end of the fill is drawn with.
const ARC_STEPS: u16 = 32;

/// Covers a round slot of `diameter`, in place of its icon.
pub(crate) fn face(value: &ActionRingValue, diameter: f32) -> impl IntoElement + use<> {
    let level = f32::from(value.level) / 100.0;
    let letters = value.text.chars().fold(0.0_f32, |letters, _| letters + 1.0);
    let text_size = px(diameter * TEXT_SIZE * (LETTERS / letters.max(1.0)).min(1.0));
    let fill = Hsla {
        l: FILL_L,
        ..ring_accent()
    };
    div()
        .absolute()
        .left_0()
        .top_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let mut corners = filled_part(level, f32::from(bounds.size.width))
                        .into_iter()
                        .map(|corner| bounds.origin + corner);
                    let Some(first) = corners.next() else {
                        return;
                    };
                    let mut path = PathBuilder::fill();
                    path.move_to(first);
                    for corner in corners {
                        path.line_to(corner);
                    }
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, fill);
                    }
                },
            )
            .absolute()
            .left_0()
            .top_0()
            .size_full(),
        )
        .child(
            div()
                .relative()
                .text_size(text_size)
                .line_height(text_size)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .whitespace_nowrap()
                .child(SharedString::from(value.text.clone())),
        )
}

/// The outline of a circle's part left of `level`, a share of its width. Empty
/// where there is nothing to fill.
fn filled_part(level: f32, diameter: f32) -> Vec<Point<Pixels>> {
    if level <= 0.0 {
        return Vec::new();
    }
    let radius = diameter / 2.0;
    // From the circle's left end to the two points where the edge crosses it.
    let reach = (1.0 - 2.0 * level.min(1.0)).acos();
    (0..=ARC_STEPS)
        .map(|step| {
            let angle = reach * (f32::from(step) / f32::from(ARC_STEPS) * 2.0 - 1.0);
            let (sin, cos) = angle.sin_cos();
            point(px(radius - radius * cos), px(radius - radius * sin))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn width(level: f32) -> f32 {
        filled_part(level, 50.0)
            .into_iter()
            .map(|corner| f32::from(corner.x))
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_slot_fills_from_the_left_up_to_its_level() {
        assert!(filled_part(0.0, 50.0).is_empty());
        for (level, expected) in [(0.1, 5.0), (0.5, 25.0), (0.8, 40.0), (1.0, 50.0)] {
            assert!((width(level) - expected).abs() < 0.01, "{level}");
        }
    }

    #[test]
    fn the_fill_stays_inside_its_round_slot() {
        for percent in 1..=100_u8 {
            for corner in filled_part(f32::from(percent) / 100.0, 50.0) {
                let (x, y) = (f32::from(corner.x) - 25.0, f32::from(corner.y) - 25.0);
                assert!(x.hypot(y) < 25.01, "{percent}: {corner:?}");
            }
        }
    }
}
