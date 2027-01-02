use super::*;

/// The resolutions traced off an MX Master 4 over Bolt: 20 ratchets per
/// revolution natively, 120 increments per revolution diverted.
const TRACED: WheelResolution = WheelResolution {
    native_res: 20,
    diverted_res: 120,
};
const UNSCALED: WheelResolution = WheelResolution {
    native_res: 1,
    diverted_res: 1,
};

fn unscaled(sensitivity: ThumbwheelSensitivity) -> ScrollScale {
    ScrollScale::new(UNSCALED, sensitivity)
}

fn scroll_delta(output: WheelOutput) -> ScrollDelta {
    let WheelOutput::Scroll(delta) = output else {
        panic!("expected fractional scroll output");
    };
    delta
}

fn rolling(action: &Action, scale: ScrollScale, now: Instant) -> WheelDirection {
    let mut direction = WheelDirection::default();
    direction.advance(action, SCROLL_DEAD_ZONE, scale, now);
    direction
}

fn assert_distance(actual: f64, expected: f64) {
    const EPSILON: f64 = 1.0e-12;
    assert!(
        (actual - expected).abs() < EPSILON,
        "{actual} != {expected}"
    );
}

#[test]
fn multiplier_is_unity_at_default_sensitivity() {
    assert!((unscaled(ThumbwheelSensitivity::DEFAULT).per_increment() - 1.0).abs() < f64::EPSILON);
    assert!(unscaled(ThumbwheelSensitivity::from_rounded(28.0)).per_increment() > 1.9);
    assert!(unscaled(ThumbwheelSensitivity::MIN).per_increment() < 0.1);
}

#[test]
fn action_threshold_drops_with_sensitivity_and_floors_at_one() {
    assert_eq!(
        ThumbwheelSensitivity::DEFAULT.action_threshold(),
        i32::from(ThumbwheelSensitivity::DEFAULT)
    );
    assert!(
        ThumbwheelSensitivity::MIN.action_threshold()
            > ThumbwheelSensitivity::DEFAULT.action_threshold(),
        "low sensitivity needs more increments"
    );
    assert_eq!(
        ThumbwheelSensitivity::MAX.action_threshold(),
        1,
        "high sensitivity floors at one"
    );
}

#[test]
fn an_unreported_resolution_leaves_increments_unscaled() {
    let scale = ScrollScale::new(WheelResolution::UNKNOWN, ThumbwheelSensitivity::DEFAULT);
    assert!((scale.per_increment() - 1.0).abs() < f64::EPSILON);
}

#[test]
fn rotation_separates_direction_and_positive_magnitude() {
    let up = WheelRotation::from_increments(3).expect("non-zero rotation");
    assert_eq!(up.button(), ButtonId::ThumbwheelScrollUp);
    assert_eq!(up.magnitude, 3);

    let down = WheelRotation::from_increments(-3).expect("non-zero rotation");
    assert_eq!(down.button(), ButtonId::ThumbwheelScrollDown);
    assert_eq!(down.magnitude, 3);
    assert_eq!(WheelRotation::from_increments(0), None);
}

#[test]
fn a_revolution_scrolls_its_native_amount_however_finely_the_wheel_reports() {
    let scale = ScrollScale::new(TRACED, ThumbwheelSensitivity::DEFAULT);
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let mut distance = 0.0;
    for _ in 0..120 {
        if let WheelOutput::Scroll(delta) =
            direction.advance(&Action::HorizontalScrollRight, 1, scale, now)
        {
            distance += delta.x();
        }
    }
    assert_distance(distance, 20.0);
}

#[test]
fn sensitivity_multiplies_the_native_amount() {
    let scale = ScrollScale::new(TRACED, ThumbwheelSensitivity::from_rounded(28.0));
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let mut distance = 0.0;
    for _ in 0..120 {
        if let WheelOutput::Scroll(delta) =
            direction.advance(&Action::HorizontalScrollRight, 1, scale, now)
        {
            distance += delta.x();
        }
    }
    assert_distance(distance, 40.0);
}

