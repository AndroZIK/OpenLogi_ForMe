//! Adobe Illustrator's menu commands.

use serde::{Deserialize, Serialize};

/// A command that Illustrator gives no shortcut, or one that not every keyboard
/// layout can type.
///
/// Variant names are persisted in TOML and declaration order is part of the
/// agent IPC wire format, so variants are append-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, strum::VariantArray)]
pub enum IllustratorCommand {
    /// Pathfinder > Unite, expanded.
    Unite,
    /// Pathfinder > Minus Front, expanded.
    MinusFront,
    /// Pathfinder > Intersect, expanded.
    Intersect,
    /// Pathfinder > Exclude, expanded.
    Exclude,
    /// Pathfinder > Divide, expanded.
    Divide,
    /// Object > Path > Outline Stroke.
    OutlineStroke,
    /// Object > Expand Appearance.
    ExpandAppearance,
    /// Object > Clipping Mask > Release.
    ReleaseClippingMask,
    /// Object > Arrange > Bring to Front.
    BringToFront,
    /// Object > Arrange > Bring Forward.
    BringForward,
    /// Object > Arrange > Send Backward.
    SendBackward,
    /// Object > Arrange > Send to Back.
    SendToBack,
    /// Object > Align > Horizontal Align Left.
    AlignLeft,
    /// Object > Align > Horizontal Align Center.
    AlignHorizontalCenter,
    /// Object > Align > Horizontal Align Right.
    AlignRight,
    /// Object > Align > Vertical Align Top.
    AlignTop,
    /// Object > Align > Vertical Align Center.
    AlignVerticalCenter,
    /// Object > Align > Vertical Align Bottom.
    AlignBottom,
    /// Object > Lock > Selection.
    Lock,
    /// Object > Unlock All.
    UnlockAll,
    /// Object > Hide > Selection.
    Hide,
    /// Object > Show All.
    ShowAll,
}

impl IllustratorCommand {
    /// Every command, in declaration order.
    pub const ALL: &'static [Self] = <Self as strum::VariantArray>::VARIANTS;

    /// The English name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unite => "Unite",
            Self::MinusFront => "Minus Front",
            Self::Intersect => "Intersect",
            Self::Exclude => "Exclude",
            Self::Divide => "Divide",
            Self::OutlineStroke => "Outline Stroke",
            Self::ExpandAppearance => "Expand Appearance",
            Self::ReleaseClippingMask => "Release Clipping Mask",
            Self::BringToFront => "Bring to Front",
            Self::BringForward => "Bring Forward",
            Self::SendBackward => "Send Backward",
            Self::SendToBack => "Send to Back",
            Self::AlignLeft => "Align Left",
            Self::AlignHorizontalCenter => "Align Horizontal Centers",
            Self::AlignRight => "Align Right",
            Self::AlignTop => "Align Top",
            Self::AlignVerticalCenter => "Align Vertical Centers",
            Self::AlignBottom => "Align Bottom",
            Self::Lock => "Lock Selection",
            Self::UnlockAll => "Unlock All",
            Self::Hide => "Hide Selection",
            Self::ShowAll => "Show All",
        }
    }

    /// The catalog key of the localized name.
    #[must_use]
    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Unite => "illustrator.unite",
            Self::MinusFront => "illustrator.minus_front",
            Self::Intersect => "illustrator.intersect",
            Self::Exclude => "illustrator.exclude",
            Self::Divide => "illustrator.divide",
            Self::OutlineStroke => "illustrator.outline_stroke",
            Self::ExpandAppearance => "illustrator.expand_appearance",
            Self::ReleaseClippingMask => "illustrator.release_clipping_mask",
            Self::BringToFront => "illustrator.bring_to_front",
            Self::BringForward => "illustrator.bring_forward",
            Self::SendBackward => "illustrator.send_backward",
            Self::SendToBack => "illustrator.send_to_back",
            Self::AlignLeft => "illustrator.align_left",
            Self::AlignHorizontalCenter => "illustrator.align_horizontal_center",
            Self::AlignRight => "illustrator.align_right",
            Self::AlignTop => "illustrator.align_top",
            Self::AlignVerticalCenter => "illustrator.align_vertical_center",
            Self::AlignBottom => "illustrator.align_bottom",
            Self::Lock => "illustrator.lock",
            Self::UnlockAll => "illustrator.unlock_all",
            Self::Hide => "illustrator.hide",
            Self::ShowAll => "illustrator.show_all",
        }
    }
}
