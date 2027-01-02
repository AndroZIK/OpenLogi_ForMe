//! Restoring a settings backup: what it replaces, what it tells the agent, and what it refuses to lose.

use super::*;
use crate::services::ipc::Command;
use openlogi_core::config::{ConfigFile, ConfigRevision};

fn file_backed(
    path: &std::path::Path,
) -> (
    AppState,
    tokio::sync::mpsc::UnboundedReceiver<crate::services::ipc::Command>,
) {
    let (config, file) = ConfigFile::load_from_path(path).unwrap();
    let (commands, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    let state = AppState::new(Sources {
        persistence: ConfigPersistence::UserFile(file),
        ..Sources::in_memory(config, &AssetResolver::new(), commands)
    });
    assert!(matches!(receiver.try_recv(), Ok(Command::LoadConfig(_))));
    (state, receiver)
}

fn revision_on_disk(path: &std::path::Path) -> ConfigRevision {
    ConfigRevision::of(&std::fs::read_to_string(path).unwrap())
}

#[test]
fn a_restored_backup_replaces_the_file_the_state_and_the_agents_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(openlogi_core::paths::CONFIG_FILE);
    let (mut state, mut receiver) = file_backed(&path);
    let _ = state.commit_smooth_scroll(true);
    let backup = state.settings_to_back_up().unwrap();
    let _ = state.commit_smooth_scroll(false);
    let _ = state.commit_lock_key_notifications(false);
    while receiver.try_recv().is_ok() {}

    let restored = state.restore_settings(&path, backup).unwrap();

    assert!(restored.events.contains(&StateEvent::SettingsChanged));
    assert!(state.app_settings().smooth_scroll);
    assert!(state.app_settings().lock_key_notifications);
    assert!(
        Config::load_from_path(&path)
            .unwrap()
            .app_settings
            .smooth_scroll
    );
    let Ok(Command::ReloadConfig(reload)) = receiver.try_recv() else {
        panic!("the agent must load the restored file");
    };
    assert_eq!(reload.revision, revision_on_disk(&path));

    let _ = state.commit_animate_desktop_switch(false);
    assert_eq!(state.config_issue(), None, "later saves do not conflict");

    let undone = state
        .restore_settings(&path, restored.previous.unwrap())
        .unwrap();
    assert!(!state.app_settings().smooth_scroll);
    assert!(!state.app_settings().lock_key_notifications);
    assert!(undone.previous.unwrap().app_settings.smooth_scroll);
}

#[test]
fn a_restore_works_when_the_config_could_not_be_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(openlogi_core::paths::CONFIG_FILE);
    std::fs::write(&path, "damaged = [").unwrap();
    let (commands, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    let mut state = AppState::new(Sources {
        persistence: ConfigPersistence::ReadOnly("damaged".into()),
        ..Sources::in_memory(Config::default(), &AssetResolver::new(), commands)
    });
    assert!(
        state.settings_to_back_up().is_none(),
        "the defaults shown for a damaged file are not a backup"
    );
    let mut backup = Config::default();
    backup.app_settings.smooth_scroll = true;

    let restored = state.restore_settings(&path, backup).unwrap();

    assert!(restored.previous.is_none());
    assert_eq!(state.config_issue(), None);
    assert!(state.app_settings().smooth_scroll);
    assert!(matches!(receiver.try_recv(), Ok(Command::ReloadConfig(_))));
    let _ = state.commit_lock_key_notifications(false);
    assert!(
        !Config::load_from_path(&path)
            .unwrap()
            .app_settings
            .lock_key_notifications,
        "settings can be saved again"
    );
}

#[test]
fn a_restore_that_cannot_be_written_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(openlogi_core::paths::CONFIG_FILE);
    let (mut state, mut receiver) = file_backed(&path);
    let _ = state.commit_smooth_scroll(true);
    while receiver.try_recv().is_ok() {}
    let before = revision_on_disk(&path);
    let lock = std::fs::File::open(path.with_added_extension("lock")).unwrap();
    lock.lock().unwrap();

    assert!(state.restore_settings(&path, Config::default()).is_err());

    assert!(state.app_settings().smooth_scroll);
    assert_eq!(revision_on_disk(&path), before);
    assert!(receiver.try_recv().is_err());
    assert_eq!(state.config_issue(), None);
}

#[test]
fn a_restore_keeps_the_device_on_screen_and_shows_its_restored_buttons() {
    let inventory = direct_inventory([0xa3, 0x93, 0xca, 0xe0].into());
    let (mut state, _receiver) =
        state_with_inventory(Config::default(), std::slice::from_ref(&inventory));
    let key = state
        .current_record()
        .and_then(DeviceRecord::persistent_config_key)
        .unwrap()
        .clone();
    let mut backup = Config::default();
    backup.set_selected_device(Some(ConfigKey::legacy_model("unit:00000001")));
    backup.edit_device(&key, |device| {
        device
            .bindings
            .insert(ButtonId::Back, Binding::Single(Action::Undo));
    });

    let restored = state
        .restore_settings(std::path::Path::new("unused"), backup)
        .unwrap();

    assert!(restored.events.contains(&StateEvent::BindingsChanged(
        state.current_record().unwrap().device_key()
    )));
    assert_eq!(state.config.selected_device(), Some(&key));
    assert_eq!(
        state.button_bindings().get(&ButtonId::Back),
        Some(&Action::Undo)
    );
}
