use std::sync::Arc;
use std::sync::mpsc::channel;

use openlogi_core::binding::{
    Action, ActionRingConfig, ActionRingEntry, ActionRingFolder, ActionRingItem, ActionRingLayout,
    ActionRingSize, ActionRingSlot, PhotoshopAdjustment, RingAction,
};
use openlogi_core::config::ConfigKey;
use openlogi_ipc::{ActionRingInvocation, ActionRingValue};

use super::super::{ActionRingChoice, ActionRingSessionSpec, SESSION_LIFETIME, Sliders};
use super::*;

const EXPOSURE: RingSlider = RingSlider::Photoshop(PhotoshopAdjustment::Exposure);

fn ticket(number: u64) -> SliderTicket {
    SliderTicket::new(number).expect("tests count from 1")
}

fn hovered(number: u64) -> SliderInput {
    SliderInput::Hovered {
        ticket: ticket(number),
        slider: EXPOSURE,
    }
}

fn turned(number: u64, steps: f64, at: Instant) -> SliderInput {
    SliderInput::Turned {
        ticket: ticket(number),
        steps,
        at,
    }
}

fn steps(roll: &mut SliderRoll) -> Option<i32> {
    roll.next().map(|task| task.steps)
}

/// A roll on slider 1, whose value has been read.
fn rolling(now: Instant) -> SliderRoll {
    let mut roll = SliderRoll::default();
    roll.take_in(hovered(1), now);
    assert_eq!(steps(&mut roll), Some(0), "the value is read first");
    roll
}

#[test]
fn a_hovered_slider_is_read_once_before_it_is_turned() {
    assert_eq!(steps(&mut rolling(Instant::now())), None);
}

#[test]
fn parts_of_a_step_add_up_while_the_wheel_rolls() {
    let now = Instant::now();
    let mut roll = rolling(now);
    roll.take_in(turned(1, 0.75, now), now);
    assert_eq!(steps(&mut roll), None);
    roll.take_in(turned(1, 0.75, now), now);
    assert_eq!(steps(&mut roll), Some(1));
    roll.take_in(turned(1, 0.5, now), now);
    assert_eq!(steps(&mut roll), Some(1), "half a step was left over");
}

#[test]
fn a_rest_or_a_reversal_forgets_part_of_a_step() {
    let now = Instant::now();
    let later = now + ROLL_GAP * 2;
    let mut roll = rolling(now);
    roll.take_in(turned(1, 0.75, now), now);
    roll.take_in(turned(1, 0.75, later), later);
    assert_eq!(steps(&mut roll), None);
    roll.take_in(turned(1, -1.0, later), later);
    assert_eq!(steps(&mut roll), Some(-1));
}

#[test]
fn a_fast_roll_goes_further_than_as_many_slow_steps() {
    let start = Instant::now();
    let total = |gap: Duration| {
        let mut roll = rolling(start);
        (0..8)
            .filter_map(|step| {
                let at = start + gap * step;
                roll.take_in(turned(1, 1.0, at), at);
                steps(&mut roll)
            })
            .sum::<i32>()
    };
    assert_eq!(total(Duration::from_millis(50)), 8);
    assert!(total(Duration::from_millis(5)) > 16);
}

#[test]
fn rotation_of_another_stay_or_from_long_ago_is_dropped() {
    let now = Instant::now();
    let mut roll = SliderRoll::default();
    roll.take_in(turned(1, 3.0, now), now);
    assert_eq!(steps(&mut roll), None, "no slider is hovered");
    roll.take_in(hovered(2), now);
    roll.next();
    roll.take_in(turned(1, 3.0, now), now);
    roll.take_in(turned(2, 3.0, now), now + TURN_LIFETIME * 2);
    assert_eq!(steps(&mut roll), None);
}

/// A manager whose worker only works when the test lets it, and what it did.
struct Ring {
    manager: Arc<ActionRingManager>,
    inputs: Receiver<SliderInput>,
    worker: Worker,
    turns: Vec<Turn>,
}

impl Ring {
    fn new() -> Self {
        let (sender, inputs) = channel();
        Self {
            manager: Arc::new(ActionRingManager {
                sliders: Some(Sliders {
                    inputs: sender,
                    available: |_| true,
                }),
                ..ActionRingManager::default()
            }),
            inputs,
            worker: Worker::default(),
            turns: Vec::new(),
        }
    }

    fn open(&self) -> ActionRingInvocation {
        self.manager.begin(ActionRingSessionSpec {
            device_key: ConfigKey::legacy_model("mouse-a"),
            haptic_route: None,
            layout: layout(),
            language: None,
            size: ActionRingSize::default(),
        })
    }

    /// Open the ring and bring the pointer to the slider at its top.
    fn hover_slider(&mut self, reading: Option<&str>) -> ActionRingInvocation {
        let opened = self.open();
        self.manager
            .hover(opened.session_id, ActionRingSlot::Top)
            .expect("the slot has a slider");
        self.work(reading);
        opened
    }

    /// Let the worker take in what was sent so far, and read `reading`.
    fn work(&mut self, reading: Option<&str>) {
        let turns = &mut self.turns;
        self.worker
            .work(&self.manager, self.inputs.try_iter(), |turn| {
                turns.push(turn);
                reading.map(|text| SliderReading {
                    text: text.to_owned(),
                    level: 60,
                })
            });
    }

