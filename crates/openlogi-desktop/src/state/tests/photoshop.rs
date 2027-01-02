use openlogi_core::app::{AppContext, AppId, AppProfileKey};
use openlogi_core::binding::{ActionRingEntry, ActionRingSlot, RingAction};
use openlogi_core::config::AppControls;

use super::fn_lock::drain;
use super::*;
use crate::features::action_ring::photoshop;
use crate::services::ipc::Command;

const ANY_VERSION: &str = "exe:photoshop.exe";
const INSTALLED: &str = r"c:\program files\adobe\adobe photoshop 2026\photoshop.exe";

fn mouse_state(
    config: Config,
    thumbwheel: bool,
) -> (AppState, tokio::sync::mpsc::UnboundedReceiver<Command>) {
    let mut inventory = direct_inventory([0xa3, 0x93, 0xca, 0xe0].into());
    inventory.paired[0]
        .capabilities
        .as_mut()
        .expect("the fixture mouse has capabilities")
        .thumbwheel = thumbwheel;
    let (state, mut receiver) = state_with_inventory(config, &[inventory]);
    drain(&mut receiver);
    (state, receiver)
}

fn device_key(state: &AppState) -> ConfigKey {
    state
        .current_record()
        .and_then(DeviceRecord::persistent_config_key)
        .expect("a persistent mouse")
        .clone()
}

fn action_in_photoshop(state: &AppState, button: ButtonId) -> Option<Action> {
    let app = AppId::new(INSTALLED);
    state
        .config
        .effective_bindings(&device_key(state), Some(AppContext::Foreground(&app)))
        .get(&button)
        .map(openlogi_core::binding::Binding::click_action)
}

#[test]
fn a_mouse_gets_its_photoshop_controls_and_the_agent_reloads() {
    let (mut state, mut receiver) = mouse_state(Config::default(), true);
    let key = device_key(&state);

    let events = state.add_controls_of(&photoshop::APP, &ANY_VERSION.into());

    assert_eq!(events, [StateEvent::BindingsChanged(key.clone())]);
    assert!(matches!(
        drain(&mut receiver).as_slice(),
        [Command::ReloadConfig(_)]
    ));
    for (button, action) in [
        (
            ButtonId::ThumbwheelScrollUp,
            Action::IncreaseBrushOrScrollLeft,
        ),
        (
            ButtonId::ThumbwheelScrollDown,
            Action::DecreaseBrushOrScrollRight,
        ),
        (ButtonId::Back, Action::Undo),
        (
            ButtonId::Forward,
            Action::CustomShortcut("Cmd+Shift+Z".parse().expect("a valid chord")),
        ),
    ] {
        assert_eq!(action_in_photoshop(&state, button), Some(action));
    }
    let ring = &state.config.device(&key).action_ring;
    let layout = ring.effective_layout(&state.config.apps, Some(&AppId::new(INSTALLED)));
    assert_eq!(layout.slots.len(), ActionRingSlot::ALL.len());
    assert_ne!(layout, ring.default);
}

#[test]
fn removed_photoshop_controls_stay_removed() {
    let (mut state, mut receiver) = mouse_state(Config::default(), true);
    let key = device_key(&state);
    let profile = AppProfileKey::from(ANY_VERSION);
    let _ = state.add_controls_of(&photoshop::APP, &profile);
    let _ = state.remove_all_app_profiles(&key, &profile);
    drain(&mut receiver);

    assert!(state.add_controls_of(&photoshop::APP, &profile).is_empty());

    assert!(drain(&mut receiver).is_empty());
    assert_eq!(action_in_photoshop(&state, ButtonId::Back), None);
}

#[test]
fn an_existing_photoshop_profile_is_completed_and_its_choices_are_kept() {
    let (mut state, _receiver) = mouse_state(Config::default(), true);
    let key = device_key(&state);
    let installed = AppProfileKey::from(INSTALLED);
    let _ = state.set_editing_app(Some(installed.clone()));
    let _ = state.commit_binding(ButtonId::Back, Action::Copy);
    let _ = state.set_editing_action_ring_app(Some(installed.clone()));
    let paste = ActionRingEntry::new(RingAction::new(Action::Paste).expect("a ring action"));
    let _ = state.commit_action_ring_entries([(ActionRingSlot::Top, paste)]);
    let ring = state.config.device(&key).action_ring.clone();

    let _ = state.add_controls_of(&photoshop::APP, &ANY_VERSION.into());

    assert_eq!(
        action_in_photoshop(&state, ButtonId::Back),
        Some(Action::Copy)
    );
    assert_eq!(
        action_in_photoshop(&state, ButtonId::ThumbwheelScrollUp),
        Some(Action::IncreaseBrushOrScrollLeft)
    );
    assert_eq!(state.config.device(&key).action_ring, ring);
    assert_eq!(
        state
            .config
            .device(&key)
            .per_app_bindings
            .keys()
            .collect::<Vec<_>>(),
        [&installed],
        "no second Photoshop profile appears"
    );
    // The open profile shows what was added.
    assert_eq!(
        state.button_bindings()[&ButtonId::ThumbwheelScrollUp],
        Action::IncreaseBrushOrScrollLeft
    );
}