#[test]
fn sub_tick_distance_is_emitted_without_integer_accumulation() {
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::from_rounded(7.0));
    let output = rolling(&Action::HorizontalScrollRight, scale, now).advance(
        &Action::HorizontalScrollRight,
        1,
        scale,
        now,
    );
    assert_eq!(
        output,
        WheelOutput::Scroll(ScrollDelta::wheel_ticks(0.5, 0.0))
    );
}

#[test]
fn all_scroll_bindings_emit_on_their_configured_axis_and_sign() {
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    for (action, expected) in [
        (Action::ScrollUp, ScrollDelta::wheel_ticks(0.0, 1.0)),
        (Action::ScrollDown, ScrollDelta::wheel_ticks(0.0, -1.0)),
        (
            Action::HorizontalScrollRight,
            ScrollDelta::wheel_ticks(1.0, 0.0),
        ),
        (
            Action::HorizontalScrollLeft,
            ScrollDelta::wheel_ticks(-1.0, 0.0),
        ),
    ] {
        assert_eq!(
            rolling(&action, scale, now).advance(&action, 1, scale, now),
            WheelOutput::Scroll(expected)
        );
    }
}

#[test]
fn scroll_scale_changes_apply_only_to_the_current_delta() {
    let now = Instant::now();
    let traced = ScrollScale::new(TRACED, ThumbwheelSensitivity::DEFAULT);
    let mut direction = rolling(&Action::HorizontalScrollRight, traced, now);

    assert_distance(
        scroll_delta(direction.advance(&Action::HorizontalScrollRight, 1, traced, now)).x(),
        1.0 / 6.0,
    );
    assert_eq!(
        direction.advance(
            &Action::HorizontalScrollRight,
            SCROLL_DEAD_ZONE,
            unscaled(ThumbwheelSensitivity::DEFAULT),
            now,
        ),
        WheelOutput::Scroll(ScrollDelta::wheel_ticks(f64::from(SCROLL_DEAD_ZONE), 0.0)),
        "the new resolution must not combine with hidden old-scale progress"
    );
}

#[test]
fn physical_directions_accumulate_independently() {
    let mut wheel = WheelAccumulators::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();
    let up = WheelRotation::from_increments(1).expect("non-zero rotation");
    let down = WheelRotation::from_increments(-1).expect("non-zero rotation");

    assert_eq!(
        wheel.advance(up, &Action::VolumeUp, scale, now),
        WheelOutput::Idle
    );
    assert_eq!(
        wheel.advance(down, &Action::VolumeDown, scale, now),
        WheelOutput::Idle
    );
    assert_eq!(
        wheel.advance(
            WheelRotation {
                magnitude: threshold - 1,
                ..up
            },
            &Action::VolumeUp,
            scale,
            now,
        ),
        WheelOutput::FireAction(1)
    );
    assert_eq!(
        wheel.advance(
            WheelRotation {
                magnitude: threshold - 1,
                ..down
            },
            &Action::VolumeDown,
            scale,
            now,
        ),
        WheelOutput::FireAction(1)
    );
}

#[test]
fn custom_action_fires_on_threshold_then_respects_its_cooldown() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();

    assert_eq!(
        direction.advance(&Action::NextTab, threshold, scale, now),
        WheelOutput::FireAction(1)
    );
    assert_eq!(
        direction.advance(&Action::NextTab, threshold, scale, now),
        WheelOutput::Idle
    );
    assert_eq!(
        direction.advance(&Action::NextTab, threshold, scale, now + ACTION_COOLDOWN),
        WheelOutput::FireAction(1),
        "the same action may fire again at the cooldown boundary"
    );
}

