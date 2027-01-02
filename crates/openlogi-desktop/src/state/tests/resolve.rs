use openlogi_core::app::{AppContext, AppId};
use openlogi_core::binding::ActionRingSlot;
use openlogi_core::config::AppControls;

use super::fn_lock::drain;
use super::*;
use crate::features::action_ring::app_functions::APPS;

const INSTALLED: &str = r"c:\program files\blackmagic design\davinci resolve\resolve.exe";
const PHOTOSHOP: &str = r"c:\program files\adobe\adobe photoshop 2026\photoshop.exe";

#[test]
fn resolve_gets_its_controls_without_changing_those_of_photoshop() {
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

    for (app, profile) in APPS
        .into_iter()
        .zip(["exe:photoshop.exe", "exe:resolve.exe"])
    {
        assert!(!state.add_controls_of(app, &profile.into()).is_empty());
        assert!(state.add_controls_of(app, &profile.into()).is_empty());
    }

    let chord = |keys: &str| Action::CustomShortcut(keys.parse().expect("a valid chord"));
    let action = |app: &str, button: ButtonId| {
        let app = AppId::new(app);
        state
            .config
            .effective_bindings(&key, Some(AppContext::Foreground(&app)))
            .get(&button)
            .map(openlogi_core::binding::Binding::click_action)
    };
    for (button, expected) in [
        (ButtonId::ThumbwheelScrollUp, Action::PlayheadBack),
        (ButtonId::ThumbwheelScrollDown, Action::PlayheadForward),
        (ButtonId::Back, chord("Cmd+\\")),
        (ButtonId::Forward, chord("Backspace")),
    ] {
        assert_eq!(action(INSTALLED, button), Some(expected));
    }
    assert_eq!(action(PHOTOSHOP, ButtonId::Back), Some(Action::Undo));

    let device = state.config.device(&key);
    let ring = &device.action_ring;
    let layout = ring.effective_layout(&state.config.apps, Some(&AppId::new(INSTALLED)));
    assert_eq!(layout.slots.len(), ActionRingSlot::ALL.len());
    assert_eq!(
        layout.entry(ActionRingSlot::Top).unwrap().action(),
        &chord("Alt+S")
    );
    assert!(device.app_controls_added.contains(&AppControls::Resolve));
}
