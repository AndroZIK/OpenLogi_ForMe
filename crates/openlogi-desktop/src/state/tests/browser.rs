use openlogi_core::app::AppProfileKey;
#[cfg(target_os = "windows")]
use openlogi_core::app::{AppContext, AppId};
use openlogi_core::binding::ActionRingSlot;

use super::fn_lock::drain;
use super::*;
use crate::features::action_ring::app_functions::AppFunctions;
use crate::features::action_ring::browser::{CHROMIUM, FIREFOX};

const BROWSER: &str = "app:browser";

fn mouse_state(config: Config) -> (AppState, ConfigKey) {
    let mut inventory = direct_inventory([0xa3, 0x93, 0xca, 0xe0].into());
    inventory.paired[0]
        .capabilities
        .as_mut()
        .expect("the fixture mouse has capabilities")
        .thumbwheel = true;
    let (state, mut receiver) = state_with_inventory(config, &[inventory]);
    drain(&mut receiver);
    let key = state
        .current_record()
        .and_then(DeviceRecord::persistent_config_key)
        .expect("a persistent mouse")
        .clone();
    (state, key)
}

fn add(state: &mut AppState, app: &AppFunctions) -> bool {
    let profile = if app.marker == CHROMIUM.marker {
        BROWSER
    } else {
        "app:firefox"
    };
    !state.add_controls_of(app, &profile.into()).is_empty()
}

#[cfg(target_os = "windows")]
fn action(state: &AppState, key: &ConfigKey, app: &str, button: ButtonId) -> Option<Action> {
    state
        .config
        .effective_bindings(key, Some(AppContext::Foreground(&AppId::new(app))))
        .get(&button)
        .map(openlogi_core::binding::Binding::click_action)
}

#[cfg(target_os = "windows")]
fn ring_action(state: &AppState, key: &ConfigKey, app: &str, slot: ActionRingSlot) -> Action {
    state
        .config
        .device(key)
        .action_ring
        .effective_layout(&state.config.apps, Some(&AppId::new(app)))
        .entry(slot)
        .expect("a filled slot")
        .action()
        .clone()
}

fn chord(keys: &str) -> Action {
    Action::CustomShortcut(keys.parse().expect("a valid chord"))
}

/// The profile goes by executable name, which only Windows reports.
#[cfg(target_os = "windows")]
#[test]
fn every_browser_gets_the_controls_and_its_own_private_window() {
    let (mut state, key) = mouse_state(Config::default());
    for app in [&CHROMIUM, &FIREFOX] {
        assert!(add(&mut state, app));
        assert!(!add(&mut state, app), "added once");
    }
    for (app, private) in [
        (
            r"c:\program files\google\chrome\application\chrome.exe",
            "Cmd+Shift+N",
        ),
        (
            r"c:\program files (x86)\microsoft\edge\application\msedge.exe",
            "Cmd+Shift+N",
        ),
        (
            r"c:\program files\mozilla firefox\firefox.exe",
            "Cmd+Shift+P",
        ),
    ] {
        for (button, expected) in [
            (ButtonId::ThumbwheelScrollUp, Action::TabLeft),
            (ButtonId::ThumbwheelScrollDown, Action::TabRight),
            (ButtonId::Back, Action::MouseBack),
            (ButtonId::Forward, Action::MouseForward),
        ] {
            assert_eq!(action(&state, &key, app, button), Some(expected), "{app}");
        }
        assert_eq!(
            ring_action(&state, &key, app, ActionRingSlot::Top),
            Action::NewTab
        );
        assert_eq!(
            ring_action(&state, &key, app, ActionRingSlot::TopRight),
            chord(private)
        );
    }
    let other = r"c:\tools\other.exe";
    assert_ne!(
        action(&state, &key, other, ButtonId::ThumbwheelScrollUp),
        Some(Action::TabLeft)
    );
}

#[test]
fn the_controls_are_saved_with_the_alias_they_need() {
    let (mut state, key) = mouse_state(Config::default());
    assert!(add(&mut state, &CHROMIUM));
    assert!(add(&mut state, &FIREFOX));

    let saved = toml::to_string(&*state.config).expect("serializes");
    let read: Config = toml::from_str(&saved).expect("an undefined alias would not load");
    assert_eq!(read.apps, state.config.apps);
    let device = read.device(&key);
    for (profile, private) in [(BROWSER, "Cmd+Shift+N"), ("app:firefox", "Cmd+Shift+P")] {
        assert_eq!(
            device.per_app_bindings[profile][&ButtonId::ThumbwheelScrollUp],
            Action::TabLeft
        );
        let ring = &device.action_ring.per_app[profile];
        assert_eq!(ring.slots.len(), ActionRingSlot::ALL.len());
        let slot = ring.entry(ActionRingSlot::TopRight).expect("a filled slot");
        assert_eq!(slot.action(), &chord(private));
    }
}

/// A profile of one browser wins over the shared one, so both are set up, and
/// what the user chose in theirs stays.
#[test]
fn a_profile_of_one_browser_is_completed_beside_the_shared_one() {
    let (mut state, key) = mouse_state(Config::default());
    let chrome = AppProfileKey::from("exe:chrome.exe");
    let _ = state.set_editing_app(Some(chrome.clone()));
    let _ = state.commit_binding(ButtonId::Back, Action::Copy);

    assert!(add(&mut state, &CHROMIUM));

    let device = state.config.device(&key);
    assert_eq!(
        device.per_app_bindings[&chrome][&ButtonId::Back],
        Action::Copy
    );
    assert_eq!(
        device.per_app_bindings[BROWSER][&ButtonId::Back],
        Action::MouseBack
    );
    for profile in [chrome.as_str(), BROWSER] {
        assert_eq!(
            device.per_app_bindings[profile][&ButtonId::ThumbwheelScrollUp],
            Action::TabLeft
        );
        assert!(device.action_ring.per_app.contains_key(profile));
    }
}
