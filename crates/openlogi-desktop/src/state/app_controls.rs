use openlogi_core::app::{AppAliases, AppProfileKey};
use openlogi_core::binding::ButtonId;
use openlogi_core::config::{AppControls, DeviceConfig};

use super::{AppState, ConfigKey, DeviceRecord, StateEvent, StateEvents};
use crate::features::action_ring::app_functions::{APPS, AppFunctions};
use crate::features::action_ring::{browser, photoshop, resolve};
use crate::features::mouse::thumbwheel::ThumbwheelPreset;

impl AppState {
    /// Give every mouse with a thumb wheel the ready-made controls of each
    /// application, once.
    ///
    /// They are ordinary profile entries, so the editors show them and the user
    /// can change or remove them like their own.
    pub(crate) fn add_app_controls(&mut self) -> StateEvents {
        APPS.into_iter()
            .filter_map(|app| Some((app, app.profile?)))
            .map(|(app, profile)| self.add_controls_of(app, &profile.into()))
            .fold(StateEvents::none(), StateEvents::and)
    }

    pub(super) fn add_controls_of(
        &mut self,
        app: &AppFunctions,
        profile: &AppProfileKey,
    ) -> StateEvents {
        let later = later_changes(app);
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
                let added = &self.config.device(key).app_controls_added;
                !added.contains(&app.marker)
                    || later.iter().any(|(marker, _)| !added.contains(marker))
            })
            .cloned()
            .collect();
        if keys.is_empty() {
            return StateEvents::none();
        }
        self.config.edit(|config| {
            browser::define_alias(&mut config.apps, app.marker);
            let aliases = config.apps.clone();
            for key in &keys {
                config.edit_device(key, |device| {
                    if device.app_controls_added.insert(app.marker) {
                        add_controls(device, app, profile, &aliases);
                    }
                    for (marker, update) in later {
                        if device.app_controls_added.insert(*marker) {
                            update(device, &aliases);
                        }
                    }
                });
            }
        });
        if !self.persist_and_reload("application controls") {
            return StateEvents::none();
        }
        self.refresh_binding_projections();
        keys.into_iter()
            .map(StateEvent::BindingsChanged)
            .fold(StateEvents::none(), StateEvents::and)
    }
}

type Update = fn(&mut DeviceConfig, &AppAliases);

/// What was changed about the controls after the first mice had been set up, in
/// order, each with the marker of a mouse that has the change.
const fn later_changes(app: &AppFunctions) -> &'static [(AppControls, Update)] {
    match app.marker {
        AppControls::Photoshop
        | AppControls::PhotoshopWheelScroll
        | AppControls::PhotoshopAdjustments => &[
            (AppControls::PhotoshopWheelScroll, replace_zooming_wheel),
            (
                AppControls::PhotoshopAdjustments,
                photoshop::add_adjustments,
            ),
        ],
        AppControls::Resolve | AppControls::ResolveColorSpace => &[(
            AppControls::ResolveColorSpace,
            resolve::update_first_controls,
        )],
        AppControls::LightroomClassic
        | AppControls::Lightroom
        | AppControls::Browser
        | AppControls::Firefox
        | AppControls::Illustrator
        | AppControls::Figma
        // Added by `add_games_profiles`, not as an application.
        | AppControls::Games => &[],
    }
}

/// A profile of the application the user already has is completed, never
/// overwritten: its key would win over `default_profile`, and its choices are
/// theirs.
fn add_controls(
    device: &mut DeviceConfig,
    app: &AppFunctions,
    default_profile: &AppProfileKey,
    aliases: &AppAliases,
) {
    let ring = &mut device.action_ring.per_app;
    let has_ring = ring.keys().any(|key| app.applies_to_profile(key, aliases));
    let mut profiles: Vec<AppProfileKey> = device
        .per_app_bindings
        .keys()
        .chain(ring.keys())
        .filter(|key| app.applies_to_profile(key, aliases))
        .cloned()
        .collect();
    // A profile shared by several applications is needed beside those of single
    // ones, which leave the others without controls.
    let adds_shared =
        aliases.for_profile_key(default_profile).is_some() && !profiles.contains(default_profile);
    if profiles.is_empty() || adds_shared {
        profiles.push(default_profile.clone());
    }
    for profile in profiles {
        if !has_ring || (adds_shared && profile == *default_profile) {
            let mut layout = device.action_ring.default.clone();
            layout.slots.extend((app.starter_set)());
            device.action_ring.per_app.insert(profile.clone(), layout);
        }
        let buttons = device.per_app_bindings.entry(profile).or_default();
        for (button, action) in (app.mouse_controls)() {
            buttons.entry(button).or_insert(action);
        }
    }
}

/// Only a wheel that is still as an earlier version set it up is changed.
fn replace_zooming_wheel(device: &mut DeviceConfig, aliases: &AppAliases) {
    let zooming = ThumbwheelPreset::BrushSizeOrValue.pair();
    let scrolling = ThumbwheelPreset::BrushSizeOrScroll.pair();
    for (key, buttons) in &mut device.per_app_bindings {
        if photoshop::APP.applies_to_profile(key, aliases)
            && buttons.get(&ButtonId::ThumbwheelScrollUp) == Some(&zooming.forward)
            && buttons.get(&ButtonId::ThumbwheelScrollDown) == Some(&zooming.backward)
        {
            buttons.insert(ButtonId::ThumbwheelScrollUp, scrolling.forward.clone());
            buttons.insert(ButtonId::ThumbwheelScrollDown, scrolling.backward.clone());
        }
    }
}
