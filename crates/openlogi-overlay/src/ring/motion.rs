//! How the ring moves. Everything here is a function of the time it is asked
//! about, so a frame drawn late lands where it should and tests need no frames.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use openlogi_core::binding::ActionRingSlot;
use openlogi_ipc::ActionRingInvocation;

use super::layout::Target;

/// The centre circle grows first, then the slots move out from around it.
const OPENING: Duration = Duration::from_millis(260);
const CANCEL_GROWS: Duration = Duration::from_millis(90);
const SLOTS_WAIT: Duration = Duration::from_millis(40);
const HIGHLIGHT: Duration = Duration::from_millis(110);
const FAN: Duration = Duration::from_millis(190);
/// How long a ring closed without an action takes to fade.
pub(crate) const CLOSING: Duration = Duration::from_millis(150);

/// A value on its way from one place to another. Sent somewhere new halfway, it
/// turns around from where it is.
#[derive(Clone, Copy, Debug)]
struct Tween {
    from: f32,
    to: f32,
    started: Instant,
    lasts: Duration,
}

impl Tween {
    const fn new(from: f32, to: f32, started: Instant, lasts: Duration) -> Self {
        Self {
            from,
            to,
            started,
            lasts,
        }
    }

    fn value(self, now: Instant) -> f32 {
        let passed = now.saturating_duration_since(self.started);
        (self.to - self.from).mul_add(eased(passed, self.lasts), self.from)
    }

    fn moving(self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) < self.lasts
    }

    fn head_for(&mut self, to: f32, now: Instant) {
        if (self.to - to).abs() > f32::EPSILON {
            *self = Self::new(self.value(now), to, now, self.lasts);
        }
    }
}

/// Fast at first, then settling: `0.0` at the start, `1.0` once `lasts` is over.
fn eased(passed: Duration, lasts: Duration) -> f32 {
    let left = 1.0 - (passed.as_secs_f32() / lasts.as_secs_f32()).min(1.0);
    1.0 - left.powi(3)
}

/// Each `0.0` to `1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Presence {
    pub(super) cancel: f32,
    pub(super) slots: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Motion {
    opened: Instant,
    closed: Option<Instant>,
    highlights: BTreeMap<Target, Tween>,
    fans: BTreeMap<ActionRingSlot, Tween>,
    target: Option<Target>,
}

impl Motion {
    pub(super) const fn opening(now: Instant) -> Self {
        Self {
            opened: now,
            closed: None,
            highlights: BTreeMap::new(),
            fans: BTreeMap::new(),
            target: None,
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) const fn restart_opening(&mut self, now: Instant) {
        self.opened = now;
    }

    #[cfg(any(not(target_os = "macos"), test))]
    pub(super) const fn close(&mut self, now: Instant) {
        self.closed = Some(now);
    }

    pub(super) const fn closing(&self) -> bool {
        self.closed.is_some()
    }

    /// Light `target` up, and fan its folder out.
    pub(super) fn point_at(
        &mut self,
        target: Option<Target>,
        invocation: &ActionRingInvocation,
        now: Instant,
    ) {
        if self.target == target {
            return;
        }
        self.target = target;
        let lit = [target, target.and_then(Target::parent)];
        let fan = target.and_then(|target| target.open_folder(invocation));
        for (slot, tween) in &mut self.fans {
            if Some(*slot) != fan {
                tween.head_for(0.0, now);
            }
        }
        for (lit_before, tween) in &mut self.highlights {
            if !lit.contains(&Some(*lit_before)) {
                tween.head_for(0.0, now);
            }
        }
        for target in lit.into_iter().flatten() {
            self.highlights
                .entry(target)
                .or_insert_with(|| Tween::new(0.0, 0.0, now, HIGHLIGHT))
                .head_for(1.0, now);
        }
        if let Some(slot) = fan {
            self.fans
                .entry(slot)
                .or_insert_with(|| Tween::new(0.0, 0.0, now, FAN))
                .head_for(1.0, now);
        }
    }

    pub(super) fn presence(&self, now: Instant) -> Presence {
        let left = self.closed.map_or(1.0, |closed| {
            1.0 - eased(now.saturating_duration_since(closed), CLOSING)
        });
        let passed = now.saturating_duration_since(self.opened);
        Presence {
            cancel: eased(passed, CANCEL_GROWS).min(left),
            slots: eased(
                passed.saturating_sub(SLOTS_WAIT),
                OPENING.saturating_sub(SLOTS_WAIT),
            )
            .min(left),
        }
    }

    pub(super) fn highlight(&self, target: Target, now: Instant) -> f32 {
        self.highlights
            .get(&target)
            .map_or(0.0, |tween| tween.value(now))
    }

    /// How far out the folder at `slot` is.
    pub(super) fn fan(&self, slot: ActionRingSlot, now: Instant) -> f32 {
        self.fans.get(&slot).map_or(0.0, |tween| tween.value(now))
    }

    /// Whether the next frame differs from the one at `now`.
    pub(super) fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.opened) < OPENING
            || self
                .closed
                .is_some_and(|closed| now.saturating_duration_since(closed) < CLOSING)
            || self
                .highlights
                .values()
                .chain(self.fans.values())
                .any(|tween| tween.moving(now))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{folder_ring, in_folder};
    use super::*;

