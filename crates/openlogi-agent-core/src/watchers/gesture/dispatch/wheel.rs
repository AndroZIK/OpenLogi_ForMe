//! Thumb-wheel binding state for one captured session's input dispatcher.
//!
//! Each physical rotation direction owns an independent state machine. Within
//! one direction, continuous scrolling and discrete actions are mutually
//! exclusive states; suppressed input clears either. Changing the effective
//! binding or sensitivity discards progress and cooldown from the previous
//! configuration.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use openlogi_core::binding::{Action, ButtonId, Effect};
use openlogi_core::config::ThumbwheelSensitivity;
use openlogi_core::scroll::ScrollDelta;
use openlogi_hid::thumbwheel::WheelResolution;
use openlogi_inject::StepTarget;

/// Idle gap after which a partly accumulated discrete action or scroll dead
/// zone is forgotten, so slow intermittent nudges do not eventually cross it.
const ACTION_DECAY: Duration = Duration::from_millis(300);

/// Increments a scroll roll must reach before it moves anything. Resting a
/// thumb on the wheel reports a stray increment or two (MX Master 4, 120 per
/// revolution), which must not scroll.
const SCROLL_DEAD_ZONE: i32 = 3;

/// Pause the wheel must make after a discrete action fires before it can fire
/// again, so one flick triggers once however long it spins.
const ACTION_COOLDOWN: Duration = Duration::from_millis(200);

/// Bound synchronous action dispatch for one captured event.
const MAX_REPEATS_PER_EVENT: i32 = 20;

/// How far back a roll's speed is measured.
const SPEED_WINDOW: Duration = Duration::from_millis(100);

/// Rotation within [`SPEED_WINDOW`], in revolutions, from which a playhead
/// takes long steps: 1.5 revolutions per second. Placing a cut by single frames
/// stays well below it.
const FAST_ROLL: f64 = 0.15;

/// Rotation within [`SPEED_WINDOW`] below which it takes single frames again.
/// Lower than [`FAST_ROLL`], so a roll near that speed does not switch to and
/// fro.
const SLOW_ROLL: f64 = 0.08;

/// Increments per revolution of a wheel that does not report it, as on an MX
/// Master 4.
const USUAL_INCREMENTS: u16 = 120;

/// Reversing the physical wheel must not cancel progress already earned in the
/// other direction.
#[derive(Default)]
pub(super) struct WheelAccumulators {
    up: WheelDirection,
    down: WheelDirection,
    undecided: Option<Undecided>,
    roll: Roll,
}

/// The rotation of the last [`SPEED_WINDOW`], all in one direction.
#[derive(Default)]
struct Roll {
    direction: Option<PhysicalDirection>,
    reports: VecDeque<(Instant, i32)>,
    fast: bool,
}

impl Roll {
    fn is_fast(&mut self, rotation: WheelRotation, per_revolution: u16, now: Instant) -> bool {
        if self.direction != Some(rotation.direction) {
            *self = Self {
                direction: Some(rotation.direction),
                ..Self::default()
            };
        }
        self.reports
            .retain(|(at, _)| now.saturating_duration_since(*at) < SPEED_WINDOW);
        self.reports.push_back((now, rotation.magnitude));
        let increments: f64 = self
            .reports
            .iter()
            .map(|(_, magnitude)| f64::from(*magnitude))
            .sum();
        let limit = if self.fast { SLOW_ROLL } else { FAST_ROLL };
        self.fast = increments >= limit * f64::from(per_revolution);
        self.fast
    }
}

/// Rotation that arrived before it was known what it should do.
struct Undecided {
    direction: PhysicalDirection,
    magnitude: i32,
    last_event: Instant,
}

