use openlogi_core::app::{AppContext, AppId, AppProfileKey};
use openlogi_core::binding::{ActionRingEntry, ActionRingSlot, RingAction};

use super::fn_lock::drain;
use super::*;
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

    let events = state.add_photoshop_controls_to(&ANY_VERSION.into());

    assert_eq!(events, [StateEvent::BindingsChanged(key.clone())]);
    assert!(matches!(
        drain(&mut receiver).as_slice(),
        [Command::ReloadConfig(_)]
    ));
    for (button, action) in [
        (ButtonId::ThumbwheelScrollUp, Action::IncreaseValue),
        (ButtonId::ThumbwheelScrollDown, Action::DecreaseValue),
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
    let _ = state.add_photoshop_controls_to(&profile);
    let _ = state.remove_all_app_profiles(&key, &profile);
    drain(&mut receiver);

    assert!(state.add_photoshop_controls_to(&profile).is_empty());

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

    let _ = state.add_photoshop_controls_to(&ANY_VERSION.into());

    assert_eq!(
        action_in_photoshop(&state, ButtonId::Back),
        Some(Action::Copy)
    );
    assert_eq!(
        action_in_photoshop(&state, ButtonId::ThumbwheelScrollUp),
        Some(Action::IncreaseValue)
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
        Action::IncreaseValue
    );
}

#[test]
fn a_mouse_without_a_thumb_wheel_gets_none() {
    let (mut state, _receiver) = mouse_state(Config::default(), false);
    assert!(
        state
            .add_photoshop_controls_to(&ANY_VERSION.into())
            .is_empty()
    );
}