/// Regression for one-flick-once; counter-proof:
/// [`continuous_spin_counter_proof_fire_based_cooldown_refires`].
#[test]
fn a_continuous_spin_fires_a_custom_action_once_until_the_wheel_pauses() {
    let mut direction = WheelDirection::default();
    let start = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::MAX);
    let report_gap = Duration::from_millis(20);

    assert_eq!(
        direction.advance(&Action::NextTab, 1, scale, start),
        WheelOutput::FireAction(1)
    );
    let spin_end = start + report_gap * 30;
    let refires = (1..=30)
        .filter(|&i| {
            direction.advance(&Action::NextTab, 1, scale, start + report_gap * i)
                != WheelOutput::Idle
        })
        .count();
    assert_eq!(
        refires, 0,
        "a spin longer than the cooldown must not refire"
    );
    assert_eq!(
        direction.advance(&Action::NextTab, 1, scale, spin_end + ACTION_COOLDOWN),
        WheelOutput::FireAction(1),
        "a pause as long as the cooldown re-arms the action"
    );
}

/// Reverted line (pre-53b89318): `last_fired.is_some_and(|t| now - t < ACTION_COOLDOWN)`.
/// Twenty-ms reports across 600 ms cross that fire-based window at 200 ms, so a
/// threshold-1 binding refires mid-spin.
#[test]
fn continuous_spin_counter_proof_fire_based_cooldown_refires() {
    let start = Instant::now();
    let report_gap = Duration::from_millis(20);
    let threshold = 1_i32;
    let mut increments = 0_i32;
    let mut last_fired: Option<Instant> = None;
    let mut refires = 0_u32;

    for i in 0..=30 {
        let now = start + report_gap * i;
        let cooling_down =
            last_fired.is_some_and(|time| now.saturating_duration_since(time) < ACTION_COOLDOWN);
        if cooling_down {
            continue;
        }
        increments += 1;
        if increments >= threshold {
            increments = 0;
            last_fired = Some(now);
            refires += 1;
        }
    }
    assert!(
        refires >= 2,
        "fire-based cooldown must refire during a continuous spin"
    );
}

#[test]
fn discrete_cooldown_ignores_increments_until_pause() {
    let mut direction = WheelDirection::default();
    let start = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();
    let report_gap = Duration::from_millis(20);

    assert_eq!(
        direction.advance(&Action::NextTab, threshold, scale, start),
        WheelOutput::FireAction(1)
    );
    let subthreshold = threshold - 1;
    assert!(
        (1..=15).all(|i| {
            direction.advance(
                &Action::NextTab,
                subthreshold,
                scale,
                start + report_gap * i,
            ) == WheelOutput::Idle
        }),
        "cooling-down must not accumulate increments toward another fire"
    );
    assert_eq!(
        direction.advance(
            &Action::NextTab,
            threshold,
            scale,
            start + report_gap * 15 + ACTION_COOLDOWN,
        ),
        WheelOutput::FireAction(1)
    );
}

#[test]
fn a_flick_after_a_pause_accumulates_to_the_threshold_again() {
    let mut direction = WheelDirection::default();
    let start = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();
    let report_gap = Duration::from_millis(20);

    assert_eq!(
        direction.advance(&Action::NextTab, threshold, scale, start),
        WheelOutput::FireAction(1)
    );
    let flick = start + Duration::from_secs(1);
    let fires = (0..threshold.cast_unsigned())
        .filter(|&i| {
            direction.advance(&Action::NextTab, 1, scale, flick + report_gap * i)
                != WheelOutput::Idle
        })
        .count();
    assert_eq!(
        fires, 1,
        "a second flick of one increment per report must fire once"
    );
}

#[test]
fn custom_binding_changes_discard_progress_and_cooldown() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();

    assert_eq!(
        direction.advance(&Action::NextTab, threshold - 1, scale, now),
        WheelOutput::Idle
    );
    assert_eq!(
        direction.advance(&Action::PrevTab, 1, scale, now),
        WheelOutput::Idle,
        "the new action must not inherit the previous action's progress"
    );
    assert_eq!(
        direction.advance(&Action::PrevTab, threshold - 1, scale, now),
        WheelOutput::FireAction(1)
    );
    assert_eq!(
        direction.advance(&Action::NextTab, threshold, scale, now),
        WheelOutput::FireAction(1),
        "the new binding must not inherit another action's cooldown"
    );
}