impl WheelAccumulators {
    /// What an action with a scroll fallback does now, and the rotation it
    /// does it with: its own step while there is something to step, or the
    /// scrolling that stands in for it. `None` while that is not known yet; the
    /// rotation is then added to the next one.
    ///
    /// `target` is only consulted for such an action. Any other passes through.
    pub(super) fn settle(
        &mut self,
        rotation: WheelRotation,
        action: &Action,
        target: impl FnOnce(&Action) -> StepTarget,
        now: Instant,
    ) -> Option<(WheelRotation, Action)> {
        let held = self.undecided.take();
        let Some(scroll) = action.effect().scroll_fallback() else {
            return Some((rotation, action.clone()));
        };
        let held = held
            .filter(|held| {
                held.direction == rotation.direction
                    && now.saturating_duration_since(held.last_event) <= ACTION_DECAY
            })
            .map_or(0, |held| held.magnitude);
        let rotation = WheelRotation {
            magnitude: rotation.magnitude.saturating_add(held),
            ..rotation
        };
        match target(action) {
            StepTarget::Present => Some((rotation, action.clone())),
            StepTarget::Absent => Some((rotation, scroll.action())),
            StepTarget::Pending => {
                self.undecided = Some(Undecided {
                    direction: rotation.direction,
                    magnitude: rotation.magnitude,
                    last_event: now,
                });
                None
            }
        }
    }

    /// The action each step of `action` performs at the speed the wheel turns
    /// now. A playhead goes by single frames, and by longer steps in a fast
    /// roll, which keeps the app from falling behind a long run of frames.
    ///
    /// It has to see every rotation, also one too small to fire.
    pub(super) fn stride(
        &mut self,
        rotation: WheelRotation,
        action: &Action,
        resolution: WheelResolution,
        now: Instant,
    ) -> Action {
        let Effect::Playhead(step) = action.effect() else {
            self.roll = Roll::default();
            return action.clone();
        };
        let per_revolution = if resolution.diverted_res == 0 {
            USUAL_INCREMENTS
        } else {
            resolution.diverted_res
        };
        if self.roll.is_fast(rotation, per_revolution, now) {
            Action::CustomShortcut(step.long_key())
        } else {
            action.clone()
        }
    }

