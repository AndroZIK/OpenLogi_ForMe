//! Turning the sliders of an open ring.
//!
//! The wheel's rotation comes from the input hook and from HID++ capture, which
//! both must go on at once, while an application can take long to apply a value.
//! So one thread gathers the rotation that arrives in the meantime and applies it in
//! one go.

use std::num::NonZeroU64;
use std::sync::Weak;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use openlogi_core::binding::RingSlider;
use openlogi_inject::{AppVolume, PhotoshopSliders, SliderTurn, step_ring_program_volume};
use tracing::debug;

use super::ActionRingManager;

/// What a slider shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SliderReading {
    pub(super) text: String,
    /// From 0 to 100.
    pub(super) level: u8,
}

impl From<AppVolume> for SliderReading {
    fn from(volume: AppVolume) -> Self {
        // A muted program is not heard, whatever its volume will be later.
        let level = if volume.muted { 0 } else { volume.percent };
        Self {
            text: format!("{level}%"),
            level,
        }
    }
}

/// What the wheel did to a slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Turn {
    slider: RingSlider,
    /// Positive for more, and 0 to only read the value.
    steps: i32,
    /// The pointer has stayed on the slider since it was last turned.
    continues: bool,
}

/// Whether this system lets other programs turn that value.
pub(super) const fn available(slider: RingSlider) -> bool {
    match slider {
        RingSlider::Photoshop(_) => PhotoshopSliders::AVAILABLE,
        RingSlider::ActiveAppVolume => AppVolume::AVAILABLE,
    }
}

/// Everything the sliders turn, on the thread that turns it.
struct Values {
    photoshop: PhotoshopSliders,
}

impl Values {
    fn new() -> Self {
        Self {
            photoshop: PhotoshopSliders::new(),
        }
    }

    /// May wait for the application. `None` when there is no such value now.
    fn turn(&mut self, turn: Turn) -> Option<SliderReading> {
        match turn.slider {
            RingSlider::Photoshop(adjustment) => {
                let scale = adjustment.scale();
                let value = self.photoshop.turn(SliderTurn {
                    adjustment,
                    steps: turn.steps,
                    continues: turn.continues,
                })?;
                Some(SliderReading {
                    text: scale.text(value),
                    level: scale.level(value),
                })
            }
            RingSlider::ActiveAppVolume => {
                step_ring_program_volume(turn.steps).map(SliderReading::from)
            }
        }
    }
}

/// Names one stay of the pointer on a slider.
pub(super) type SliderTicket = NonZeroU64;

#[derive(Clone, Copy)]
pub(super) enum SliderInput {
    /// The pointer came to a slider, whose value is to be shown.
    Hovered {
        ticket: SliderTicket,
        slider: RingSlider,
    },
    /// The wheel turned on it.
    Turned {
        ticket: SliderTicket,
        /// Positive for a larger value.
        steps: f64,
        at: Instant,
    },
}

/// Rotation that arrives this long after the last one starts a new roll, which a
/// stray increment or two of the previous one do not count towards.
const ROLL_GAP: Duration = Duration::from_millis(300);

/// How far back a roll's speed is measured.
const SPEED_WINDOW: Duration = Duration::from_millis(100);

/// Steps within [`SPEED_WINDOW`] from which a roll is fast: a hand that dials in
/// a value stays well below it.
const FAST_STEPS: f64 = 4.0;

/// How much further each step of a fast roll goes, so that a whole range of 200
/// does not take 200 steps.
const FAST_FACTOR: f64 = 4.0;

/// Rotation that waited longer, behind an application that did not answer, would
/// change the value long after the hand has stopped.
const TURN_LIFETIME: Duration = Duration::from_secs(2);

/// What the thread does next for the slider under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Task {
    ticket: SliderTicket,
    slider: RingSlider,
    /// 0 only reads the value.
    steps: i32,
}

/// Gathers input into whole steps of the slider hovered last.
#[derive(Default)]
struct SliderRoll {
    slider: Option<(SliderTicket, RingSlider)>,
    /// The value of this slider has not been read yet.
    unread: bool,
    steps: f64,
    last: Option<Instant>,
    recent: Vec<(Instant, f64)>,
}

impl SliderRoll {
    fn take_in(&mut self, input: SliderInput, now: Instant) {
        match input {
            SliderInput::Hovered { ticket, slider } => {
                *self = Self {
                    slider: Some((ticket, slider)),
                    unread: true,
                    ..Self::default()
                };
            }
            SliderInput::Turned { ticket, steps, at } => {
                let current = self.slider.is_some_and(|(hovered, _)| hovered == ticket);
                if current && now.saturating_duration_since(at) <= TURN_LIFETIME {
                    self.turn(steps, at);
                }
            }
        }
    }

    fn turn(&mut self, steps: f64, at: Instant) {
        let rested = self
            .last
            .is_some_and(|last| at.saturating_duration_since(last) > ROLL_GAP);
        if rested || self.steps * steps < 0.0 {
            self.steps = 0.0;
            self.recent.clear();
        }
        self.last = Some(at);
        self.recent
            .retain(|(then, _)| at.saturating_duration_since(*then) < SPEED_WINDOW);
        self.recent.push((at, steps));
        let speed = self.recent.iter().map(|(_, steps)| steps).sum::<f64>();
        let factor = if speed.abs() >= FAST_STEPS {
            FAST_FACTOR
        } else {
            1.0
        };
        self.steps += steps * factor;
    }

    /// The whole steps gathered so far. What is left of one stays for later.
    fn next(&mut self) -> Option<Task> {
        let (ticket, slider) = self.slider?;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a few seconds of rotation are far from i32's ends, where the cast saturates"
        )]
        let steps = self.steps.trunc() as i32;
        if steps == 0 && !self.unread {
            return None;
        }
        self.steps -= f64::from(steps);
        self.unread = false;
        Some(Task {
            ticket,
            slider,
            steps,
        })
    }
}

pub(super) fn spawn(
    ring: Weak<ActionRingManager>,
    inputs: Receiver<SliderInput>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("ring-sliders".into())
        .spawn(move || {
            let mut values = Values::new();
            let mut worker = Worker::default();
            while let Ok(input) = inputs.recv() {
                let arrived = std::iter::once(input).chain(inputs.try_iter());
                let Some(ring) = ring.upgrade() else {
                    return;
                };
                worker.work(&ring, arrived, |turn| values.turn(turn));
            }
        })
        .map(drop)
}

#[derive(Default)]
struct Worker {
    roll: SliderRoll,
    /// The stay whose slider was turned last.
    turned: Option<SliderTicket>,
}

impl Worker {
    fn work(
        &mut self,
        ring: &ActionRingManager,
        inputs: impl Iterator<Item = SliderInput>,
        apply: impl FnOnce(Turn) -> Option<SliderReading>,
    ) {
        let now = Instant::now();
        for input in inputs {
            self.roll.take_in(input, now);
        }
        let Some(task) = self.roll.next() else {
            return;
        };
        // Also finds out that a ring whose overlay is gone has expired.
        if !ring.keep_slider_open(task.ticket) {
            return;
        }
        let reading = apply(Turn {
            slider: task.slider,
            steps: task.steps,
            continues: self.turned == Some(task.ticket),
        });
        if reading.is_none() {
            debug!(slider = ?task.slider, "nothing this slider can change");
        } else if task.steps != 0 {
            self.turned = Some(task.ticket);
        }
        ring.show_slider_value(task.ticket, reading);
    }
}

#[cfg(test)]
mod tests;
