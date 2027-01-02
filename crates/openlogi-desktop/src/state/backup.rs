//! Putting a settings backup back in place of the current settings.

use std::path::Path;

use openlogi_core::config::Config;

use super::config::ConfigStateError;
use super::devices::DeviceRecord;
use super::{AppState, StateEvent, StateEvents};

/// What restoring a backup did.
pub(crate) struct Restored {
    /// The settings it replaced. `None` when the config file could not be loaded,
    /// so the app was showing defaults nobody chose.
    pub(crate) previous: Option<Config>,
    /// What to announce.
    pub(crate) events: StateEvents,
}

impl AppState {
    /// The settings to write to a backup. `None` when the config file could not
    /// be loaded: the defaults shown in its place must not pass for a backup.
    #[must_use]
    pub(crate) fn settings_to_back_up(&self) -> Option<Config> {
        self.config
            .is_writable()
            .then(|| Config::clone(&self.config))
    }

    /// Replace every setting, in the config file at `path`, in this process and
    /// in the agent. The device list follows with the snapshot the agent sends
    /// once it has loaded the file. On an error the current settings stay.
    pub(crate) fn restore_settings(
        &mut self,
        path: &Path,
        mut config: Config,
    ) -> Result<Restored, ConfigStateError> {
        // The agent follows the saved selection, and this window stays on the
        // device it shows.
        if let Some(key) = self
            .current_record()
            .and_then(DeviceRecord::persistent_config_key)
        {
            config.set_selected_device(Some(key.clone()));
        }
        let previous = self.settings_to_back_up();
        let previous_icon = self.app_settings().app_icon;
        self.config.restore_file(path, config)?;
        let events = self
            .reconcile_saved_config()
            .and(StateEvent::FlowChanged)
            .and(self.for_current_device(StateEvent::DeviceConfigChanged))
            .and(self.for_current_device(StateEvent::LightingChanged))
            .and(self.for_current_device(StateEvent::SmartShiftChanged));
        let icon = self.app_settings().app_icon;
        if icon != previous_icon {
            crate::platform::app_icon::AppIconExt::apply(icon);
        }
        Ok(Restored { previous, events })
    }
}