#[test]
fn sensitivity_changes_discard_progress_and_cooldown() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let default = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();

    assert_eq!(
        direction.advance(&Action::NextTab, threshold - 1, default, now),
        WheelOutput::Idle
    );
    assert_eq!(
        direction.advance(
            &Action::NextTab,
            1,
            unscaled(ThumbwheelSensitivity::MIN),
            now,
        ),
        WheelOutput::Idle,
        "a new threshold must not inherit progress earned under the old one"
    );

    assert_eq!(
        direction.advance(
            &Action::NextTab,
            ThumbwheelSensitivity::MIN.action_threshold(),
            unscaled(ThumbwheelSensitivity::MIN),
            now,
        ),
        WheelOutput::FireAction(1)
    );
    assert_eq!(
        direction.advance(
            &Action::NextTab,
            ThumbwheelSensitivity::MAX.action_threshold(),
            unscaled(ThumbwheelSensitivity::MAX),
            now,
        ),
        WheelOutput::FireAction(1),
        "a sensitivity change must not inherit the old threshold's cooldown"
    );
}

#[test]
fn a_repeatable_action_fires_once_per_threshold_crossed_in_one_swipe() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();

    assert_eq!(
        direction.advance(&Action::VolumeUp, threshold * 3, scale, now),
        WheelOutput::FireAction(3),
        "a swipe spanning three thresholds at once must fire three times"
    );
    assert_eq!(
        direction.advance(&Action::VolumeUp, threshold, scale, now),
        WheelOutput::FireAction(1),
        "a repeatable action must not be cooldown-gated like an ordinary one"
    );
}

#[test]
fn a_single_event_never_fires_more_than_the_repeat_cap() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::MAX);
    assert_eq!(ThumbwheelSensitivity::MAX.action_threshold(), 1);

    assert_eq!(
        direction.advance(&Action::VolumeUp, i32::from(i16::MAX), scale, now),
        WheelOutput::FireAction(MAX_REPEATS_PER_EVENT.cast_unsigned())
    );
}

#[test]
fn a_capped_event_discards_its_excess_distance_instead_of_carrying_it_over() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::MAX);
    assert_eq!(ThumbwheelSensitivity::MAX.action_threshold(), 1);

    assert_eq!(
        direction.advance(&Action::VolumeUp, i32::from(i16::MAX), scale, now),
        WheelOutput::FireAction(MAX_REPEATS_PER_EVENT.cast_unsigned())
    );
    assert_eq!(
        direction.advance(&Action::VolumeUp, 1, scale, now),
        WheelOutput::FireAction(1),
        "one more small nudge must fire once, not re-trigger another capped burst \
         from the previous report's leftover distance"
    );
}

#[test]
fn repeatable_action_progress_below_threshold_carries_over() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();

    assert_eq!(
        direction.advance(&Action::VolumeUp, threshold - 1, scale, now),
        WheelOutput::Idle
    );
    assert_eq!(
        direction.advance(&Action::VolumeUp, 1, scale, now),
        WheelOutput::FireAction(1),
        "the carried-over increment plus one more must cross the threshold"
    );
}

#[test]
fn changing_modes_discards_discrete_progress() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();

    assert_eq!(
        direction.advance(&Action::VolumeUp, threshold - 1, scale, now),
        WheelOutput::Idle
    );
    assert_eq!(
        direction.advance(&Action::HorizontalScrollRight, SCROLL_DEAD_ZONE, scale, now),
        WheelOutput::Scroll(ScrollDelta::wheel_ticks(f64::from(SCROLL_DEAD_ZONE), 0.0))
    );
    assert_eq!(
        direction.advance(&Action::VolumeUp, 1, scale, now),
        WheelOutput::Idle,
        "returning to an action must not recover progress from before scrolling"
    );
}

#[test]
fn none_suppresses_input_and_clears_retained_progress() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();

    assert_eq!(
        direction.advance(&Action::VolumeUp, threshold - 1, scale, now),
        WheelOutput::Idle
    );
    assert_eq!(
        direction.advance(&Action::None, 1, scale, now),
        WheelOutput::Idle
    );
    assert_eq!(
        direction.advance(&Action::VolumeUp, 1, scale, now),
        WheelOutput::Idle
    );
}

