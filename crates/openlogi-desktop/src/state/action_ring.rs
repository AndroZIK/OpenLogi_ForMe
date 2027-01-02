use openlogi_core::app::AppProfileKey;
use openlogi_core::binding::{
    ActionRingConfig, ActionRingEntry, ActionRingIcon, ActionRingItem, ActionRingLayout,
    ActionRingPosition, ActionRingSize, ActionRingSlot, RingAction,
};

use super::events::StateEvents;
use super::{AppState, ConfigKey, DeviceRecord, StateEvent};

/// Which saved layout the Actions Ring editor edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionRingLayoutKey {
    device: ConfigKey,
    /// `None` is the device's default layout.
    app: Option<AppProfileKey>,
}

impl AppState {
    /// The layout open in the editor, unless the device keeps no settings.
    #[must_use]
    pub fn open_action_ring_layout(&self) -> Option<ActionRingLayoutKey> {
        let device = self.current_record()?.persistent_config_key()?.clone();
        Some(ActionRingLayoutKey {
            device,
            app: self.editing_action_ring_app().cloned(),
        })
    }

    /// Actions Ring settings for the active device, including its implicit
    /// default layout when nothing has been persisted yet.
    #[must_use]
    pub fn current_action_ring(&self) -> ActionRingConfig {
        self.current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .map_or_else(Default::default, |key| {
                self.config.device(key).action_ring.clone()
            })
    }

    /// Application profile open in the Actions Ring editor, or `None` for the
    /// default layout.
    #[must_use]
    pub fn editing_action_ring_app(&self) -> Option<&AppProfileKey> {
        let key = self
            .current_record()
            .and_then(DeviceRecord::persistent_config_key)?;
        self.action_ring_editing_apps.get(key)
    }

    /// This window-local choice is not persisted.
    pub fn set_editing_action_ring_app(&mut self, app: Option<AppProfileKey>) -> StateEvents {
        let events = self.for_current_device(StateEvent::BindingsChanged);
        let Some(key) = self
            .current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .cloned()
        else {
            return events;
        };
        if let Some(app) = app {
            self.action_ring_editing_apps.insert(key, app);
        } else {
            self.action_ring_editing_apps.remove(&key);
        }
        events
    }

    /// A key with no saved layout shows the default, which its first edit copies —
    /// never another key's layout that an alias or `exe:` key would apply to the
    /// same application.
    #[must_use]
    pub fn current_action_ring_layout(&self) -> ActionRingLayout {
        self.current_action_ring()
            .profile_layout(self.editing_action_ring_app())
    }

    /// Replace or clear one position in the open Actions Ring layout. Clearing a
    /// slot that holds a folder removes the folder.
    pub fn commit_action_ring_slot(
        &mut self,
        position: impl Into<ActionRingPosition>,
        action: Option<RingAction>,
    ) -> StateEvents {
        self.edit_action_ring_layout("Actions Ring slot", |layout| {
            layout.set_action(position, action);
        })
    }

    /// Turn a slot of the open layout into a folder, which keeps the slot's action.
    pub fn make_action_ring_folder(&mut self, slot: ActionRingSlot) -> StateEvents {
        self.edit_action_ring_layout("Actions Ring folder", |layout| {
            layout.make_folder(slot);
        })
    }

    /// A blank name restores the word for a folder.
    pub fn commit_action_ring_folder_name(
        &mut self,
        slot: ActionRingSlot,
        name: &str,
    ) -> StateEvents {
        let name = name.trim();
        let name = (!name.is_empty()).then(|| name.to_owned());
        self.edit_action_ring_layout("Actions Ring folder name", |layout| {
            layout.set_label(slot, name);
        })
    }

    /// Fill positions of the open layout, each with its own icon and label. One
    /// call is one save, however many slots it fills.
    pub fn commit_action_ring_entries<P: Into<ActionRingPosition>>(
        &mut self,
        entries: impl IntoIterator<Item = (P, ActionRingEntry)>,
    ) -> StateEvents {
        self.edit_action_ring_layout("Actions Ring slots", |layout| {
            for (position, entry) in entries {
                layout.place(position, entry);
            }
        })
    }

