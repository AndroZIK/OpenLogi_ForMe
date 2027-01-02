//! Values that are turned while the Actions Ring stays open.

use serde::{Deserialize, Serialize};

/// A value that the wheel turns while the pointer rests on it on the Actions
/// Ring. [`Action::slider`](super::Action::slider) decides which actions have one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingSlider {
    /// A value of the selected layer in Adobe Photoshop.
    Photoshop(PhotoshopAdjustment),
    /// The volume of the program the ring was opened over.
    ActiveAppVolume,
}

/// A value of Adobe Photoshop that a slider on the Actions Ring changes.
///
/// All but the layer's own opacity and fill belong to an adjustment layer, so the picture itself
/// is never altered. Variant names are persisted in TOML and declaration order
/// is part of the agent IPC wire format, so variants are append-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, strum::VariantArray)]
pub enum PhotoshopAdjustment {
    /// Exposure, in stops.
    Exposure,
    /// Exposure's offset, which moves the shadows most.
    Offset,
    /// Exposure's gamma correction.
    Gamma,
    /// Brightness of Brightness/Contrast.
    Brightness,
    /// Contrast of Brightness/Contrast.
    Contrast,
    /// Vibrance.
    Vibrance,
    /// Color temperature of Color and Vibrance.
    Temperature,
    /// Tint of Color and Vibrance.
    Tint,
    /// Master hue of Hue/Saturation.
    Hue,
    /// Master saturation of Hue/Saturation.
    Saturation,
    /// Master lightness of Hue/Saturation.
    Lightness,
    /// Cyan to red in the midtones of Color Balance.
    CyanRed,
    /// Magenta to green in the midtones of Color Balance.
    MagentaGreen,
    /// Yellow to blue in the midtones of Color Balance.
    YellowBlue,
    /// Opacity of the selected layer.
    LayerOpacity,
    /// Fill opacity of the selected layer.
    LayerFill,
    /// Clarity of Clarity and Dehaze.
    Clarity,
    /// Dehaze of Clarity and Dehaze.
    Dehaze,
    /// Amount of Grain.
    Grain,
    /// Highlights of Light.
    Highlights,
    /// Shadows of Light.
    Shadows,
    /// Whites of Light.
    Whites,
    /// Blacks of Light.
    Blacks,
}

/// The values a [`PhotoshopAdjustment`] can take, counted in hundredths so that
/// steps add up exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdjustmentScale {
    /// Smallest value Photoshop takes.
    pub min: i32,
    /// Largest value Photoshop takes.
    pub max: i32,
    /// The value that changes nothing.
    pub neutral: i32,
    /// One step of the wheel.
    pub step: i32,
    /// How many of the two decimals are shown.
    pub decimals: usize,
    /// Whether values above zero are written with a plus sign.
    pub signed: bool,
    /// The values at the two ends of a drawn slider. Narrower than what
    /// Photoshop takes where nobody goes that far.
    pub shown: (i32, i32),
}

impl AdjustmentScale {
    const fn whole(min: i32, max: i32) -> Self {
        Self {
            min: min * 100,
            max: max * 100,
            neutral: 0,
            step: 100,
            decimals: 0,
            signed: true,
            shown: (min * 100, max * 100),
        }
    }

    const fn percent() -> Self {
        Self {
            neutral: 100 * 100,
            signed: false,
            ..Self::whole(0, 100)
        }
    }

    /// How a value is written on the ring.
    #[must_use]
    pub fn text(&self, hundredths: i32) -> String {
        let value = f64::from(hundredths) / 100.0;
        let decimals = self.decimals;
        if self.signed && hundredths > 0 {
            format!("+{value:.decimals$}")
        } else {
            format!("{value:.decimals$}")
        }
    }

    /// Where a value stands on the drawn slider, from 0 to 100.
    #[must_use]
    pub fn level(&self, hundredths: i32) -> u8 {
        let (low, high) = self.shown;
        let value = hundredths.clamp(low, high) - low;
        u8::try_from(value * 100 / (high - low)).unwrap_or(100)
    }
}

impl PhotoshopAdjustment {
    /// Every adjustment, in the order the settings offer them.
    pub const ALL: &'static [Self] = <Self as strum::VariantArray>::VARIANTS;