    pub(super) fn advance(
        &mut self,
        rotation: WheelRotation,
        action: &Action,
        scale: ScrollScale,
        now: Instant,
    ) -> WheelOutput {
        let direction = match rotation.direction {
            PhysicalDirection::Up => &mut self.up,
            PhysicalDirection::Down => &mut self.down,
        };
        direction.advance(action, rotation.magnitude, scale, now)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct WheelRotation {
    direction: PhysicalDirection,
    magnitude: i32,
}

impl WheelRotation {
    pub(super) fn from_increments(increments: i16) -> Option<Self> {
        let direction = match increments.cmp(&0) {
            std::cmp::Ordering::Greater => PhysicalDirection::Up,
            std::cmp::Ordering::Less => PhysicalDirection::Down,
            std::cmp::Ordering::Equal => return None,
        };
        Some(Self {
            direction,
            // Convert before `abs` so i16::MIN remains representable.
            magnitude: i32::from(increments).abs(),
        })
    }

    /// Steps of a slider on the Actions Ring, in the direction that makes a
    /// bound value larger. Each takes the rotation of one step of such a value.
    pub(super) fn slider_steps(self, sensitivity: ThumbwheelSensitivity) -> f64 {
        let steps = f64::from(self.magnitude) / f64::from(fine_threshold(sensitivity));
        match self.direction {
            PhysicalDirection::Up => steps,
            PhysicalDirection::Down => -steps,
        }
    }

    pub(super) const fn button(self) -> ButtonId {
        match self.direction {
            PhysicalDirection::Up => ButtonId::ThumbwheelScrollUp,
            PhysicalDirection::Down => ButtonId::ThumbwheelScrollDown,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PhysicalDirection {
    Up,
    Down,
}

#[derive(Default)]
struct WheelDirection {
    state: WheelState,
}

impl WheelDirection {
    fn advance(
        &mut self,
        action: &Action,
        magnitude: i32,
        scale: ScrollScale,
        now: Instant,
    ) -> WheelOutput {
        if matches!(action, Action::None) {
            self.state = WheelState::Idle;
            return WheelOutput::Idle;
        }
        if let Some(binding) = ScrollBinding::from_action(action) {
            return self.advance_scroll(binding, magnitude, scale, now);
        }
        self.advance_action(action, magnitude, scale.sensitivity, now)
    }

    fn advance_scroll(
        &mut self,
        binding: ScrollBinding,
        magnitude: i32,
        scale: ScrollScale,
        now: Instant,
    ) -> WheelOutput {
        let context = ScrollContext { binding, scale };
        let held = match &self.state {
            WheelState::Scroll {
                context: previous,
                held,
                last_event,
            } if *previous == context
                && now.saturating_duration_since(*last_event) <= ACTION_DECAY =>
            {
                *held
            }
            _ => 0,
        };
        let rolled = held.saturating_add(magnitude);
        self.state = WheelState::Scroll {
            context,
            held: rolled.min(SCROLL_DEAD_ZONE),
            last_event: now,
        };
        if rolled < SCROLL_DEAD_ZONE {
            return WheelOutput::Idle;
        }
        // The crossing report also releases what the dead zone held back, so
        // a real roll scrolls its full distance.
        let increments = if held < SCROLL_DEAD_ZONE {
            rolled
        } else {
            magnitude
        };
        let distance = f64::from(increments) * scale.per_increment();
        if distance == 0.0 {
            WheelOutput::Idle
        } else {
            binding.output(distance)
        }
    }

    /// Progress, decay, and cooldown all belong to the exact action and
    /// sensitivity that earned them.
    fn advance_action(
        &mut self,
        action: &Action,
        magnitude: i32,
        sensitivity: ThumbwheelSensitivity,
        now: Instant,
    ) -> WheelOutput {
        let next_binding = DiscreteBinding {
            action: action.clone(),
            sensitivity,
        };
        let threshold = action_threshold(action, sensitivity);
        let (output, progress) = if is_repeatable(action) {
            let (mut increments, last_event) = match std::mem::take(&mut self.state) {
                WheelState::Action {
                    binding,
                    progress:
                        DiscreteProgress::Repeatable {
                            increments,
                            last_event,
                        },
                } if binding == next_binding => (increments, last_event),
                _ => (0, now),
            };
            if now.saturating_duration_since(last_event) > ACTION_DECAY {
                increments = 0;
            }
            increments += magnitude;
            let repeats = (increments / threshold).min(MAX_REPEATS_PER_EVENT);
            increments %= threshold;
            let output = if repeats > 0 {
                WheelOutput::FireAction(repeats.cast_unsigned())
            } else {
                WheelOutput::Idle
            };
            (
                output,
                DiscreteProgress::Repeatable {
                    increments,
                    last_event: now,
                },
            )
        } else {
            let phase = match std::mem::take(&mut self.state) {
                WheelState::Action {
                    binding,
                    progress: DiscreteProgress::NonRepeatable(phase),
                } if binding == next_binding => phase,
                _ => NonRepeatablePhase::Accumulating {
                    increments: 0,
                    last_event: now,
                },
            };
            let (output, phase) = advance_non_repeatable(phase, magnitude, threshold, now);
            (output, DiscreteProgress::NonRepeatable(phase))
        };
        self.state = WheelState::Action {
            binding: next_binding,
            progress,
        };
        output
    }
}

fn advance_non_repeatable(
    phase: NonRepeatablePhase,
    magnitude: i32,
    threshold: i32,
    now: Instant,
) -> (WheelOutput, NonRepeatablePhase) {
    let phase = match phase {
        NonRepeatablePhase::CoolingDown { last_event } => {
            if now.saturating_duration_since(last_event) < ACTION_COOLDOWN {
                return (
                    WheelOutput::Idle,
                    NonRepeatablePhase::CoolingDown { last_event: now },
                );
            }
            NonRepeatablePhase::Accumulating {
                increments: 0,
                last_event,
            }
        }
        accumulating @ NonRepeatablePhase::Accumulating { .. } => accumulating,
    };

    let NonRepeatablePhase::Accumulating {
        increments,
        last_event,
    } = phase
    else {
        unreachable!("cooldown either holds or re-arms into accumulation");
    };

    let mut increments = if now.saturating_duration_since(last_event) > ACTION_DECAY {
        0
    } else {
        increments
    };
    increments += magnitude;
    if increments >= threshold {
        (
            WheelOutput::FireAction(1),
            NonRepeatablePhase::CoolingDown { last_event: now },
        )
    } else {
        (
            WheelOutput::Idle,
            NonRepeatablePhase::Accumulating {
                increments,
                last_event: now,
            },
        )
    }
}

fn is_repeatable(action: &Action) -> bool {
    matches!(
        action,
        Action::VolumeUp | Action::VolumeDown | Action::TabLeft | Action::TabRight
    ) || is_fine_step(action)
}

fn is_fine_step(action: &Action) -> bool {
    matches!(
        action.effect(),
        Effect::Value(_)
            | Effect::Caret(_)
            | Effect::ValueOrScroll(..)
            | Effect::Playhead(_)
            | Effect::Slider(_)
            | Effect::Zoom(_)
    )
}

/// A value is dialled in, a document zoomed, and a line of text or a clip's frames crossed, over
/// dozens of steps, so each takes half the rotation of any other action. At the default sensitivity
/// that is about one native ratchet of an MX Master 4.
fn action_threshold(action: &Action, sensitivity: ThumbwheelSensitivity) -> i32 {
    if is_fine_step(action) {
        fine_threshold(sensitivity)
    } else {
        sensitivity.action_threshold()
    }
}

fn fine_threshold(sensitivity: ThumbwheelSensitivity) -> i32 {
    (sensitivity.action_threshold() / 2).max(1)
}

#[derive(Default)]
enum WheelState {
    #[default]
    Idle,
    /// `held` counts the current roll up to [`SCROLL_DEAD_ZONE`].
    Scroll {
        context: ScrollContext,
        held: i32,
        last_event: Instant,
    },
    Action {
        binding: DiscreteBinding,
        progress: DiscreteProgress,
    },
}

enum DiscreteProgress {
    Repeatable {
        increments: i32,
        last_event: Instant,
    },
    NonRepeatable(NonRepeatablePhase),
}

enum NonRepeatablePhase {
    Accumulating {
        increments: i32,
        last_event: Instant,
    },
    CoolingDown {
        last_event: Instant,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ScrollContext {
    binding: ScrollBinding,
    scale: ScrollScale,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DiscreteBinding {
    action: Action,
    sensitivity: ThumbwheelSensitivity,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScrollBinding {
    Up,
    Down,
    Right,
    Left,
}

impl ScrollBinding {
    fn from_action(action: &Action) -> Option<Self> {
        match action {
            Action::ScrollUp => Some(Self::Up),
            Action::ScrollDown => Some(Self::Down),
            Action::HorizontalScrollRight => Some(Self::Right),
            Action::HorizontalScrollLeft => Some(Self::Left),
            _ => None,
        }
    }

    fn output(self, distance: f64) -> WheelOutput {
        let delta = match self {
            Self::Up => ScrollDelta::wheel_ticks(0.0, distance),
            Self::Down => ScrollDelta::wheel_ticks(0.0, -distance),
            Self::Right => ScrollDelta::wheel_ticks(distance, 0.0),
            Self::Left => ScrollDelta::wheel_ticks(-distance, 0.0),
        };
        WheelOutput::Scroll(delta)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum WheelOutput {
    Idle,
    Scroll(ScrollDelta),
    /// How many times to fire the bound action.
    FireAction(u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ScrollScale {
    resolution: WheelResolution,
    sensitivity: ThumbwheelSensitivity,
}

impl ScrollScale {
    pub(super) const fn new(
        resolution: WheelResolution,
        sensitivity: ThumbwheelSensitivity,
    ) -> Self {
        Self {
            resolution,
            sensitivity,
        }
    }

    /// In native scroll ticks.
    fn per_increment(self) -> f64 {
        self.resolution.native_per_increment() * self.sensitivity.scroll_multiplier()
    }
}

#[cfg(test)]
mod tests;
