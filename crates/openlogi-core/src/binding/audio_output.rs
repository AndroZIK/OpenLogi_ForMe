use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A sound output device, as the operating system names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioOutput {
    /// The system's identifier of the device. A reinstalled driver gives the
    /// device a new one, so [`Self::name`] is kept to find it again.
    pub id: String,
    /// The name the system shows, such as `Headphones (USB Audio)`.
    pub name: String,
}

impl AudioOutput {
    /// The name without the adapter Windows adds in brackets.
    #[must_use]
    pub fn short_name(&self) -> &str {
        match self.name.split_once(" (") {
            Some((short, _)) if !short.trim().is_empty() => short.trim(),
            _ => &self.name,
        }
    }
}

/// Why a list of devices cannot be switched between.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum AudioOutputsError {
    /// There is no device to switch to.
    #[error("at least one sound output is needed")]
    Empty,
}

/// The devices one action switches between: at least one, each listed once.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Vec<AudioOutput>", into = "Vec<AudioOutput>")]
pub struct AudioOutputs(Vec<AudioOutput>);

impl AudioOutputs {
    /// Keep the first of any devices that share an identifier.
    pub fn new(outputs: Vec<AudioOutput>) -> Result<Self, AudioOutputsError> {
        let mut unique: Vec<AudioOutput> = Vec::with_capacity(outputs.len());
        for output in outputs {
            if unique.iter().all(|known| known.id != output.id) {
                unique.push(output);
            }
        }
        if unique.is_empty() {
            return Err(AudioOutputsError::Empty);
        }
        Ok(Self(unique))
    }

    /// The devices, in the order they take turns.
    #[must_use]
    pub fn as_slice(&self) -> &[AudioOutput] {
        &self.0
    }

    /// The devices' names. Short ones, unless two devices would read the same.
    #[must_use]
    pub fn label(&self) -> String {
        let ambiguous = self.0.iter().enumerate().any(|(index, output)| {
            self.0[..index]
                .iter()
                .any(|other| other.short_name() == output.short_name())
        });
        self.0
            .iter()
            .map(|output| {
                if ambiguous {
                    output.name.as_str()
                } else {
                    output.short_name()
                }
            })
            .collect::<Vec<_>>()
            .join(" ↔ ")
    }
}

impl TryFrom<Vec<AudioOutput>> for AudioOutputs {
    type Error = AudioOutputsError;

    fn try_from(outputs: Vec<AudioOutput>) -> Result<Self, Self::Error> {
        Self::new(outputs)
    }
}

impl From<AudioOutputs> for Vec<AudioOutput> {
    fn from(outputs: AudioOutputs) -> Self {
        outputs.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::Action;

    fn output(id: &str, name: &str) -> AudioOutput {
        AudioOutput {
            id: id.into(),
            name: name.into(),
        }
    }

    #[test]
    fn label_uses_short_names_until_two_read_the_same() {
        let label = |outputs: &[AudioOutput]| {
            AudioOutputs::new(outputs.to_vec())
                .expect("the list is not empty")
                .label()
        };
        let headphones = output("a", "Headphones (USB Audio)");
        let monitor = output("b", "DELL U2720Q (NVIDIA High Definition Audio)");
        assert_eq!(label(std::slice::from_ref(&headphones)), "Headphones");
        assert_eq!(
            label(&[headphones.clone(), monitor]),
            "Headphones ↔ DELL U2720Q"
        );
        assert_eq!(
            label(&[headphones, output("c", "Headphones (Bluetooth)")]),
            "Headphones (USB Audio) ↔ Headphones (Bluetooth)"
        );
        assert_eq!(label(&[output("d", "(no name)")]), "(no name)");
    }

    #[test]
    fn action_round_trips_through_toml_and_refuses_an_empty_list() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Slot {
            action: Action,
        }
        let outputs = AudioOutputs::new(vec![
            output("{0.0.0.00000000}.{a}", "Headphones (USB Audio)"),
            output("{0.0.0.00000000}.{b}", "Monitor"),
            output("{0.0.0.00000000}.{a}", "Listed twice"),
        ])
        .expect("the list is not empty");
        assert_eq!(outputs.as_slice().len(), 2);
        let slot = Slot {
            action: Action::SwitchAudioOutput(outputs),
        };
        let text = toml::to_string(&slot).expect("the action serializes");
        assert_eq!(toml::from_str::<Slot>(&text), Ok(slot), "{text}");
        toml::from_str::<Slot>("action = { SwitchAudioOutput = [] }")
            .expect_err("an empty list has nothing to switch to");
    }
}