    /// Fill slots of the open layout with complete items, replacing what they
    /// held. One call is one save.
    pub fn commit_action_ring_items(
        &mut self,
        items: impl IntoIterator<Item = (ActionRingSlot, ActionRingItem)>,
    ) -> StateEvents {
        self.edit_action_ring_layout("Actions Ring slots", |layout| {
            layout.slots.extend(items);
        })
    }

    /// Whether the open layout has been saved, rather than standing in for a
    /// profile that has none yet.
    #[must_use]
    pub fn action_ring_layout_is_saved(&self) -> bool {
        self.editing_action_ring_app()
            .is_none_or(|app| self.current_action_ring().per_app.contains_key(app))
    }

    /// `None` restores the action-derived icon.
    pub fn commit_action_ring_icon(
        &mut self,
        position: impl Into<ActionRingPosition>,
        icon: Option<ActionRingIcon>,
    ) -> StateEvents {
        self.edit_action_ring_layout("Actions Ring icon", |layout| {
            layout.set_icon(position, icon);
        })
    }

    fn edit_action_ring_layout(
        &mut self,
        what: &str,
        edit: impl FnOnce(&mut ActionRingLayout),
    ) -> StateEvents {
        let events = self.for_current_device(StateEvent::BindingsChanged);
        let Some(key) = self
            .current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .cloned()
        else {
            return events;
        };
        let app = self.editing_action_ring_app().cloned();
        self.config.edit(|config| {
            let ring = &mut config.devices.entry(key).or_default().action_ring;
            let layout = match app {
                Some(app) => {
                    let inherited = ring.default.clone();
                    ring.per_app.entry(app).or_insert(inherited)
                }
                None => &mut ring.default,
            };
            edit(layout);
        });
        self.persist_and_reload(what);
        events
    }

    /// Restores live default inheritance while keeping the application's editor
    /// open.
    pub fn reset_action_ring_profile(
        &mut self,
        key: &ConfigKey,
        app: &AppProfileKey,
    ) -> StateEvents {
        self.clear_action_ring_profile(key, app);
        StateEvent::BindingsChanged(key.clone()).into()
    }

    /// Failed saves preserve the open editor.
    pub fn remove_action_ring_profile(
        &mut self,
        key: &ConfigKey,
        app: &AppProfileKey,
    ) -> StateEvents {
        if self.clear_action_ring_profile(key, app)
            && self
                .action_ring_editing_apps
                .get(key.as_str())
                .is_some_and(|selected| selected == app)
        {
            self.action_ring_editing_apps.remove(key.as_str());
        }
        StateEvent::BindingsChanged(key.clone()).into()
    }

    fn clear_action_ring_profile(&mut self, key: &ConfigKey, app: &AppProfileKey) -> bool {
        if !self
            .config
            .devices
            .get(key)
            .is_some_and(|device| device.action_ring.per_app.contains_key(app))
        {
            return true;
        }
        self.config.edit(|config| {
            if let Some(device) = config.devices.get_mut(key) {
                device.action_ring.per_app.remove(app);
            }
        });
        self.persist_and_reload("Actions Ring application profile")
    }

    /// Enable or disable the active device's Actions Ring.
    pub fn commit_action_ring_enabled(&mut self, enabled: bool) -> StateEvents {
        let events = self.for_current_device(StateEvent::BindingsChanged);
        let Some(key) = self
            .current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .cloned()
        else {
            return events;
        };
        self.config
            .edit(|config| config.edit_device(&key, |device| device.action_ring.enabled = enabled));
        self.persist_and_reload("Actions Ring enabled state");
        events
    }

    /// Enable or disable hover and activation haptics for the active ring.
    pub fn commit_action_ring_haptics(&mut self, enabled: bool) -> StateEvents {
        let events = self.for_current_device(StateEvent::BindingsChanged);
        let Some(key) = self
            .current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .cloned()
        else {
            return events;
        };
        self.config
            .edit(|config| config.edit_device(&key, |device| device.action_ring.haptics = enabled));
        self.persist_and_reload("Actions Ring haptics");
        events
    }

    /// Set how large the active device's ring is drawn.
    pub fn commit_action_ring_size(&mut self, size: ActionRingSize) -> StateEvents {
        let events = self.for_current_device(StateEvent::BindingsChanged);
        let Some(key) = self
            .current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .cloned()
        else {
            return events;
        };
        self.config
            .edit(|config| config.edit_device(&key, |device| device.action_ring.size = size));
        self.persist_and_reload("Actions Ring size");
        events
    }
}
