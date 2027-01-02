//! Where everything in the ring is, and what the pointer aims at. Offsets are
//! from the ring's centre in points, with Y pointing down.

use std::f32::consts::PI;

use gpui::{Bounds, Pixels};
use openlogi_core::binding::{ActionRingPosition, ActionRingSize, ActionRingSlot};
use openlogi_ipc::{ActionRingInvocation, ActionRingPresentation};

/// The window leaves room for a label beside the outermost slot.
const LABEL_ROOM: f32 = 150.0;
/// What the display must still show around the outermost slot.
const MARGIN: f32 = 6.0;
pub(super) const LABEL_GAP: f32 = 7.0;
/// Space a label keeps from the edge, where its shadow would be cut off.
const LABEL_EDGE: f32 = 6.0;
const LABEL_MAX_WIDTH: f32 = 170.0;
/// A label with less room than this beside its slot goes above or below it.
const LABEL_MIN_WIDTH: f32 = 90.0;
pub(super) const LABEL_LINE_HEIGHT: f32 = 16.0;
pub(super) const LABEL_PADDING_Y: f32 = 4.0;
/// A label wraps once, then ends in an ellipsis.
pub(super) const LABEL_LINES: usize = 2;
pub(super) const LABEL_MAX_HEIGHT: f32 = LABEL_LINE_HEIGHT * 2.0 + LABEL_PADDING_Y * 2.0;

/// Folder items stand this far apart, so eight of them span less than half a turn.
const FAN_STEP: f32 = PI / 8.0;
/// The folder's outermost items are chosen this far past their own direction.
const FAN_SLACK: f32 = FAN_STEP * 0.75;

/// In points. The proportions are measured from recordings of the ring in Logi
/// Options+.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Geometry {
    /// From the centre to each slot's centre.
    pub(super) radius: f32,
    /// From the centre to each item of an open folder.
    pub(super) fan_radius: f32,
    pub(super) slot: f32,
    pub(super) glyph: f32,
    pub(super) cancel: f32,
    pub(super) cancel_glyph: f32,
    /// The side of the window, which is square and transparent around the slots.
    pub(crate) window: f32,
    /// How far the window may hang over the display's edge. Only room for labels
    /// does, and a label moves to where there is room.
    pub(crate) overhang: f32,
}

impl Geometry {
    pub(crate) fn of(invocation: &ActionRingInvocation) -> Self {
        let has_folder = invocation.slots.values().any(|slot| slot.folder.is_some());
        Self::sized(invocation.size, has_folder)
    }

    pub(crate) const fn sized(size: ActionRingSize, has_folder: bool) -> Self {
        let (radius, slot, glyph, cancel, cancel_glyph) = match size {
            ActionRingSize::Small => (66.0, 38.0, 18.0, 25.0, 11.0),
            ActionRingSize::Medium => (80.0, 46.0, 22.0, 30.0, 12.0),
            ActionRingSize::Large => (98.0, 56.0, 27.0, 37.0, 15.0),
        };
        let fan_radius = radius * 2.2;
        let outermost = if has_folder { fan_radius } else { radius } + slot / 2.0;
        Self {
            radius,
            fan_radius,
            slot,
            glyph,
            cancel,
            cancel_glyph,
            window: 2.0 * (outermost + LABEL_ROOM),
            overhang: LABEL_ROOM - MARGIN,
        }
    }

    /// Inside the centre circle nothing is chosen: a click there, or a held trigger
    /// released there, closes the ring. A slot lights up as the pointer leaves it.
    const fn dead_zone(self) -> f32 {
        self.cancel / 2.0
    }

    /// Past here the pointer chooses from the open folder.
    const fn fan_edge(self) -> f32 {
        f32::midpoint(self.radius, self.fan_radius)
    }

    /// Takes in everything drawn in the ring, for the nearly invisible disc under
    /// it: a click between the slots belongs to the ring, but macOS hands a click
    /// on a nearly transparent pixel to the window below.
    pub(super) fn footprint(self) -> f32 {
        self.window - 2.0 * (LABEL_ROOM - MARGIN)
    }
}

/// A position in the ring, ordered so that it can key what the ring draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Target {
    folder: Option<ActionRingSlot>,
    slot: ActionRingSlot,
}

impl From<ActionRingPosition> for Target {
    fn from(ActionRingPosition { folder, slot }: ActionRingPosition) -> Self {
        Self { folder, slot }
    }
}

impl From<ActionRingSlot> for Target {
    fn from(slot: ActionRingSlot) -> Self {
        Self { folder: None, slot }
    }
}

impl From<Target> for ActionRingPosition {
    fn from(Target { folder, slot }: Target) -> Self {
        Self { folder, slot }
    }
}

