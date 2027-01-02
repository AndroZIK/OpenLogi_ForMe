//! Settings backups: one file the user keeps, holding the whole configuration.
//!
//! A backup is a `config.toml` under another name. It carries its
//! `schema_version`, so a later build migrates an old backup the way it migrates
//! an old config.

use std::path::Path;
use std::{fs, io};

use thiserror::Error;

use super::file::parse_config;
use super::{Config, ConfigError, SCHEMA_VERSION};
use crate::fs::write_atomic;

/// Why a file cannot be used as a settings backup. Nothing has changed yet when
/// one of these is returned.
#[derive(Debug, Error)]
pub enum RestoreError {
    /// The file could not be read from disk.
    #[error("could not read the settings backup: {0}")]
    Unreadable(#[source] io::Error),
    /// The file is something other than an OpenLogi configuration, or a damaged one.
    #[error("not a settings backup: {0}")]
    NotABackup(#[source] ConfigError),
    /// A newer build wrote the file in a schema this one does not know.
    #[error("the settings backup uses schema_version {found}, newer than this build supports")]
    Newer {
        /// The schema version the file declares.
        found: u32,
    },
}

impl Config {
    /// Write every setting to `path`, replacing a file already there. Blocks on
    /// the disk.
    pub fn write_backup(&self, path: &Path) -> Result<(), ConfigError> {
        let body = toml::to_string_pretty(self)?;
        write_atomic(path, body.as_bytes(), Some(0o600)).map_err(|source| ConfigError::Write {
            path: path.to_path_buf(),
            source,
        })
    }

    /// Read a file written by [`Self::write_backup`], or any `config.toml`.
    /// Unlike [`Self::load_from_path`], a missing file is an error: defaults
    /// must never stand in for the settings the user asked to get back. Blocks
    /// on the disk.
    pub fn read_backup(path: &Path) -> Result<Self, RestoreError> {
        let source = fs::read_to_string(path).map_err(|source| {
            if source.kind() == io::ErrorKind::InvalidData {
                RestoreError::NotABackup(ConfigError::Read {
                    path: path.to_path_buf(),
                    source,
                })
            } else {
                RestoreError::Unreadable(source)
            }
        })?;
        match parse_config(path, &source) {
            Ok((config, _)) => Ok(config),
            Err(ConfigError::UnsupportedSchemaVersion { found, .. }) if found > SCHEMA_VERSION => {
                Err(RestoreError::Newer { found })
            }
            Err(error) => Err(RestoreError::NotABackup(error)),
        }
    }
}
