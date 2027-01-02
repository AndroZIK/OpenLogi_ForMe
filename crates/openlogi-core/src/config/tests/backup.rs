//! Settings backups: the round trip, files that are not backups, and replacing the config with one.

use std::io;

use super::*;

fn toml_of(config: &Config) -> String {
    toml::to_string_pretty(config).expect("serialize")
}

#[test]
fn a_backup_returns_every_documented_setting() {
    let body = include_str!("../../../../../docs/config.example.toml");
    let config: Config = toml::from_str(body).expect("documented config must parse");
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("my settings.toml");

    config.write_backup(&path).expect("write backup");
    let restored = Config::read_backup(&path).expect("read backup");

    assert_eq!(toml_of(&restored), toml_of(&config));
    assert_eq!(
        fs::read_dir(dir.path()).expect("list").count(),
        1,
        "nothing but the backup is left in the user's folder"
    );
}

#[test]
fn an_old_backup_migrates_like_an_old_config() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("old.toml");
    fs::write(
        &path,
        "schema_version = 4\nselected_device = \"direct:046d:c08d:unit:6be9d300\"\n",
    )
    .expect("write old backup");

    let restored = Config::read_backup(&path).expect("read old backup");

    assert_eq!(restored.schema_version, SCHEMA_VERSION);
    assert_eq!(
        restored.selected_device().map(ConfigKey::as_str),
        Some("unit:6be9d300")
    );
}

#[test]
fn files_that_are_not_backups_are_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("chosen");

    assert!(
        matches!(
            Config::read_backup(&path),
            Err(RestoreError::Unreadable(error)) if error.kind() == io::ErrorKind::NotFound
        ),
        "a missing file must not read as default settings"
    );
    for bytes in [
        b"".as_slice(),
        b"[package]\nname = \"other\"\n",
        b"schema_version = 0\n",
        b"schema_version = 13\nunknown = true\n",
        b"\x89PNG\xff\xfe",
    ] {
        fs::write(&path, bytes).expect("write file");
        assert!(
            matches!(Config::read_backup(&path), Err(RestoreError::NotABackup(_))),
            "{bytes:?}"
        );
    }
    let newer = SCHEMA_VERSION + 1;
    fs::write(&path, format!("schema_version = {newer}\nfuture = 1\n")).expect("write file");
    assert!(
        matches!(Config::read_backup(&path), Err(RestoreError::Newer { found }) if found == newer)
    );
}

#[test]
fn replacing_keeps_the_previous_file_and_allows_further_saves() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("config.toml");
    let mut restored = Config {
        selected_device: Some(ConfigKey::legacy_model("restored")),
        ..Config::default()
    };

    // An unreadable config is exactly when a backup is needed.
    for (round, previous) in [b"not = [toml".as_slice(), b"\xff\xfe broken"]
        .into_iter()
        .enumerate()
    {
        fs::write(&path, previous).expect("write previous");
        let mut file = ConfigFile::replace(&path, &restored).expect("replace");

        assert_eq!(
            fs::read(config_backup_path(&path, 1)).expect("read backup"),
            previous,
            "round {round}"
        );
        assert_eq!(
            Config::load_from_path(&path)
                .expect("load")
                .selected_device(),
            restored.selected_device()
        );
        restored.app_settings.smooth_scroll = !restored.app_settings.smooth_scroll;
        file.save(&restored).expect("save after replacing");
        assert_eq!(
            fs::read(config_backup_path(&path, 1)).expect("read backup"),
            previous,
            "a later save leaves the copy made before restoring"
        );
    }
}

#[test]
fn replacing_creates_a_missing_config_and_respects_the_lock() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("new").join("config.toml");
    ConfigFile::replace(&path, &Config::default()).expect("create");
    let before = fs::read(&path).expect("read created");

    let lock = fs::File::open(path.with_added_extension("lock")).expect("open lock");
    lock.lock().expect("hold lock");
    let error = ConfigFile::replace(&path, &Config::default()).expect_err("locked");

    assert!(
        matches!(error, ConfigError::Write { source, .. } if source.kind() == io::ErrorKind::WouldBlock)
    );
    assert_eq!(fs::read(&path).expect("read"), before);
    assert!(!config_backup_path(&path, 1).exists());
}
