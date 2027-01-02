use openlogi_core::app::{AppContext, AppId};
use openlogi_core::binding::{ActionRingPosition, ActionRingSlot};
use openlogi_core::config::AppControls;

use super::fn_lock::drain;
use super::*;
use crate::features::action_ring::figma;

const ANY_VERSION: &str = "exe:figma.exe";

#[test]
fn figma_keeps_its_controls_when_an_update_moves_it_to_another_folder() {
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

    assert!(
        !state
            .add_controls_of(&figma::APP, &ANY_VERSION.into())
            .is_empty()
    );
    assert!(
        state
            .add_controls_of(&figma::APP, &ANY_VERSION.into())
            .is_empty(),
        "they are added once"
    );

    let chord = |keys: &str| Action::CustomShortcut(keys.parse().expect("a valid chord"));
    let device = state.config.device(&key);
    assert!(device.app_controls_added.contains(&AppControls::Figma));
    for version in ["126.9.11", "126.9.13"] {
        let app = AppId::new(format!(
            r"c:\users\me\appdata\local\figma\app-{version}\figma.exe"
        ));
        let bindings = state
            .config
            .effective_bindings(&key, Some(AppContext::Foreground(&app)));
        for (button, expected) in [
            (ButtonId::ThumbwheelScrollUp, Action::HorizontalScrollLeft),
            (
                ButtonId::ThumbwheelScrollDown,
                Action::HorizontalScrollRight,
            ),
            (ButtonId::Back, Action::Undo),
            (ButtonId::Forward, chord("Cmd+Shift+Z")),
        ] {
            assert_eq!(bindings[&button].click_action(), expected);
        }

        let layout = device
            .action_ring
            .effective_layout(&state.config.apps, Some(&app));
        assert_eq!(layout.slots.len(), ActionRingSlot::ALL.len());
        let in_folder = |folder, slot| {
            layout
                .entry(ActionRingPosition {
                    folder: Some(folder),
                    slot,
                })
                .expect("an action in the folder")
                .action()
                .clone()
        };
        assert_eq!(
            in_folder(ActionRingSlot::Right, ActionRingSlot::Left),
            chord("Alt+A")
        );
        assert_eq!(
            in_folder(ActionRingSlot::Bottom, ActionRingSlot::Top),
            chord("Shift+1")
        );
    }
}
