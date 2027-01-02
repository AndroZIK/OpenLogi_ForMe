use openlogi_core::app::{AppContext, AppId, AppProfileKey};
use openlogi_core::binding::Binding;

use super::fn_lock::drain;
use super::*;

const COUNTER_STRIKE: &str =
    r"d:\steamlibrary\steamapps\common\counter-strike global offensive\game\bin\win64\cs2.exe";

fn hold(key: &str) -> Action {
    Action::HoldShortcut(key.parse().expect("a valid key"))
}

/// What the agent runs for `button` while `app` is in front.
fn in_front(state: &AppState, key: &ConfigKey, app: &str, button: ButtonId) -> Option<Binding> {
    let app = AppId::new(app);
    state
        .config
        .effective_bindings(key, Some(AppContext::Foreground(&app)))
        .remove(&button)
}

#[test]
fn every_game_gets_side_button_keys_once() {
    let mut inventory = direct_inventory([0xa3, 0x93, 0xca, 0xe0].into());
    inventory.paired[0]
        .capabilities
        .as_mut()
        .expect("the fixture mouse has capabilities")
        .thumbwheel = true;
    let (mut state, mut receiver) = state_with_inventory(Config::default(), &[inventory]);
    drain(&mut receiver);
    let key = state
        .current_record()
        .and_then(DeviceRecord::persistent_config_key)
        .expect("a persistent mouse")
        .clone();

    assert!(!state.add_games_profiles().is_empty());
    for (button, expected) in [
        (ButtonId::Back, "F13"),
        (ButtonId::Forward, "F14"),
        (ButtonId::GestureButton, "F15"),
    ] {
        assert_eq!(
            in_front(&state, &key, COUNTER_STRIKE, button),
            Some(Binding::Single(hold(expected)))
        );
    }
    assert_eq!(
        in_front(&state, &key, r"c:\windows\explorer.exe", ButtonId::Back),
        None
    );
    let game = app(COUNTER_STRIKE, "cs2");
    let _ = state.set_foreground(ForegroundApps {
        current: Some(game.clone()),
        recent: vec![game],
    });
    assert_eq!(state.active_profile_name(), Some("cs2"));
    assert!(state.active_profile_is_games());
    assert_eq!(
        state.button_profile_for(&COUNTER_STRIKE.into()),
        None,
        "the game can still get a profile of its own"
    );

    let _ = state.remove_app_profile(&key, &AppProfileKey::games());
    assert!(state.add_games_profiles().is_empty(), "a removal lasts");
    assert!(!state.active_profile_is_games());
    assert!(!state.restore_games_profile().is_empty());
    assert!(state.active_profile_is_games());
}