#[test]
fn stale_custom_progress_decays() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let threshold = ThumbwheelSensitivity::DEFAULT.action_threshold();

    assert_eq!(
        direction.advance(&Action::VolumeUp, threshold - 1, scale, now),
        WheelOutput::Idle
    );
    let after_decay = now + ACTION_DECAY + Duration::from_millis(1);
    assert_eq!(
        direction.advance(&Action::VolumeUp, 1, scale, after_decay),
        WheelOutput::Idle,
        "the stale partial action must have been discarded"
    );
    assert_eq!(
        direction.advance(&Action::VolumeUp, threshold - 1, scale, after_decay),
        WheelOutput::FireAction(1)
    );
}

#[test]
fn a_touch_below_the_dead_zone_does_not_scroll() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let later = now + ACTION_DECAY + Duration::from_millis(1);

    for (magnitude, at) in [(SCROLL_DEAD_ZONE - 1, now), (SCROLL_DEAD_ZONE - 1, later)] {
        assert_eq!(
            direction.advance(&Action::HorizontalScrollRight, magnitude, scale, at),
            WheelOutput::Idle,
            "touches separated by a pause must not add up to a scroll"
        );
    }
}

#[test]
fn a_touch_after_a_finished_roll_does_not_scroll() {
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);
    let mut direction = rolling(&Action::HorizontalScrollRight, scale, now);
    let later = now + ACTION_DECAY + Duration::from_millis(1);

    assert_eq!(
        direction.advance(&Action::HorizontalScrollRight, 1, scale, later),
        WheelOutput::Idle,
        "a pause must end the roll, so the next touch meets the dead zone again"
    );
}

#[test]
fn a_roll_crossing_the_dead_zone_scrolls_its_full_distance() {
    let mut direction = WheelDirection::default();
    let now = Instant::now();
    let scale = unscaled(ThumbwheelSensitivity::DEFAULT);

    for _ in 1..SCROLL_DEAD_ZONE {
        assert_eq!(
            direction.advance(&Action::HorizontalScrollLeft, 1, scale, now),
            WheelOutput::Idle
        );
    }
    assert_eq!(
        direction.advance(&Action::HorizontalScrollLeft, 1, scale, now),
        WheelOutput::Scroll(ScrollDelta::wheel_ticks(-f64::from(SCROLL_DEAD_ZONE), 0.0)),
        "the crossing report releases the held increments"
    );
    assert_eq!(
        direction.advance(&Action::HorizontalScrollLeft, 1, scale, now),
        WheelOutput::Scroll(ScrollDelta::wheel_ticks(-1.0, 0.0))
    );
}

/// Turned steadily, the wheel dials a value in instead of stepping it once per
/// flick, one step per native ratchet at the default sensitivity.
#[test]
fn a_value_step_repeats_about_once_per_ratchet() {
    let scale = ScrollScale::new(TRACED, ThumbwheelSensitivity::DEFAULT);
    let now = Instant::now();
    let mut direction = WheelDirection::default();
    let steps: u32 = (0..120)
        .map(
            |_| match direction.advance(&Action::IncreaseValue, 1, scale, now) {
                WheelOutput::FireAction(repeats) => repeats,
                _ => 0,
            },
        )
        .sum();
    assert_eq!(steps, 17);

    let fastest = ScrollScale::new(TRACED, ThumbwheelSensitivity::MAX);
    assert_eq!(
        direction.advance(&Action::DecreaseValue, 1, fastest, now),
        WheelOutput::FireAction(1)
    );
}

/// A steady roll goes on through the tabs, about eight to a revolution.
#[test]
fn a_roll_goes_through_the_tabs() {
    let scale = ScrollScale::new(TRACED, ThumbwheelSensitivity::DEFAULT);
    let now = Instant::now();
    let mut direction = WheelDirection::default();
    let tabs = (0..120)
        .filter(|_| {
            direction.advance(&Action::TabRight, 1, scale, now) == WheelOutput::FireAction(1)
        })
        .count();
    assert_eq!(tabs, 8);
}