impl Target {
    /// The folder an item is in.
    pub(super) fn parent(self) -> Option<Self> {
        self.folder.map(Self::from)
    }

    /// The folder that is fanned out while the pointer aims here.
    pub(super) fn open_folder(self, invocation: &ActionRingInvocation) -> Option<ActionRingSlot> {
        self.folder.or_else(|| {
            self.presentation(invocation)?
                .folder
                .is_some()
                .then_some(self.slot)
        })
    }

    pub(super) fn presentation(
        self,
        invocation: &ActionRingInvocation,
    ) -> Option<&ActionRingPresentation> {
        match self.folder {
            Some(folder) => invocation
                .slots
                .get(&folder)?
                .folder
                .as_ref()?
                .get(&self.slot),
            None => invocation.slots.get(&self.slot),
        }
    }
}

/// Clockwise on screen from Right, in radians.
fn angle_of(slot: ActionRingSlot) -> f32 {
    let (x, y) = slot.unit_offset();
    y.atan2(x)
}

/// The items of the folder at `folder` and the direction of each, spread evenly
/// around the folder's own. They read left to right, or top to bottom.
pub(super) fn fan(folder: ActionRingSlot, invocation: &ActionRingInvocation) -> Vec<(Target, f32)> {
    let Some(items) = invocation
        .slots
        .get(&folder)
        .and_then(|slot| slot.folder.as_ref())
    else {
        return Vec::new();
    };
    // Clockwise runs right to left below the centre, and upwards on its left.
    let (x, y) = folder.unit_offset();
    let backwards = x < -0.01 || (x < 0.01 && y > 0.0);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a folder holds at most eight items"
    )]
    let step_of = |index: usize| {
        let from_middle = index as f32 - (items.len() as f32 - 1.0) / 2.0;
        if backwards { -from_middle } else { from_middle }
    };
    items
        .keys()
        .enumerate()
        .map(|(index, slot)| {
            let target = Target {
                folder: Some(folder),
                slot: *slot,
            };
            (target, step_of(index).mul_add(FAN_STEP, angle_of(folder)))
        })
        .collect()
}

/// The centre of `target` once the ring and its folder are fully open.
pub(super) fn centre_of(
    target: Target,
    invocation: &ActionRingInvocation,
    geometry: Geometry,
) -> (f32, f32) {
    let Some(folder) = target.folder else {
        return polar(angle_of(target.slot), geometry.radius);
    };
    let angle = fan(folder, invocation)
        .into_iter()
        .find_map(|(item, angle)| (item == target).then_some(angle));
    polar(
        angle.unwrap_or_else(|| angle_of(folder)),
        geometry.fan_radius,
    )
}

/// On its way out of the folder, `out` from `0.0` to `1.0`.
pub(super) fn fanning_out(
    folder: ActionRingSlot,
    angle: f32,
    geometry: Geometry,
    out: f32,
) -> (f32, f32) {
    let from = angle_of(folder);
    polar(
        (angle - from).mul_add(out, from),
        (geometry.fan_radius - geometry.radius).mul_add(out, geometry.radius),
    )
}

pub(super) fn polar(angle: f32, radius: f32) -> (f32, f32) {
    let (sin, cos) = angle.sin_cos();
    (cos * radius, sin * radius)
}

/// The pointer need not be over a slot, so a hand that overshoots still chooses
/// it. `open` is the folder whose items can be chosen now.
pub(super) fn aimed(
    invocation: &ActionRingInvocation,
    geometry: Geometry,
    open: Option<ActionRingSlot>,
    (x, y): (f32, f32),
) -> Option<Target> {
    let distance = x.hypot(y);
    if distance < geometry.dead_zone() {
        return None;
    }
    if let Some(folder) = open.filter(|_| distance > geometry.fan_edge()) {
        let direction = y.atan2(x);
        let away = |angle: f32| ((angle - direction + PI).rem_euclid(2.0 * PI) - PI).abs();
        let nearest = fan(folder, invocation)
            .into_iter()
            .map(|(item, angle)| (item, away(angle)))
            .min_by(|(_, one), (_, other)| one.total_cmp(other));
        if let Some((item, _)) = nearest.filter(|(_, away)| *away <= FAN_SLACK) {
            return Some(item);
        }
    }
    let slot = ActionRingSlot::toward(x, y);
    invocation
        .slots
        .contains_key(&slot)
        .then(|| Target::from(slot))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grow {
    Before,
    Centred,
    After,
}

impl Grow {
    fn away_from_centre(offset: f32) -> Self {
        if offset > 0.01 {
            Self::After
        } else if offset < -0.01 {
            Self::Before
        } else {
            Self::Centred
        }
    }
}

/// The region a label is set in, and the side of it the label keeps to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LabelPlace {
    pub(super) left: f32,
    pub(super) top: f32,
    pub(super) width: f32,
    pub(super) horizontal: Grow,
    pub(super) vertical: Grow,
}

