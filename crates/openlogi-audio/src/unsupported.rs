//! Platforms without an implementation yet: macOS, Linux, and the rest.

use openlogi_core::binding::AudioOutput;

use crate::AudioError;

pub(crate) const SUPPORTED: bool = false;

pub(crate) fn outputs() -> Result<Vec<AudioOutput>, AudioError> {
    Err(AudioError::Unsupported)
}

pub(crate) fn default_output_id() -> Result<Option<String>, AudioError> {
    Err(AudioError::Unsupported)
}

pub(crate) fn set_default_output(_id: &str) -> Result<(), AudioError> {
    Err(AudioError::Unsupported)
}