#[test]
fn a_step_without_a_target_scrolls() {
    let now = Instant::now();
    let rotation = WheelRotation::from_increments(4).expect("a rotation");
    let mut wheels = WheelAccumulators::default();
    for (bound, scroll) in [
        (Action::TextCursorLeft, Action::HorizontalScrollLeft),
        (
            Action::IncreaseBrushOrScrollLeft,
            Action::HorizontalScrollLeft,
        ),
        (
            Action::IncreaseBrushOrScrollRight,
            Action::HorizontalScrollRight,
        ),
    ] {
        for (target, action) in [
            (StepTarget::Present, bound.clone()),
            (StepTarget::Absent, scroll),
        ] {
            assert_eq!(
                wheels.settle(rotation, &bound, |_| target, now),
                Some((rotation, action))
            );
        }
    }
    assert_eq!(
        wheels.settle(
            rotation,
            &Action::VolumeUp,
            |_| panic!("the target does not matter to the volume"),
            now
        ),
        Some((rotation, Action::VolumeUp))
    );
}

#[test]
fn rotation_before_the_target_is_known_counts_once_it_is() {
    let start = Instant::now();
    let action = Action::TextCursorLeft;
    let turn = |increments| WheelRotation::from_increments(increments).expect("a rotation");
    let pending = |_: &Action| StepTarget::Pending;
    let present = |_: &Action| StepTarget::Present;
    let mut wheels = WheelAccumulators::default();

    assert_eq!(wheels.settle(turn(2), &action, pending, start), None);
    assert_eq!(wheels.settle(turn(3), &action, pending, start), None);
    assert_eq!(
        wheels.settle(turn(1), &action, present, start),
        Some((turn(6), action.clone()))
    );
    assert_eq!(
        wheels.settle(turn(1), &action, present, start),
        Some((turn(1), action.clone())),
        "rotation counts once"
    );

    // Neither the other direction nor a later roll gets it.
    assert_eq!(wheels.settle(turn(2), &action, pending, start), None);
    assert_eq!(
        wheels.settle(turn(-1), &Action::TextCursorRight, present, start),
        Some((turn(-1), Action::TextCursorRight))
    );
    assert_eq!(wheels.settle(turn(2), &action, pending, start), None);
    let later = start + ACTION_DECAY + Duration::from_millis(1);
    assert_eq!(
        wheels.settle(turn(1), &action, present, later),
        Some((turn(1), action.clone()))
    );
}

/// Reports `increments` every 10 ms and returns what each step does then.
fn strides(wheels: &mut WheelAccumulators, start: Instant, increments: &[i16]) -> Vec<Action> {
    increments
        .iter()
        .zip(0u64..)
        .map(|(&increments, report)| {
            let now = start + Duration::from_millis(10 * report);
            let rotation = WheelRotation::from_increments(increments).expect("a rotation");
            let action = if increments > 0 {
                Action::PlayheadBack
            } else {
                Action::PlayheadForward
            };
            wheels.stride(rotation, &action, TRACED, now)
        })
        .collect()
}

#[test]
fn a_slow_roll_moves_the_playhead_by_frames_and_a_fast_one_by_long_steps() {
    let start = Instant::now();
    let long_back = Action::CustomShortcut("Shift+Left".parse().expect("a chord"));
    let long_forward = Action::CustomShortcut("Shift+Right".parse().expect("a chord"));

    // Under one revolution per second.
    let slow = strides(&mut WheelAccumulators::default(), start, &[1; 8]);
    assert!(slow.iter().all(|action| *action == Action::PlayheadBack));

    // Three revolutions per second.
    let mut wheels = WheelAccumulators::default();
    let fast = strides(&mut wheels, start, &[4; 10]);
    assert_eq!(fast[0], Action::PlayheadBack);
    assert_eq!(fast[9], long_back);

    // Turning back at once starts over by frames, in its own direction.
    let turned = strides(&mut wheels, start + Duration::from_millis(100), &[-4; 10]);
    assert_eq!(turned[0], Action::PlayheadForward);
    assert_eq!(turned[9], long_forward);

    // So does a pause.
    let paused = strides(&mut wheels, start + Duration::from_secs(1), &[-4]);
    assert_eq!(paused, [Action::PlayheadForward]);
}

