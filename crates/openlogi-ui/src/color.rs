//! Colors that do *not* flip with the OS appearance. They live here rather than in
//! either binary, because the overlay cannot depend on `openlogi-desktop`, and a
//! local copy is how the ring once drew a blue five degrees of hue off the brand.

use gpui::{Hsla, rgb};

/// Primary action / selection blue. The brand colour, identical in both
/// appearances.
pub const ACCENT_BLUE: u32 = 0x003b_82f6;

/// [`ACCENT_BLUE`] as an [`Hsla`], so callers stop re-`rgb()`-ing the constant.
#[must_use]
pub fn accent() -> Hsla {
    rgb(ACCENT_BLUE).into()
}

/// Marks what the pointer aims at in the Actions Ring. Purple rather than the brand
/// blue, because the ring follows the look of the one in Logi Options+.
#[must_use]
pub fn ring_accent() -> Hsla {
    rgb(0x0081_4efa).into()
}

/// The overlay's floating surfaces commit to fixed greys rather than follow a
/// theme, and each window picks its own lightness — but the shape of a grey is
/// one decision, kept here so the ring, the notices, and the key indicators
/// stop writing it out by hand (the `ui-neutral-owner` guard holds them to it).
/// The settings app never calls this: its greys come from the active theme.
#[must_use]
pub const fn neutral(lightness: f32, alpha: f32) -> Hsla {
    Hsla {
        h: 0.0,
        s: 0.0,
        l: lightness,
        a: alpha,
    }
}
