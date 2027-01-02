//! The script that turns one of Photoshop's values, and the answers it gives.
//!
//! Scripting reaches everything this needs, so no plug-in has to be installed in
//! Photoshop.

use std::fmt::Write as _;

use openlogi_core::binding::PhotoshopAdjustment;
use thiserror::Error;

use super::SliderTurn;

/// An expression for a function that takes the job below.
const SCRIPT: &str = include_str!("photoshop_slider.js");

/// What the script calls `kind` and `key`: an adjustment layer and the setting in
/// it, or the property of an ordinary layer.
const fn target(adjustment: PhotoshopAdjustment) -> (&'static str, &'static str) {
    match adjustment {
        PhotoshopAdjustment::Exposure => ("exposure", "exposure"),
        PhotoshopAdjustment::Offset => ("exposure", "offset"),
        PhotoshopAdjustment::Gamma => ("exposure", "gammaCorrection"),
        PhotoshopAdjustment::Brightness => ("brightnessEvent", "brightness"),
        PhotoshopAdjustment::Contrast => ("brightnessEvent", "center"),
        PhotoshopAdjustment::Vibrance => ("vibrance", "vibrance"),
        PhotoshopAdjustment::Temperature => ("vibrance", "temperature"),
        PhotoshopAdjustment::Tint => ("vibrance", "tint"),
        PhotoshopAdjustment::Hue => ("hueSaturation", "hue"),
        PhotoshopAdjustment::Saturation => ("hueSaturation", "saturation"),
        PhotoshopAdjustment::Lightness => ("hueSaturation", "lightness"),
        PhotoshopAdjustment::CyanRed => ("colorBalance", "0"),
        PhotoshopAdjustment::MagentaGreen => ("colorBalance", "1"),
        PhotoshopAdjustment::YellowBlue => ("colorBalance", "2"),
        PhotoshopAdjustment::LayerOpacity => ("layer", "opacity"),
        PhotoshopAdjustment::LayerFill => ("layer", "fillOpacity"),
        PhotoshopAdjustment::Clarity => ("clarity", "clarity"),
        PhotoshopAdjustment::Dehaze => ("clarity", "dehaze"),
        PhotoshopAdjustment::Grain => ("grainAdjustment", "grainAmount"),
        PhotoshopAdjustment::Highlights => ("light", "highlights"),
        PhotoshopAdjustment::Shadows => ("light", "shadows"),
        PhotoshopAdjustment::Whites => ("light", "whites"),
        PhotoshopAdjustment::Blacks => ("light", "blacks"),
    }
}

/// Why Photoshop changed nothing.
#[derive(Debug, PartialEq, Eq, Error)]
pub(super) enum SliderError {
    #[error("no document is open")]
    NoDocument,
    /// Such as an adjustment this version does not know, or a locked layer.
    #[error("Photoshop refused: {0}")]
    Refused(String),
    #[error("an answer of an unknown form: {0:?}")]
    Unknown(String),
}

/// What the script said last, which it is told again the next time.
#[derive(Default)]
pub(super) struct SliderMemo(String);

impl SliderMemo {
    /// The whole script for one turn.
    pub(super) fn script(&self, turn: SliderTurn) -> String {
        let scale = turn.adjustment.scale();
        let (kind, key) = target(turn.adjustment);
        let mut script = SCRIPT.to_owned();
        let _ = write!(
            script,
            "({{kind: \"{kind}\", key: \"{key}\", steps: {steps}, step: {step}, min: {min}, \
             max: {max}, continues: {continues}, memo: \"{memo}\"}});",
            steps = turn.steps,
            step = scale.step,
            min = scale.min,
            max = scale.max,
            continues = turn.continues,
            memo = self.0,
        );
        script
    }

    /// The value in hundredths.
    pub(super) fn answer(&mut self, answer: &str) -> Result<i32, SliderError> {
        if answer.is_empty() {
            return Err(SliderError::NoDocument);
        }
        if let Some(reason) = answer.strip_prefix('!') {
            return Err(SliderError::Refused(reason.to_owned()));
        }
        let unknown = || SliderError::Unknown(answer.to_owned());
        let (value, memo) = answer.split_once('|').ok_or_else(unknown)?;
        let value = value.parse().map_err(|_| unknown())?;
        // It becomes part of the next script.
        if !memo
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || ":.-".contains(letter))
        {
            return Err(unknown());
        }
        memo.clone_into(&mut self.0);
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(adjustment: PhotoshopAdjustment) -> SliderTurn {
        SliderTurn {
            adjustment,
            steps: -3,
            continues: true,
        }
    }

    #[test]
    fn the_script_is_told_what_to_turn() {
        let mut memo = SliderMemo::default();
        let script = memo.script(turn(PhotoshopAdjustment::Contrast));
        assert!(
            script.ends_with(
                "})\n({kind: \"brightnessEvent\", key: \"center\", steps: -3, step: 100, \
                 min: -5000, max: 10000, continues: true, memo: \"\"});"
            ),
            "{}",
            &script[script.len() - 200..]
        );
        assert_eq!(memo.answer("-300|1:7:brightnessEvent:1:4:0:-3"), Ok(-300));
        assert!(
            memo.script(turn(PhotoshopAdjustment::Contrast))
                .ends_with("memo: \"1:7:brightnessEvent:1:4:0:-3\"});")
        );
    }

    /// Anything else would be run by Photoshop with the next turn.
    #[test]
    fn a_memo_cannot_bring_code_along() {
        let mut memo = SliderMemo::default();
        let answer = "5|\"}); alert(1); ({memo: \"";
        assert_eq!(
            memo.answer(answer),
            Err(SliderError::Unknown(answer.to_owned()))
        );
        assert!(
            memo.script(turn(PhotoshopAdjustment::Hue))
                .ends_with("memo: \"\"});")
        );
    }

    #[test]
    fn a_refusal_keeps_its_reason() {
        let mut memo = SliderMemo::default();
        assert_eq!(memo.answer(""), Err(SliderError::NoDocument));
        assert_eq!(
            memo.answer("!Error: locked | layer"),
            Err(SliderError::Refused("Error: locked | layer".to_owned()))
        );
        assert_eq!(
            memo.answer("undefined"),
            Err(SliderError::Unknown("undefined".to_owned()))
        );
    }

    /// Every kind and key has to exist in the script.
    #[test]
    fn the_script_knows_every_adjustment() {
        for &adjustment in PhotoshopAdjustment::ALL {
            let (kind, key) = target(adjustment);
            let Some(settings) = SCRIPT
                .split_once(&format!("        {kind}: {{"))
                .and_then(|(_, rest)| rest.split_once('}'))
                .map(|(settings, _)| settings)
            else {
                assert_eq!(kind, "layer", "{adjustment:?}");
                continue;
            };
            assert!(settings.contains(&format!(" {key}: ")), "{adjustment:?}");
        }
    }
}