    fn value(&self) -> Option<ActionRingValue> {
        self.manager
            .subscribe()
            .borrow()
            .invocation
            .as_ref()
            .and_then(|invocation| invocation.value.clone())
    }
}

/// A slider at the top, and another in the folder on the right.
fn layout() -> ActionRingLayout {
    let slider = |adjustment| {
        ActionRingEntry::new(
            RingAction::try_from(Action::AdjustPhotoshop(adjustment))
                .expect("a slider may be on the ring"),
        )
    };
    let mut layout = ActionRingConfig::default().default;
    layout.slots.insert(
        ActionRingSlot::Top,
        ActionRingItem::Action(slider(PhotoshopAdjustment::Exposure)),
    );
    let mut folder = ActionRingFolder::default();
    folder
        .slots
        .insert(ActionRingSlot::Left, slider(PhotoshopAdjustment::Contrast));
    layout
        .slots
        .insert(ActionRingSlot::Right, ActionRingItem::Folder(folder));
    layout
}

#[test]
fn the_wheel_keeps_its_meaning_where_there_is_no_slider() {
    let ring = Ring::new();
    assert!(!ring.manager.turn_slider(1.0), "no ring");
    let opened = ring.open();
    assert!(!ring.manager.turn_slider(1.0), "nothing hovered");
    ring.manager
        .hover(opened.session_id, ActionRingSlot::Bottom)
        .expect("the slot has an action");
    assert!(!ring.manager.turn_slider(1.0), "an ordinary action");
}

#[test]
fn the_wheel_keeps_its_meaning_where_the_system_has_no_such_slider() {
    let (inputs, _worker) = channel();
    let manager = ActionRingManager {
        sliders: Some(Sliders {
            inputs,
            available: |_| false,
        }),
        ..ActionRingManager::default()
    };
    let ring = Ring {
        manager: Arc::new(manager),
        ..Ring::new()
    };
    let opened = ring.open();
    ring.manager
        .hover(opened.session_id, ActionRingSlot::Top)
        .expect("the slot has a slider");
    assert!(!ring.manager.turn_slider(1.0));
}

#[test]
fn a_hovered_slider_shows_its_value_and_takes_the_wheel() {
    let mut ring = Ring::new();
    let opened = ring.hover_slider(Some("0.00"));
    let value = ring.value().expect("the value was read");
    assert_eq!((value.text.as_str(), value.level), ("0.00", 60));
    assert_eq!(value.position.slot, ActionRingSlot::Top);

    for text in ["+0.05", "+0.10"] {
        assert!(ring.manager.turn_slider(1.0));
        ring.work(Some(text));
        assert_eq!(ring.value().expect("still hovered").text, text);
    }
    assert!(ring.manager.turn_slider(1.0));
    ring.manager
        .unhover(opened.session_id)
        .expect("the ring is open");
    assert!(!ring.manager.turn_slider(1.0));
    ring.work(Some("+0.15"));
    assert_eq!(ring.value(), None, "the pointer has left the slider");
    assert_eq!(
        ring.turns.iter().map(|turn| turn.steps).collect::<Vec<_>>(),
        [0, 1, 1],
        "rotation for a slider left since is not applied"
    );
}

#[test]
fn a_slider_with_nothing_to_change_says_so() {
    let mut ring = Ring::new();
    ring.hover_slider(None);
    assert_eq!(ring.value().expect("a dash").text, "–");
    assert!(
        ring.manager.turn_slider(1.0),
        "the wheel must not scroll behind the ring"
    );
}

#[test]
fn a_slider_in_a_folder_turns_too() {
    let mut ring = Ring::new();
    let opened = ring.open();
    let Ok(ActionRingChoice::Moved(folder)) = ring
        .manager
        .activate(opened.session_id, ActionRingSlot::Right)
    else {
        panic!("the slot holds a folder");
    };
    ring.manager
        .hover(folder.session_id, ActionRingSlot::Left)
        .expect("the folder has a slider there");
    ring.work(Some("+7"));
    assert_eq!(
        ring.turns[0].slider,
        RingSlider::Photoshop(PhotoshopAdjustment::Contrast)
    );
    let position = ring.value().expect("the value was read").position;
    assert_eq!(position.folder, Some(ActionRingSlot::Right));
    assert_eq!(position.slot, ActionRingSlot::Left);
}

#[tokio::test(start_paused = true)]
async fn turning_a_slider_keeps_the_ring_open() {
    let mut ring = Ring::new();
    ring.hover_slider(Some("0.00"));
    for _ in 0..3 {
        tokio::time::advance(SESSION_LIFETIME / 2).await;
        assert!(ring.manager.turn_slider(1.0));
        ring.work(Some("+0.05"));
    }
    assert!(ring.manager.is_showing());
    tokio::time::advance(SESSION_LIFETIME + Duration::from_secs(1)).await;
    assert!(!ring.manager.is_showing());
    assert!(!ring.manager.turn_slider(1.0), "the wheel is free again");
}

#[test]
fn a_muted_program_shows_no_volume() {
    let reading = |muted| SliderReading::from(openlogi_inject::AppVolume { percent: 40, muted });
    assert_eq!(
        (reading(false).text.as_str(), reading(false).level),
        ("40%", 40)
    );
    assert_eq!(
        (reading(true).text.as_str(), reading(true).level),
        ("0%", 0)
    );
}
