use openlogi_core::app::{AppAliases, AppProfileKey};
use openlogi_core::config::{AppControls, DeviceConfig};

use super::{AppState, ConfigKey, DeviceRecord, StateEvent, StateEvents};
use crate::features::action_ring::photoshop;

/// Matches every installed version on Windows, whose paths differ. Photoshop
/// does not run on Linux.
const PROFILE: Option<&str> = if cfg!(target_os = "windows") {
    Some("exe:photoshop.exe")
} else if cfg!(target_os = "macos") {
    Some("com.adobe.Photoshop")
} else {
    None
};

impl AppState {
    /// Give every mouse with a thumb wheel its Photoshop controls, once.
    ///
    /// They are ordinary profile entries, so the editors show them and the user
    /// can change or remove them like their own.
    pub(crate) fn add_photoshop_controls(&mut self) -> StateEvents {
        PROFILE.map_or_else(StateEvents::none, |profile| {
            self.add_photoshop_controls_to(&profile.into())
        })
    }

    pub(super) fn add_photoshop_controls_to(&mut self, profile: &AppProfileKey) -> StateEvents {
        let keys: Vec<ConfigKey> = self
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
                    .contains(&AppControls::Photoshop)
            })
            .cloned()
            .collect();
        if keys.is_empty() {
            return StateEvents::none();
        }
        self.config.edit(|config| {
            let aliases = config.apps.clone();
            for key in &keys {
                config.edit_device(key, |device| add_controls(device, profile, &aliases));
            }
        });
        if !self.persist_and_reload("Photoshop controls") {
            return StateEvents::none();
        }
        self.refresh_binding_projections();
        keys.into_iter()
            .map(StateEvent::BindingsChanged)
            .fold(StateEvents::none(), StateEvents::and)
    }
}

/// A Photoshop profile the user already has is completed, never overwritten:
/// its key would win over `profile`, and its choices are theirs.
fn add_controls(device: &mut DeviceConfig, profile: &AppProfileKey, aliases: &AppAliases) {
    device.app_controls_added.insert(AppControls::Photoshop);
    let ring = &mut device.action_ring.per_app;
    let has_ring = ring
        .keys()
        .any(|key| photoshop::is_photoshop_profile(key, aliases));
    let mut profiles: Vec<AppProfileKey> = device
        .per_app_bindings
        .keys()
        .chain(ring.keys())
        .filter(|key| photoshop::is_photoshop_profile(key, aliases))
        .cloned()
        .collect();
    if profiles.is_empty() {
        profiles.push(profile.clone());
    }
    for profile in profiles {
        if !has_ring {
            let mut layout = device.action_ring.default.clone();
            layout.slots.extend(photoshop::starter_set());
            device.action_ring.per_app.insert(profile.clone(), layout);
        }
        let buttons = device.per_app_bindings.entry(profile).or_default();
        for (button, action) in photoshop::mouse_controls() {
            buttons.entry(button).or_insert(action);
        }
    }
}