    #[test]
    fn a_ring_opens_from_the_centre_and_comes_to_rest() {
        let start = Instant::now();
        let motion = Motion::opening(start);
        let at = |millis| start + Duration::from_millis(millis);
        assert_eq!(
            motion.presence(start),
            Presence {
                cancel: 0.0,
                slots: 0.0
            }
        );
        let early = motion.presence(at(60));
        assert!(early.cancel > early.slots && early.slots > 0.0, "{early:?}");
        assert!(motion.moving(at(200)));
        assert_eq!(
            motion.presence(at(260)),
            Presence {
                cancel: 1.0,
                slots: 1.0
            }
        );
        assert!(!motion.moving(at(260)), "a ring at rest draws no frames");
    }

    #[test]
    fn a_ring_closed_while_opening_fades_from_where_it_is() {
        let start = Instant::now();
        let mut motion = Motion::opening(start);
        let closed = start + Duration::from_millis(80);
        let before = motion.presence(closed);
        motion.close(closed);
        assert_eq!(motion.presence(closed), before);
        assert!(motion.moving(closed));
        let gone = motion.presence(closed + CLOSING);
        assert!(gone.cancel.abs() < 1e-6 && gone.slots.abs() < 1e-6);
    }

    #[test]
    fn leaving_a_folder_halfway_folds_it_from_where_it_is() {
        let start = Instant::now();
        let ring = folder_ring();
        let mut motion = Motion::opening(start);
        motion.point_at(Some(ActionRingSlot::Top.into()), &ring, start);
        let halfway = start + FAN / 3;
        let out = motion.fan(ActionRingSlot::Top, halfway);
        assert!(out > 0.0 && out < 1.0, "{out}");
        motion.point_at(Some(ActionRingSlot::Right.into()), &ring, halfway);
        assert!((motion.fan(ActionRingSlot::Top, halfway) - out).abs() < 1e-6);
        assert!(motion.fan(ActionRingSlot::Top, halfway + FAN).abs() < 1e-6);
    }

    #[test]
    fn a_folder_stays_lit_and_open_while_one_of_its_items_is_lit() {
        let start = Instant::now();
        let ring = folder_ring();
        let item = Target::from(in_folder(ActionRingSlot::Top, ActionRingSlot::Top));
        let mut motion = Motion::opening(start);
        motion.point_at(Some(ActionRingSlot::Top.into()), &ring, start);
        let later = start + FAN;
        motion.point_at(Some(item), &ring, later);
        let end = later + FAN;
        for lit in [item, ActionRingSlot::Top.into()] {
            assert!((motion.highlight(lit, end) - 1.0).abs() < 1e-6, "{lit:?}");
        }
        assert!((motion.fan(ActionRingSlot::Top, end) - 1.0).abs() < 1e-6);
    }
}