#[test]
fn a_mouse_without_a_thumb_wheel_gets_none() {
    let (mut state, _receiver) = mouse_state(Config::default(), false);
    assert!(
        state
            .add_controls_of(&photoshop::APP, &ANY_VERSION.into())
            .is_empty()
    );
}

/// A mouse that an earlier version set up: the wheel zooms without a brush.
fn set_up_earlier(wheel_up: Action) -> AppState {
    let (mut state, _receiver) = mouse_state(Config::default(), true);
    let key = device_key(&state);
    state.config.edit(|config| {
        config.edit_device(&key, |device| {
            device.app_controls_added.insert(AppControls::Photoshop);
            device.per_app_bindings.insert(
                ANY_VERSION.into(),
                [
                    (ButtonId::ThumbwheelScrollUp, wheel_up),
                    (ButtonId::ThumbwheelScrollDown, Action::DecreaseValue),
                ]
                .into(),
            );
        });
    });
    state
}

#[test]
fn an_earlier_wheel_is_switched_to_scrolling_once() {
    let mut state = set_up_earlier(Action::IncreaseValue);
    let key = device_key(&state);
    let profile = AppProfileKey::from(ANY_VERSION);

    assert!(!state.add_controls_of(&photoshop::APP, &profile).is_empty());
    for (button, action) in [
        (
            ButtonId::ThumbwheelScrollUp,
            Some(Action::IncreaseBrushOrScrollLeft),
        ),
        (
            ButtonId::ThumbwheelScrollDown,
            Some(Action::DecreaseBrushOrScrollRight),
        ),
        // Not set up again: it had been removed.
        (ButtonId::Back, None),
    ] {
        assert_eq!(action_in_photoshop(&state, button), action);
    }

    // Going back to the earlier pair lasts.
    let _ = state.set_editing_app(Some(profile.clone()));
    let _ = state.commit_binding(ButtonId::ThumbwheelScrollUp, Action::IncreaseValue);
    let _ = state.commit_binding(ButtonId::ThumbwheelScrollDown, Action::DecreaseValue);
    let chosen = state.config.device(&key).per_app_bindings.clone();
    assert!(state.add_controls_of(&photoshop::APP, &profile).is_empty());
    assert_eq!(state.config.device(&key).per_app_bindings, chosen);
}

#[test]
fn a_wheel_the_user_changed_is_not_switched() {
    let mut state = set_up_earlier(Action::VolumeUp);
    let _ = state.add_controls_of(&photoshop::APP, &ANY_VERSION.into());
    assert_eq!(
        action_in_photoshop(&state, ButtonId::ThumbwheelScrollUp),
        Some(Action::VolumeUp)
    );
    assert_eq!(
        action_in_photoshop(&state, ButtonId::ThumbwheelScrollDown),
        Some(Action::DecreaseValue)
    );
}

#[test]
fn an_earlier_ring_gets_the_sliders_in_place_of_curves_once() {
    let (mut state, _receiver) = mouse_state(Config::default(), true);
    let key = device_key(&state);
    let profile = AppProfileKey::from(ANY_VERSION);
    let _ = state.add_controls_of(&photoshop::APP, &profile);
    let added = state.config.device(&key).action_ring.per_app[&profile].clone();
    assert!(added.folder(ActionRingSlot::TopLeft).is_some());

    // As the version before set it up.
    let set_up_earlier = |state: &mut AppState, top_left: ActionRingEntry| {
        state.config.edit(|config| {
            config.edit_device(&key, |device| {
                device
                    .app_controls_added
                    .remove(&AppControls::PhotoshopAdjustments);
                let layout = device.action_ring.per_app.get_mut(&profile);
                layout
                    .expect("the ring was added")
                    .place(ActionRingSlot::TopLeft, top_left);
            });
        });
    };
    set_up_earlier(&mut state, photoshop::CURVES.entry());
    let _ = state.add_controls_of(&photoshop::APP, &profile);
    let ring = |state: &AppState| state.config.device(&key).action_ring.per_app[&profile].clone();
    assert_eq!(ring(&state), added);

    let own = ActionRingEntry::new(RingAction::new(Action::Paste).expect("a ring action"));
    set_up_earlier(&mut state, own.clone());
    let _ = state.add_controls_of(&photoshop::APP, &profile);
    assert_eq!(
        ring(&state).entry(ActionRingSlot::TopLeft),
        Some(&own),
        "what the user put there stays"
    );
}