    /// The values it can take.
    #[must_use]
    pub const fn scale(self) -> AdjustmentScale {
        match self {
            Self::Exposure => AdjustmentScale {
                min: -2000,
                max: 2000,
                step: 5,
                decimals: 2,
                shown: (-500, 500),
                ..AdjustmentScale::whole(0, 0)
            },
            Self::Offset => AdjustmentScale {
                min: -50,
                max: 50,
                step: 1,
                decimals: 2,
                shown: (-50, 50),
                ..AdjustmentScale::whole(0, 0)
            },
            Self::Gamma => AdjustmentScale {
                min: 1,
                max: 999,
                neutral: 100,
                step: 2,
                decimals: 2,
                signed: false,
                shown: (0, 200),
            },
            Self::Brightness => AdjustmentScale::whole(-150, 150),
            Self::Contrast => AdjustmentScale::whole(-50, 100),
            Self::Hue => AdjustmentScale::whole(-180, 180),
            Self::Vibrance
            | Self::Temperature
            | Self::Tint
            | Self::Saturation
            | Self::Lightness
            | Self::CyanRed
            | Self::MagentaGreen
            | Self::YellowBlue
            | Self::Clarity
            | Self::Dehaze
            | Self::Highlights
            | Self::Shadows
            | Self::Whites
            | Self::Blacks => AdjustmentScale::whole(-100, 100),
            Self::Grain => AdjustmentScale {
                signed: false,
                ..AdjustmentScale::whole(0, 100)
            },
            Self::LayerOpacity | Self::LayerFill => AdjustmentScale::percent(),
        }
    }

    /// English name, which stands in for an untranslated one.
    #[must_use]
    pub const fn label(self) -> &'static str {
        self.names().0
    }

    /// Key of the localized name.
    #[must_use]
    pub const fn translation_key(self) -> &'static str {
        self.names().1
    }

    const fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Exposure => ("Exposure", "adjustments.exposure"),
            Self::Offset => ("Offset", "adjustments.offset"),
            Self::Gamma => ("Gamma", "adjustments.gamma"),
            Self::Brightness => ("Brightness", "adjustments.brightness"),
            Self::Contrast => ("Contrast", "adjustments.contrast"),
            Self::Vibrance => ("Vibrance", "adjustments.vibrance"),
            Self::Temperature => ("Temperature", "adjustments.temperature"),
            Self::Tint => ("Tint", "adjustments.tint"),
            Self::Hue => ("Hue", "adjustments.hue"),
            Self::Saturation => ("Saturation", "adjustments.saturation"),
            Self::Lightness => ("Lightness", "adjustments.lightness"),
            Self::CyanRed => ("Cyan to Red", "adjustments.cyan_red"),
            Self::MagentaGreen => ("Magenta to Green", "adjustments.magenta_green"),
            Self::YellowBlue => ("Yellow to Blue", "adjustments.yellow_blue"),
            Self::LayerOpacity => ("Layer Opacity", "adjustments.layer_opacity"),
            Self::LayerFill => ("Layer Fill", "adjustments.layer_fill"),
            Self::Clarity => ("Clarity", "adjustments.clarity"),
            Self::Dehaze => ("Dehaze", "adjustments.dehaze"),
            Self::Grain => ("Grain", "adjustments.grain"),
            Self::Highlights => ("Highlights", "adjustments.highlights"),
            Self::Shadows => ("Shadows", "adjustments.shadows"),
            Self::Whites => ("Whites", "adjustments.whites"),
            Self::Blacks => ("Blacks", "adjustments.blacks"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scale_is_reachable_from_its_neutral_value() {
        for &adjustment in PhotoshopAdjustment::ALL {
            let scale = adjustment.scale();
            assert!(
                (scale.min..=scale.max).contains(&scale.neutral),
                "{adjustment:?}"
            );
            assert!(scale.step > 0, "{adjustment:?}");
            assert!(scale.shown.0 < scale.shown.1, "{adjustment:?}");
            assert_eq!(scale.level(scale.min), 0, "{adjustment:?}");
            assert_eq!(scale.level(scale.max), 100, "{adjustment:?}");
        }
    }

    #[test]
    fn values_are_written_as_photoshop_shows_them() {
        let text = |adjustment: PhotoshopAdjustment, value| adjustment.scale().text(value);
        assert_eq!(text(PhotoshopAdjustment::Exposure, 35), "+0.35");
        assert_eq!(text(PhotoshopAdjustment::Exposure, -105), "-1.05");
        assert_eq!(text(PhotoshopAdjustment::Gamma, 102), "1.02");
        assert_eq!(text(PhotoshopAdjustment::Contrast, 1200), "+12");
        assert_eq!(text(PhotoshopAdjustment::Contrast, 0), "0");
        assert_eq!(text(PhotoshopAdjustment::LayerOpacity, 10_000), "100");
    }

    #[test]
    fn the_neutral_exposure_stands_in_the_middle() {
        assert_eq!(PhotoshopAdjustment::Exposure.scale().level(0), 50);
        assert_eq!(PhotoshopAdjustment::LayerFill.scale().level(2500), 25);
    }
}
