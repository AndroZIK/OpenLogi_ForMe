use openlogi_core::app::AppProfileKey;
use openlogi_core::binding::{Action, ButtonId};
use openlogi_core::config::{AppControls, GameHaptics};
use tracing::debug;

use super::{AppState, ConfigKey, DeviceRecord, StateEvent, StateEvents};

/// A key of its own for each side button. Games read `F13` and up like any
/// other key, and nothing on an ordinary keyboard is taken away for them.
const SIDE_BUTTON_KEYS: [(ButtonId, &str); 3] = [
    (ButtonId::Back, "F13"),
    (ButtonId::Forward, "F14"),
    (ButtonId::GestureButton, "F15"),
];

impl AppState {
    /// Whether the selected device can vibrate with games on this computer.
    pub(crate) fn current_game_haptics_supported(&self) -> bool {
        openlogi_game_sound::SUPPORTED
            && self
                .current_record()
                .is_some_and(|record| record.capabilities_or_presumed().haptic_feedback)
    }

    /// Which sounds of a game the selected device plays as vibration.
    pub(crate) fn current_game_haptics(&self) -> GameHaptics {
        self.current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .map_or(GameHaptics::Off, |key| self.config.device(key).game_haptics)
    }

    pub(crate) fn commit_game_haptics(&mut self, sounds: GameHaptics) -> StateEvents {
        let events = self.for_current_device(StateEvent::DeviceConfigChanged);
        let Some(key) = self
            .current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .cloned()
        else {
            debug!("no persistent device key — vibration in games ignored");
            return events;
        };
        if self.config.device(&key).game_haptics == sounds {
            return events;
        }
        self.config
            .edit(|config| config.edit_device(&key, |device| device.game_haptics = sounds));
        self.persist_and_reload("vibration in games");
        events
    }

    /// Give every mouse with a thumb wheel the games profile, once.
    pub(crate) fn add_games_profiles(&mut self) -> StateEvents {
        let keys = self
            .devices
            .records
            .iter()
            .filter(|record| {
                record
                    .capabilities
                    .is_some_and(|capabilities| capabilities.thumbwheel)
            })
            .filter_map(DeviceRecord::sighting_key)
            .filter(|key| {
                !self
                    .config
                    .device(key)
                    .app_controls_added
                    .contains(&AppControls::Games)
            })
            .cloned()
            .collect();
        self.write_games_profiles(keys)
    }

    /// Bring the games profile of the selected mouse back after it was removed.
    pub(crate) fn restore_games_profile(&mut self) -> StateEvents {
        let key = self
            .current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .cloned();
        self.write_games_profiles(key.into_iter().collect())
    }

    /// Buttons the profile already binds keep their action.
    #[expect(
        clippy::expect_used,
        reason = "every key is a literal, and a test parses them"
    )]
    fn write_games_profiles(&mut self, keys: Vec<ConfigKey>) -> StateEvents {
        if keys.is_empty() {
            return StateEvents::none();
        }
        self.config.edit(|config| {
            for key in &keys {
                config.edit_device(key, |device| {
                    device.app_controls_added.insert(AppControls::Games);
                    let buttons = device
                        .per_app_bindings
                        .entry(AppProfileKey::games())
                        .or_default();
                    for (button, key) in SIDE_BUTTON_KEYS {
                        buttons.entry(button).or_insert_with(|| {
                            Action::HoldShortcut(key.parse().expect("a valid key"))
                        });
                    }
                });
            }
        });
        if !self.persist_and_reload("games profile") {
            return StateEvents::none();
        }
        self.refresh_binding_projections();
        keys.into_iter()
            .map(StateEvent::BindingsChanged)
            .fold(StateEvents::none(), StateEvents::and)
    }
}
