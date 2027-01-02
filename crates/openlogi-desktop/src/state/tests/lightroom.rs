use openlogi_core::app::{AppContext, AppId, AppProfileKey};
use openlogi_core::binding::ActionRingSlot;

use super::fn_lock::drain;
use super::*;
use crate::features::action_ring::lightroom;
use crate::features::profiles::profile_name;

const CLASSIC: &str = r"c:\program files\adobe\adobe lightroom classic\lightroom.exe";
const CLOUD: &str = r"c:\program files\adobe\adobe lightroom cc\lightroom.exe";

/// Both programs are `lightroom.exe`, and their shortcuts differ.
#[test]
fn each_lightroom_gets_its_own_controls() {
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

    for (app, profile) in [
        (&lightroom::CLASSIC, "exe:lightroom.exe"),
        (&lightroom::CLOUD, CLOUD),
    ] {
        let profile = AppProfileKey::from(profile);
        assert!(!state.add_controls_of(app, &profile).is_empty());
        assert!(state.add_controls_of(app, &profile).is_empty());
    }

    let chord = |keys: &str| Action::CustomShortcut(keys.parse().expect("a valid chord"));
    let device = state.config.device(&key);
    for (app, crop, pick) in [(CLASSIC, "R", "P"), (CLOUD, "C", "Z")] {
        let app = AppId::new(app);
        let bindings = state
            .config
            .effective_bindings(&key, Some(AppContext::Foreground(&app)));
        for (button, expected) in [
            (ButtonId::ThumbwheelScrollUp, Action::IncreaseSlider),
            (ButtonId::ThumbwheelScrollDown, Action::DecreaseSlider),
            (ButtonId::Back, Action::Undo),
            (ButtonId::Forward, chord("Cmd+Shift+Z")),
        ] {
            assert_eq!(
                bindings
                    .get(&button)
                    .map(openlogi_core::binding::Binding::click_action),
                Some(expected)
            );
        }
        let layout = device
            .action_ring
            .effective_layout(&state.config.apps, Some(&app));
        assert_eq!(layout.slots.len(), ActionRingSlot::ALL.len());
        assert_eq!(
            layout.entry(ActionRingSlot::Bottom).unwrap().action(),
            &chord(crop)
        );
        let rating = layout
            .folder(ActionRingSlot::BottomLeft)
            .expect("a folder of ratings");
        assert_eq!(rating.slots.len(), ActionRingSlot::ALL.len());
        assert_eq!(rating.slots[&ActionRingSlot::Top].action(), &chord(pick));
        assert!(layout.folder(ActionRingSlot::BottomRight).is_some());
    }

    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    assert_eq!(
        profile_name(&state, &"exe:lightroom.exe".into()),
        "Lightroom Classic"
    );
    assert_eq!(profile_name(&state, &CLOUD.into()), "Lightroom");
}
