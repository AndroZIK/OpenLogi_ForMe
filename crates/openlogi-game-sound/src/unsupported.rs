//! Platforms without a way to listen to one program.

use openlogi_core::app::ProcessId;

use crate::{GameSoundError, Stop};

pub(crate) const SUPPORTED: bool = false;

pub(crate) fn capture(
    _process: ProcessId,
    stop: &Stop,
    _on_samples: impl FnMut(&[f32]),
) -> Result<(), GameSoundError> {
    if stop.requested() {
        return Ok(());
    }
    Err(GameSoundError::Unsupported)
}
