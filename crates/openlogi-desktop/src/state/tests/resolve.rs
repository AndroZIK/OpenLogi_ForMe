use openlogi_core::app::{AppContext, AppId, AppProfileKey};
use openlogi_core::binding::{ActionRingPosition, ActionRingSlot, RingAction};
use openlogi_core::config::AppControls;

use super::fn_lock::drain;
use super::*;
use crate::features::action_ring::{illustrator, photoshop, resolve};

const INSTALLED: &str = r"c:\program files\blackmagic design\davinci resolve\resolve.exe";
const ILLUSTRATOR: &str =
    r"c:\program files\adobe\adobe illustrator 2026\support files\contents\windows\illustrator.exe";
const PHOTOSHOP: &str = r"c:\program files\adobe\adobe photoshop 2026\photoshop.exe";

#[test]
fn every_application_gets_its_own_controls() {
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
        (&photoshop::APP, "exe:photoshop.exe"),
        (&resolve::APP, "exe:resolve.exe"),
        (&illustrator::APP, "exe:illustrator.exe"),
    ] {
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
        (ButtonId::Back, chord("Cmd+B")),
        (ButtonId::Forward, chord("Backspace")),
    ] {
        assert_eq!(action(INSTALLED, button), Some(expected));
    }
    assert_eq!(action(PHOTOSHOP, ButtonId::Back), Some(Action::Undo));
    let (wheel_up, wheel_down) = if cfg!(target_os = "macos") {
        (Action::HorizontalScrollLeft, Action::HorizontalScrollRight)
    } else {
        (
            Action::IncreaseBrushOrScrollLeft,
            Action::DecreaseBrushOrScrollRight,
        )
    };
    for (button, expected) in [
        (ButtonId::ThumbwheelScrollUp, wheel_up),
        (ButtonId::ThumbwheelScrollDown, wheel_down),
        (ButtonId::Back, Action::Undo),
        (ButtonId::Forward, chord("Cmd+Shift+Z")),
    ] {
        assert_eq!(action(ILLUSTRATOR, button), Some(expected));
    }

    let device = state.config.device(&key);
    let ring = &device.action_ring;
    let layout = ring.effective_layout(&state.config.apps, Some(&AppId::new(INSTALLED)));
    assert_eq!(layout.slots.len(), ActionRingSlot::ALL.len());
    assert_eq!(
        layout.entry(ActionRingSlot::Top).unwrap().action(),
        &chord("Alt+S")
    );
    assert_eq!(
        layout.entry(ActionRingSlot::BottomRight).unwrap().action(),
        &Action::ApplyColorSpaceTransform
    );
    assert!(device.app_controls_added.contains(&AppControls::Resolve));
    let layout = ring.effective_layout(&state.config.apps, Some(&AppId::new(ILLUSTRATOR)));
    assert_eq!(layout.slots.len(), ActionRingSlot::ALL.len());
    assert_eq!(
        layout.entry(ActionRingSlot::Right).unwrap().action(),
        &chord("Cmd+7")
    );
    let position = ActionRingPosition {
        folder: Some(ActionRingSlot::Top),
        slot: ActionRingSlot::Right,
    };
    assert_eq!(layout.entry(position).unwrap().action(), &chord("P"));
}

/// As the first version left them: a split shortcut that a Norwegian keyboard
/// cannot type, and no Color Space Transform on the ring.
#[test]
fn the_first_resolve_controls_are_brought_up_to_date_once() {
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
    let chord = |keys: &str| Action::CustomShortcut(keys.parse().expect("a valid chord"));
    let profile = AppProfileKey::from("exe:resolve.exe");
    let resolve = &resolve::APP;

    let set_back_to_first = |state: &mut AppState, added: bool| {
        state.config.edit(|config| {
            config.edit_device(&key, |device| {
                if !added {
                    device
                        .app_controls_added
                        .remove(&AppControls::ResolveColorSpace);
                }
                device
                    .per_app_bindings
                    .get_mut(&profile)
                    .expect("a profile")
                    .insert(ButtonId::Back, chord("Cmd+\\"));
                device
                    .action_ring
                    .per_app
                    .get_mut(&profile)
                    .expect("a ring")
                    .set_action(
                        ActionRingSlot::BottomRight,
                        Some(RingAction::new(chord("Alt+O")).expect("a ring action")),
                    );
            });
        });
    };
    let controls = |state: &AppState| {
        let device = state.config.device(&key);
        let back = device.per_app_bindings[&profile][&ButtonId::Back].clone();
        let ring = &device.action_ring.per_app[&profile];
        let slot = ring
            .entry(ActionRingSlot::BottomRight)
            .unwrap()
            .action()
            .clone();
        (back, slot)
    };

    assert!(!state.add_controls_of(resolve, &profile).is_empty());
    set_back_to_first(&mut state, false);
    assert!(!state.add_controls_of(resolve, &profile).is_empty());
    assert_eq!(
        controls(&state),
        (chord("Cmd+B"), Action::ApplyColorSpaceTransform)
    );

    // From here on the same choice is the user's own.
    set_back_to_first(&mut state, true);
    assert!(state.add_controls_of(resolve, &profile).is_empty());
    assert_eq!(controls(&state), (chord("Cmd+\\"), chord("Alt+O")));
}