#[test]
fn a_roll_has_to_slow_down_clearly_before_frames_return() {
    let start = Instant::now();
    let mut wheels = WheelAccumulators::default();
    let long = Action::CustomShortcut("Shift+Left".parse().expect("a chord"));
    // 20 increments in the window, then 12 and 6: the limits are 18 and 9.6.
    let reports = [vec![2; 10], vec![1; 10]].concat();
    assert_eq!(strides(&mut wheels, start, &reports).last(), Some(&long));
    let later = start + Duration::from_millis(200);
    let rotation = WheelRotation::from_increments(1).expect("a rotation");
    for at in [50, 90] {
        let now = later + Duration::from_millis(at);
        let _ = wheels.stride(rotation, &Action::PlayheadBack, TRACED, now);
    }
    assert_eq!(
        wheels.stride(
            rotation,
            &Action::PlayheadBack,
            TRACED,
            later + Duration::from_millis(120)
        ),
        Action::PlayheadBack
    );
}

#[test]
fn a_playhead_step_repeats_about_once_per_ratchet_and_others_keep_their_action() {
    let now = Instant::now();
    let mut wheels = WheelAccumulators::default();
    let threshold = action_threshold(&Action::PlayheadBack, ThumbwheelSensitivity::DEFAULT);
    assert_eq!(threshold, 7);
    let scale = ScrollScale::new(TRACED, ThumbwheelSensitivity::DEFAULT);
    let turn = WheelRotation::from_increments(14).expect("a rotation");
    assert_eq!(
        wheels.advance(turn, &Action::PlayheadBack, scale, now),
        WheelOutput::FireAction(2)
    );
    let turn = WheelRotation::from_increments(100).expect("a rotation");
    assert_eq!(
        wheels.stride(turn, &Action::VolumeUp, TRACED, now),
        Action::VolumeUp
    );
}

#[test]
fn a_slider_steps_about_once_per_ratchet_and_keeps_its_step_in_a_fast_roll() {
    let now = Instant::now();
    let mut wheels = WheelAccumulators::default();
    let scale = ScrollScale::new(TRACED, ThumbwheelSensitivity::DEFAULT);
    let turn = WheelRotation::from_increments(70).expect("a rotation");
    for action in [Action::IncreaseSlider, Action::DecreaseSlider] {
        assert_eq!(wheels.stride(turn, &action, TRACED, now), action);
        assert_eq!(
            wheels.advance(turn, &action, scale, now),
            WheelOutput::FireAction(10)
        );
    }
}

#[test]
fn zooming_repeats_for_as_long_as_the_wheel_turns() {
    let now = Instant::now();
    let mut wheels = WheelAccumulators::default();
    let scale = ScrollScale::new(TRACED, ThumbwheelSensitivity::DEFAULT);
    for (increments, action) in [(21, Action::ZoomIn), (-21, Action::ZoomOut)] {
        let turn = WheelRotation::from_increments(increments).expect("a rotation");
        for _ in 0..2 {
            assert_eq!(
                wheels.advance(turn, &action, scale, now),
                WheelOutput::FireAction(3)
            );
        }
    }
}

#[test]
fn a_slider_takes_as_much_rotation_as_a_bound_value() {
    let sensitivity = ThumbwheelSensitivity::default();
    let step = i16::try_from(action_threshold(&Action::IncreaseValue, sensitivity)).unwrap();
    for (increments, steps) in [(step, 1.0), (-2 * step, -2.0)] {
        let rotation = WheelRotation::from_increments(increments).unwrap();
        assert!((rotation.slider_steps(sensitivity) - steps).abs() < 1e-9);
    }
}
