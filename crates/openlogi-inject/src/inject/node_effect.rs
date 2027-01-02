//! Where things are in DaVinci Resolve's effects panel, and how an effect is
//! dragged out of it.
//!
//! Resolve has no command that adds a given effect to a node, and its scripting
//! offers none. Its interface names its tabs and search field to UI Automation,
//! but not the effects in the list, so an effect is found by searching for its
//! full name, which leaves one, in a place known from the search field's.

/// A point on the screen, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Point {
    pub(super) x: i32,
    pub(super) y: i32,
}

/// A rectangle on the screen, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rect {
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) right: i32,
    pub(super) bottom: i32,
}

/// From the middle of the search field to the middle of the first effect below
/// it, past the heading of its category, at 100% scaling. Measured in
/// Resolve 21.
const FIELD_TO_EFFECT: i32 = 79;

/// How many moves a drag takes.
const DRAG_MOVES: i32 = 12;

impl Rect {
    pub(super) fn center(self) -> Point {
        Point {
            x: i32::midpoint(self.left, self.right),
            y: i32::midpoint(self.top, self.bottom),
        }
    }

    pub(super) fn contains(self, point: Point) -> bool {
        (self.left..self.right).contains(&point.x) && (self.top..self.bottom).contains(&point.y)
    }

    fn height(self) -> i32 {
        self.bottom - self.top
    }

    /// Whether `other` stands beside it, as the controls of one row do.
    fn is_level_with(self, other: Self) -> bool {
        (self.top..self.bottom).contains(&other.center().y)
    }
}

/// The effects panel's search field among all text fields of the window: the
/// one right below the Library tab. `None` while the search is closed.
pub(super) fn search_field(library: Rect, fields: &[Rect]) -> Option<usize> {
    let below = library.bottom..library.bottom + 2 * library.height();
    fields.iter().position(|field| {
        below.contains(&field.center().y)
            && field.left < library.right
            && field.right > library.right
    })
}

/// The unnamed button that opens the search: the one check box right of the
/// panel's Library and Settings tabs.
pub(super) fn search_toggle(settings: Rect, boxes: &[Rect]) -> Option<usize> {
    boxes
        .iter()
        .position(|toggle| toggle.left >= settings.right && settings.is_level_with(*toggle))
}

/// The only effect left in the list by a search for its full name.
pub(super) fn found_effect(field: Rect, dpi: u32) -> Point {
    let Point { x, y } = field.center();
    let scaled = i64::from(FIELD_TO_EFFECT) * i64::from(dpi) / 96;
    Point {
        x,
        y: y + i32::try_from(scaled).unwrap_or(FIELD_TO_EFFECT),
    }
}

/// Where a node at `point` is once the node editor has moved from `before` to
/// `after`, which opening the effects panel does. `None` when the smaller
/// editor no longer shows it.
pub(super) fn follow(point: Point, before: Rect, after: Rect) -> Option<Point> {
    let moved = Point {
        x: point.x + after.left - before.left,
        y: point.y + after.top - before.top,
    };
    after.contains(moved).then_some(moved)
}

/// The positions the pointer passes through, `to` being the last.
pub(super) fn drag_path(from: Point, to: Point) -> impl Iterator<Item = Point> {
    (1..=DRAG_MOVES).map(move |step| Point {
        x: from.x + (to.x - from.x) * step / DRAG_MOVES,
        y: from.y + (to.y - from.y) * step / DRAG_MOVES,
    })
}

/// `offset` pixels into a screen of `size` as `SendInput` counts them: the
/// whole screen is 65536 wide, and the middle of the pixel is aimed at.
pub(super) fn normalized(offset: i32, size: i32) -> i32 {
    let size = i64::from(size.max(1));
    let position = (i64::from(offset) * 65536 + 32768) / size;
    i32::try_from(position).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    /// Resolve 21 on a 1920 by 1080 screen at 100%.
    const LIBRARY: (i32, i32, i32, i32) = (1508, 66, 65, 23);
    const SETTINGS: (i32, i32, i32, i32) = (1573, 66, 71, 23);

    fn named((left, top, width, height): (i32, i32, i32, i32)) -> Rect {
        rect(left, top, width, height)
    }

    #[test]
    fn the_search_field_is_the_one_below_the_library_tab() {
        let color_wheel_value = rect(18, 882, 34, 20);
        let other_panel = rect(400, 105, 300, 20);
        let search = rect(1520, 105, 380, 20);
        let library = named(LIBRARY);
        assert_eq!(
            search_field(library, &[color_wheel_value, other_panel, search]),
            Some(2)
        );
        assert_eq!(
            search_field(library, &[color_wheel_value, other_panel]),
            None
        );
    }

    #[test]
    fn the_search_button_is_right_of_the_settings_tab() {
        let library = named(LIBRARY);
        let settings = named(SETTINGS);
        let effects_button = rect(1726, 33, 79, 30);
        let viewer_button = rect(1064, 67, 20, 20);
        let search = rect(1855, 67, 20, 20);
        assert_eq!(
            search_toggle(
                settings,
                &[effects_button, viewer_button, library, settings, search]
            ),
            Some(4)
        );
    }

    #[test]
    fn the_found_effect_is_below_the_field_at_every_scaling() {
        let field = rect(1520, 105, 380, 20);
        // The list row of Color Space Transform was seen at 178 to 210.
        assert_eq!(found_effect(field, 96), Point { x: 1710, y: 194 });
        assert_eq!(found_effect(field, 144).y, 115 + 118);
    }

    #[test]
    fn a_node_is_followed_when_the_panel_opens_beside_it() {
        let closed = rect(1306, 91, 614, 320);
        let open = rect(1130, 91, 369, 320);
        let node = Point { x: 1404, y: 185 };
        assert_eq!(follow(node, closed, open), Some(Point { x: 1228, y: 185 }));
        assert_eq!(follow(node, open, open), Some(node));
        let far_right = Point { x: 1850, y: 185 };
        assert_eq!(follow(far_right, closed, open), None);
    }

    #[test]
    fn every_pixel_survives_the_scale_of_send_input() {
        for size in [1080, 1920, 3840, 5760] {
            for pixel in 0..size {
                let sent = i64::from(normalized(pixel, size));
                assert_eq!(sent * i64::from(size) / 65536, i64::from(pixel), "{size}");
            }
        }
    }

    #[test]
    fn a_drag_ends_on_its_target() {
        let from = Point { x: 1710, y: 194 };
        let to = Point { x: 1228, y: 185 };
        let path: Vec<_> = drag_path(from, to).collect();
        assert_eq!(path.len(), 12);
        assert_eq!(path.last(), Some(&to));
        assert!(path.is_sorted_by(|a, b| a.x > b.x));
    }
}
