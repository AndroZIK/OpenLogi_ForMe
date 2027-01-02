//! The computer's sound output devices, and which of them plays.
//!
//! | Platform | Implementation |
//! |----------|----------------|
//! | Windows  | Core Audio lists the devices; `IPolicyConfig` changes the default one |
//! | macOS, Linux, others | none yet: [`SUPPORTED`] is `false` and every call fails with [`AudioError::Unsupported`] |
//!
//! Calls block for a few milliseconds while they ask the audio service.

use openlogi_core::binding::AudioOutput;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;

#[cfg(not(target_os = "windows"))]
mod unsupported;
#[cfg(not(target_os = "windows"))]
use unsupported as platform;

/// Whether this platform can list and switch sound outputs.
pub const SUPPORTED: bool = platform::SUPPORTED;

/// Why the sound outputs could not be listed or switched.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// This platform has no implementation.
    #[error("switching the sound output is not supported on this platform")]
    Unsupported,
    /// None of the devices to choose from is connected.
    #[error("no sound output to switch to is connected")]
    NotConnected,
    /// The audio service refused a call.
    #[cfg(target_os = "windows")]
    #[error("the Windows audio service failed: {0}")]
    Windows(#[from] ::windows::core::Error),
}

/// The connected output devices.
pub fn outputs() -> Result<Vec<AudioOutput>, AudioError> {
    platform::outputs()
}

/// Play sound through the next of `wanted` that is connected, or the next
/// connected device of any kind when `wanted` is empty, and return it.
pub fn switch_output(wanted: &[AudioOutput]) -> Result<AudioOutput, AudioError> {
    let connected = platform::outputs()?;
    let current = platform::default_output_id()?;
    let next = next_output(&connected, current.as_deref(), wanted)
        .ok_or(AudioError::NotConnected)?
        .clone();
    platform::set_default_output(&next.id)?;
    Ok(next)
}

/// When the current device is not among those to choose from, the first is next.
fn next_output<'a>(
    connected: &'a [AudioOutput],
    current: Option<&str>,
    wanted: &[AudioOutput],
) -> Option<&'a AudioOutput> {
    let candidates: Vec<&AudioOutput> = if wanted.is_empty() {
        connected.iter().collect()
    } else {
        wanted
            .iter()
            .filter_map(|wanted| find_connected(connected, wanted))
            .collect()
    };
    let next = candidates
        .iter()
        .position(|output| current == Some(output.id.as_str()))
        .map_or(0, |index| (index + 1) % candidates.len());
    candidates.get(next).copied()
}

/// A name stands in for an identifier that is gone only when it names one device.
fn find_connected<'a>(
    connected: &'a [AudioOutput],
    wanted: &AudioOutput,
) -> Option<&'a AudioOutput> {
    connected
        .iter()
        .find(|output| output.id == wanted.id)
        .or_else(|| {
            let mut named = connected.iter().filter(|output| output.name == wanted.name);
            named.next().filter(|_| named.next().is_none())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(id: &str, name: &str) -> AudioOutput {
        AudioOutput {
            id: id.into(),
            name: name.into(),
        }
    }

    fn next(
        connected: &[AudioOutput],
        current: Option<&str>,
        wanted: &[AudioOutput],
    ) -> Option<String> {
        next_output(connected, current, wanted).map(|output| output.id.clone())
    }

    #[test]
    fn chosen_devices_take_turns_and_others_are_left_out() {
        let (phones, monitor, tv) = (output("p", "P"), output("m", "M"), output("t", "T"));
        let connected = [tv, phones.clone(), monitor.clone()];
        let pair = [phones.clone(), monitor.clone()];
        assert_eq!(next(&connected, Some("p"), &pair).as_deref(), Some("m"));
        assert_eq!(next(&connected, Some("m"), &pair).as_deref(), Some("p"));
        assert_eq!(next(&connected, Some("t"), &pair).as_deref(), Some("p"));
        assert_eq!(next(&connected, None, &pair).as_deref(), Some("p"));
        let only_monitor = [monitor];
        for current in ["p", "m"] {
            assert_eq!(
                next(&connected, Some(current), &only_monitor).as_deref(),
                Some("m")
            );
        }
    }

    #[test]
    fn a_disconnected_device_is_skipped() {
        let (phones, monitor) = (output("p", "P"), output("m", "M"));
        let pair = [phones, monitor.clone()];
        let connected = [monitor, output("t", "T")];
        assert_eq!(next(&connected, Some("m"), &pair).as_deref(), Some("m"));
        assert_eq!(next(&connected[1..], Some("t"), &pair), None);
    }

    #[test]
    fn no_choice_goes_through_every_connected_device() {
        let connected = [output("a", "A"), output("b", "B"), output("c", "C")];
        assert_eq!(next(&connected, Some("a"), &[]).as_deref(), Some("b"));
        assert_eq!(next(&connected, Some("c"), &[]).as_deref(), Some("a"));
        assert_eq!(next(&[], None, &[]), None);
    }

    #[test]
    fn a_new_identifier_is_found_by_a_name_only_one_device_has() {
        let wanted = [output("old", "Headphones")];
        let connected = [output("m", "M"), output("new", "Headphones")];
        assert_eq!(next(&connected, Some("m"), &wanted).as_deref(), Some("new"));
        let twins = [output("x", "Headphones"), output("y", "Headphones")];
        assert_eq!(next(&twins, None, &wanted), None);
    }
}