impl LabelPlace {
    /// The label of the slot centred at `(x, y)` sits just outside it and grows away
    /// from the ring's centre, so it covers no other slot. Where `visible`, the part
    /// of the window on the display, leaves no room there, it goes above or below
    /// the slot instead.
    pub(super) fn of((x, y): (f32, f32), geometry: Geometry, visible: Bounds<Pixels>) -> Self {
        let left_edge = visible.left().as_f32() + LABEL_EDGE;
        let right_edge = visible.right().as_f32() - LABEL_EDGE;
        let fits_vertically = |grow: Grow, anchor: f32| match grow {
            Grow::Before => anchor - LABEL_MAX_HEIGHT >= visible.top().as_f32() + LABEL_EDGE,
            Grow::Centred => true,
            Grow::After => anchor + LABEL_MAX_HEIGHT <= visible.bottom().as_f32() - LABEL_EDGE,
        };
        let room = |grow: Grow, anchor: f32| match grow {
            Grow::Before => anchor - left_edge,
            Grow::Centred => 2.0 * (anchor - left_edge).min(right_edge - anchor),
            Grow::After => right_edge - anchor,
        };

        let distance = x.hypot(y);
        let outwards = (distance + geometry.slot / 2.0 + LABEL_GAP) / distance;
        let mut anchor = (x * outwards, y * outwards);
        let mut horizontal = Grow::away_from_centre(x);
        let mut vertical = Grow::away_from_centre(y);
        if !fits_vertically(vertical, anchor.1) || room(horizontal, anchor.0) < LABEL_MIN_WIDTH {
            let off = geometry.slot / 2.0 + LABEL_GAP;
            vertical = if y > 0.0 { Grow::After } else { Grow::Before };
            anchor = (x, if y > 0.0 { y + off } else { y - off });
            if !fits_vertically(vertical, anchor.1) {
                (vertical, anchor.1) = if y > 0.0 {
                    (Grow::Before, y - off)
                } else {
                    (Grow::After, y + off)
                };
            }
            horizontal = Grow::Centred;
            if room(horizontal, anchor.0) < LABEL_MIN_WIDTH {
                (horizontal, anchor.0) = if x > 0.0 {
                    (Grow::Before, right_edge)
                } else {
                    (Grow::After, left_edge)
                };
            }
        }

        let width = room(horizontal, anchor.0).clamp(0.0, LABEL_MAX_WIDTH);
        let start = |grow: Grow, anchor: f32, length: f32| match grow {
            Grow::Before => anchor - length,
            Grow::Centred => anchor - length / 2.0,
            Grow::After => anchor,
        };
        Self {
            left: start(horizontal, anchor.0, width),
            top: start(vertical, anchor.1, LABEL_MAX_HEIGHT),
            width,
            horizontal,
            vertical,
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Size, point, px};

    use super::super::tests::{folder_ring, full_folder_ring, in_folder};
    use super::*;

    const MEDIUM: Geometry = Geometry::sized(ActionRingSize::Medium, true);

    fn aim(
        ring: &ActionRingInvocation,
        open: Option<ActionRingSlot>,
        at: (f32, f32),
    ) -> Option<ActionRingPosition> {
        aimed(ring, MEDIUM, open, at).map(Into::into)
    }

    #[test]
    fn only_an_open_folder_is_chosen_from_and_only_past_the_ring() {
        let ring = folder_ring();
        let top = Some(ActionRingSlot::Top);
        let folder = Some(ActionRingPosition::from(ActionRingSlot::Top));
        let item = Some(in_folder(ActionRingSlot::Top, ActionRingSlot::Top));
        assert_eq!(aim(&ring, None, (0.0, -MEDIUM.fan_radius)), folder);
        assert_eq!(aim(&ring, top, (0.0, -MEDIUM.fan_radius)), item);
        assert_eq!(aim(&ring, top, (0.0, -MEDIUM.radius)), folder);
        assert_eq!(
            aim(&ring, top, (MEDIUM.fan_radius, 0.0)),
            Some(ActionRingSlot::Right.into()),
            "away from its items the ring is chosen from as before"
        );
        assert_eq!(aim(&ring, top, (0.0, 2.0)), None);
    }

    #[test]
    fn every_item_of_a_full_folder_is_chosen_where_it_is_drawn() {
        for folder in ActionRingSlot::ALL {
            let ring = full_folder_ring(folder);
            let items = fan(folder, &ring);
            assert_eq!(items.len(), 8);
            for (item, _) in &items {
                let at = centre_of(*item, &ring, MEDIUM);
                assert_eq!(
                    aimed(&ring, MEDIUM, Some(folder), at),
                    Some(*item),
                    "{folder:?}"
                );
            }
            for pair in items.windows(2) {
                let (one, other) = (
                    centre_of(pair[0].0, &ring, MEDIUM),
                    centre_of(pair[1].0, &ring, MEDIUM),
                );
                let apart = (one.0 - other.0).hypot(one.1 - other.1);
                assert!(apart > MEDIUM.slot, "{folder:?}'s items overlap");
            }
        }
    }

    #[test]
    fn a_folder_reads_left_to_right_or_top_to_bottom() {
        for folder in ActionRingSlot::ALL {
            let ring = full_folder_ring(folder);
            let items = fan(folder, &ring);
            let (first, last) = (
                centre_of(items[0].0, &ring, MEDIUM),
                centre_of(items[7].0, &ring, MEDIUM),
            );
            if matches!(folder, ActionRingSlot::Left | ActionRingSlot::Right) {
                assert!(first.1 < last.1, "{folder:?}");
            } else if matches!(folder, ActionRingSlot::Top | ActionRingSlot::Bottom) {
                assert!(first.0 < last.0, "{folder:?}");
            }
        }
    }

    fn whole_window(geometry: Geometry) -> Bounds<Pixels> {
        let half = geometry.window / 2.0;
        Bounds::new(
            point(px(-half), px(-half)),
            Size::new(px(geometry.window), px(geometry.window)),
        )
    }

    fn covers(place: LabelPlace, (x, y): (f32, f32), geometry: Geometry) -> bool {
        let nearest_x = x.clamp(place.left, place.left + place.width);
        let nearest_y = y.clamp(place.top, place.top + LABEL_MAX_HEIGHT);
        (x - nearest_x).hypot(y - nearest_y) < geometry.slot / 2.0
    }

    #[track_caller]
    fn assert_inside(place: LabelPlace, visible: Bounds<Pixels>) {
        assert!(
            place.left >= visible.left().as_f32()
                && place.top >= visible.top().as_f32()
                && place.left + place.width <= visible.right().as_f32()
                && place.top + LABEL_MAX_HEIGHT <= visible.bottom().as_f32(),
            "{place:?} leaves {visible:?}"
        );
        assert!(place.width >= LABEL_MIN_WIDTH, "{place:?} is too narrow");
    }

    #[test]
    fn a_label_stays_in_the_window_and_off_every_slot() {
        for size in ActionRingSize::ALL {
            for folder in ActionRingSlot::ALL {
                let ring = full_folder_ring(folder);
                let geometry = Geometry::sized(size, true);
                let items = fan(folder, &ring);
                for (item, _) in &items {
                    let at = centre_of(*item, &ring, geometry);
                    let place = LabelPlace::of(at, geometry, whole_window(geometry));
                    assert_inside(place, whole_window(geometry));
                    for (other, _) in &items {
                        let other = centre_of(*other, &ring, geometry);
                        assert!(!covers(place, other, geometry), "{folder:?} {place:?}");
                    }
                }
            }
            let geometry = Geometry::sized(size, false);
            for slot in ActionRingSlot::ALL {
                let at = polar(angle_of(slot), geometry.radius);
                let place = LabelPlace::of(at, geometry, whole_window(geometry));
                assert_inside(place, whole_window(geometry));
                for other in ActionRingSlot::ALL {
                    let other = polar(angle_of(other), geometry.radius);
                    assert!(!covers(place, other, geometry), "{slot:?} {place:?}");
                }
            }
        }
    }

    /// A ring opened in a corner hangs the window over the display's edges by the
    /// whole [`Geometry::overhang`].
    #[test]
    fn a_label_stays_on_the_display_and_off_its_own_slot_in_every_corner() {
        for size in ActionRingSize::ALL {
            let geometry = Geometry::sized(size, true);
            let half = geometry.window / 2.0;
            let near = half - geometry.overhang;
            for (right, bottom) in [(near, near), (half, near), (near, half)] {
                for mirrored in [false, true] {
                    let (x, y) = if mirrored {
                        (-right, -bottom)
                    } else {
                        (-half, -half)
                    };
                    let extent = Size::new(px(half + right), px(half + bottom));
                    let visible = Bounds::new(point(px(x), px(y)), extent);
                    for folder in ActionRingSlot::ALL {
                        let ring = full_folder_ring(folder);
                        for (item, _) in fan(folder, &ring) {
                            let at = centre_of(item, &ring, geometry);
                            let place = LabelPlace::of(at, geometry, visible);
                            assert_inside(place, visible);
                            assert!(!covers(place, at, geometry), "{folder:?} {place:?}");
                        }
                    }
                }
            }
        }
    }
}
