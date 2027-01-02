//! Actions Ring configuration vocabulary.
//!
//! The ring is host-side UI: a trigger opens an eight-position layout and the
//! agent executes the selected action. The types live beside [`Action`] because
//! they are persisted directly in `config.toml` and shared by the agent and GUI.

use std::collections::BTreeMap;

use nutype::nutype;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::Action;
use crate::app::{AppAliases, AppContext, AppId, AppProfileKey, overlay_for, profile_key_for};
use crate::config::default_true;

mod icon;

pub use icon::ActionRingIcon;

/// Variant names are part of the TOML schema and must remain stable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ActionRingSlot {
    /// Twelve o'clock.
    Top,
    /// Between top and right.
    TopRight,
    /// Three o'clock.
    Right,
    /// Between right and bottom.
    BottomRight,
    /// Six o'clock.
    Bottom,
    /// Between bottom and left.
    BottomLeft,
    /// Nine o'clock.
    Left,
    /// Between left and top.
    TopLeft,
}

impl ActionRingSlot {
    /// All ring positions in clockwise display order.
    pub const ALL: [Self; 8] = [
        Self::Top,
        Self::TopRight,
        Self::Right,
        Self::BottomRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::Left,
        Self::TopLeft,
    ];

    /// Unit vector from the ring's centre to this slot, with positive Y
    /// pointing **down** — the screen convention both GPUI frontends draw in,
    /// not the mathematical one.
    #[must_use]
    pub fn unit_offset(self) -> (f32, f32) {
        let diagonal = std::f32::consts::FRAC_1_SQRT_2;
        match self {
            Self::Top => (0.0, -1.0),
            Self::TopRight => (diagonal, -diagonal),
            Self::Right => (1.0, 0.0),
            Self::BottomRight => (diagonal, diagonal),
            Self::Bottom => (0.0, 1.0),
            Self::BottomLeft => (-diagonal, diagonal),
            Self::Left => (-1.0, 0.0),
            Self::TopLeft => (-diagonal, -diagonal),
        }
    }

    /// `(x, y)` uses the same down-pointing Y as [`Self::unit_offset`]. A zero
    /// vector has no direction and reads as `Right`.
    #[must_use]
    pub fn toward(x: f32, y: f32) -> Self {
        // Clockwise on screen from Right, one slot per 45°.
        const CLOCKWISE: [ActionRingSlot; 8] = [
            ActionRingSlot::Right,
            ActionRingSlot::BottomRight,
            ActionRingSlot::Bottom,
            ActionRingSlot::BottomLeft,
            ActionRingSlot::Left,
            ActionRingSlot::TopLeft,
            ActionRingSlot::Top,
            ActionRingSlot::TopRight,
        ];
        let eighths = (y.atan2(x) / std::f32::consts::FRAC_PI_4).round();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a rounded angle in eighths of a turn is an integer in -4..=4"
        )]
        let index = (eighths as i32).rem_euclid(8) as usize;
        CLOCKWISE[index]
    }

    /// Top-left corner of this slot's `slot_size` box on a square `canvas`, all in
    /// the caller's own units.
    #[must_use]
    pub fn placement(self, canvas: f32, radius: f32, slot_size: f32) -> (f32, f32) {
        let (x, y) = self.unit_offset();
        (
            canvas / 2.0 + x * radius - slot_size / 2.0,
            canvas / 2.0 + y * radius - slot_size / 2.0,
        )
    }

    /// Stable display index matching [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Top => 0,
            Self::TopRight => 1,
            Self::Right => 2,
            Self::BottomRight => 3,
            Self::Bottom => 4,
            Self::BottomLeft => 5,
            Self::Left => 6,
            Self::TopLeft => 7,
        }
    }
}

/// Why an [`Action`] cannot be placed in an Actions Ring slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum RingActionError {
    /// Empty slots are represented by an absent map entry, not `Action::None`.
    #[error("Do Nothing is represented by an empty Actions Ring slot")]
    EmptyAction,
    /// A ring cannot recursively open itself.
    #[error("Show Actions Ring cannot be assigned inside an Actions Ring")]
    RecursiveTrigger,
}

/// Construction and deserialization reject actions that would make the ring's
/// state ambiguous (`None`) or recursively invoke another ring
/// (`ShowActionsRing`).
#[nutype(
    validate(with = validate_ring_action, error = RingActionError),
    derive(Clone, Debug, PartialEq, Eq, Hash, AsRef, TryFrom, Into, Serialize, Deserialize),
)]
pub struct RingAction(Action);

impl RingAction {
    /// Validate and wrap an ordinary action for placement in a ring.
    pub fn new(action: Action) -> Result<Self, RingActionError> {
        Self::try_new(action)
    }

    /// The action the agent should execute when this slot is activated.
    #[must_use]
    pub fn action(&self) -> &Action {
        self.as_ref()
    }

    /// Consume the wrapper and return its action.
    #[must_use]
    pub fn into_action(self) -> Action {
        self.into_inner()
    }
}

fn validate_ring_action(action: &Action) -> Result<(), RingActionError> {
    match action {
        Action::None => Err(RingActionError::EmptyAction),
        Action::ShowActionsRing => Err(RingActionError::RecursiveTrigger),
        _ => Ok(()),
    }
}

/// Keeping the action and optional presentation icon in one value makes an
/// orphan icon impossible: clearing a slot removes the complete entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionRingEntry {
    action: RingAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<ActionRingIcon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

impl ActionRingEntry {
    /// Create a slot with its action-derived icon and label.
    #[must_use]
    pub const fn new(action: RingAction) -> Self {
        Self {
            action,
            icon: None,
            label: None,
        }
    }

    /// Create a slot with its own icon and label, where `None` keeps the
    /// action-derived one.
    #[must_use]
    pub const fn presented(
        action: RingAction,
        icon: Option<ActionRingIcon>,
        label: Option<String>,
    ) -> Self {
        Self {
            action,
            icon,
            label,
        }
    }

    /// Executable action for this slot.
    #[must_use]
    pub fn action(&self) -> &Action {
        self.action.action()
    }

    /// User-selected icon, or `None` to derive it from [`Self::action`].
    #[must_use]
    pub const fn custom_icon(&self) -> Option<ActionRingIcon> {
        self.icon
    }

    /// `None` derives one from [`Self::action`]. Free text: the overlay's
    /// localization pass returns unknown keys verbatim, so user labels render as
    /// written.
    #[must_use]
    pub fn custom_label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// Consume the entry into its action, custom icon, and custom label.
    #[must_use]
    pub fn into_parts(self) -> (Action, Option<ActionRingIcon>, Option<String>) {
        (self.action.into_action(), self.icon, self.label)
    }

    fn replace_action(&mut self, action: RingAction) {
        self.action = action;
    }

    fn set_icon(&mut self, icon: Option<ActionRingIcon>) {
        self.icon = icon;
    }

    fn set_label(&mut self, label: Option<String>) {
        self.label = label;
    }
}

/// A named set of actions that takes one slot of the ring and opens a ring of its
/// own. Its entries are actions only, so folders do not nest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionRingFolder {
    icon: Option<ActionRingIcon>,
    label: Option<String>,
    /// Populated positions inside the folder. An empty folder is allowed: it is
    /// what a new one looks like before anything is put in it.
    pub slots: BTreeMap<ActionRingSlot, ActionRingEntry>,
}

impl ActionRingFolder {
    /// Create a folder with its own icon and label, where `None` keeps the
    /// folder glyph and the localized word for a folder.
    #[must_use]
    pub const fn presented(
        icon: Option<ActionRingIcon>,
        label: Option<String>,
        slots: BTreeMap<ActionRingSlot, ActionRingEntry>,
    ) -> Self {
        Self { icon, label, slots }
    }

    /// User-selected icon, or `None` for the folder glyph.
    #[must_use]
    pub const fn custom_icon(&self) -> Option<ActionRingIcon> {
        self.icon
    }

    /// The icon the folder is drawn with.
    #[must_use]
    pub fn icon(&self) -> ActionRingIcon {
        self.icon.unwrap_or(ActionRingIcon::Folder)
    }

    /// User-written name, or `None` for the localized word for a folder.
    #[must_use]
    pub fn custom_label(&self) -> Option<&str> {
        self.label.as_deref()
    }
}

/// What one slot of the ring holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawRingItem", into = "RawRingItem")]
pub enum ActionRingItem {
    /// Choosing the slot runs an action.
    Action(ActionRingEntry),
    /// Choosing the slot opens a folder.
    Folder(ActionRingFolder),
}

impl ActionRingItem {
    /// The action entry, unless the slot holds a folder.
    #[must_use]
    pub const fn as_action(&self) -> Option<&ActionRingEntry> {
        match self {
            Self::Action(entry) => Some(entry),
            Self::Folder(_) => None,
        }
    }

    /// The folder, unless the slot holds an action.
    #[must_use]
    pub const fn as_folder(&self) -> Option<&ActionRingFolder> {
        match self {
            Self::Action(_) => None,
            Self::Folder(folder) => Some(folder),
        }
    }
}

impl From<ActionRingEntry> for ActionRingItem {
    fn from(entry: ActionRingEntry) -> Self {
        Self::Action(entry)
    }
}

impl From<ActionRingFolder> for ActionRingItem {
    fn from(folder: ActionRingFolder) -> Self {
        Self::Folder(folder)
    }
}

/// Why a slot of `config.toml` is neither an action nor a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
enum RingItemError {
    #[error("an Actions Ring slot needs an `action` or a `folder`")]
    Neither,
    #[error("an Actions Ring slot holds an `action` or a `folder`, not both")]
    Both,
}

/// The table a slot is written as. An action keeps the form it had before
/// folders existed.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRingItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    action: Option<RingAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<ActionRingIcon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder: Option<BTreeMap<ActionRingSlot, ActionRingEntry>>,
}

impl TryFrom<RawRingItem> for ActionRingItem {
    type Error = RingItemError;

    fn try_from(raw: RawRingItem) -> Result<Self, Self::Error> {
        let RawRingItem {
            action,
            icon,
            label,
            folder,
        } = raw;
        match (action, folder) {
            (Some(action), None) => Ok(Self::Action(ActionRingEntry {
                action,
                icon,
                label,
            })),
            (None, Some(slots)) => Ok(Self::Folder(ActionRingFolder { icon, label, slots })),
            (None, None) => Err(RingItemError::Neither),
            (Some(_), Some(_)) => Err(RingItemError::Both),
        }
    }
}

impl From<ActionRingItem> for RawRingItem {
    fn from(item: ActionRingItem) -> Self {
        match item {
            ActionRingItem::Action(ActionRingEntry {
                action,
                icon,
                label,
            }) => Self {
                action: Some(action),
                icon,
                label,
                folder: None,
            },
            ActionRingItem::Folder(ActionRingFolder { icon, label, slots }) => Self {
                action: None,
                icon,
                label,
                folder: Some(slots),
            },
        }
    }
}

/// Where an action sits: in the ring itself, or in the folder at one of the
/// ring's slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActionRingPosition {
    /// The ring slot of the folder, or `None` for the ring itself.
    pub folder: Option<ActionRingSlot>,
    /// The slot within that folder or ring.
    pub slot: ActionRingSlot,
}

impl From<ActionRingSlot> for ActionRingPosition {
    fn from(slot: ActionRingSlot) -> Self {
        Self { folder: None, slot }
    }
}

/// What the eight fixed ring positions hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionRingLayout {
    /// Populated ring positions. An absent key is an intentionally empty slot.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<ActionRingSlot, ActionRingItem>,
}

impl ActionRingLayout {
    /// The folder at `slot`, if the slot holds one.
    #[must_use]
    pub fn folder(&self, slot: ActionRingSlot) -> Option<&ActionRingFolder> {
        self.slots.get(&slot)?.as_folder()
    }

    /// The action at `position`, if there is one.
    #[must_use]
    pub fn entry(&self, position: impl Into<ActionRingPosition>) -> Option<&ActionRingEntry> {
        let ActionRingPosition { folder, slot } = position.into();
        match folder {
            Some(folder) => self.folder(folder)?.slots.get(&slot),
            None => self.slots.get(&slot)?.as_action(),
        }
    }

    fn entry_mut(&mut self, position: ActionRingPosition) -> Option<&mut ActionRingEntry> {
        let ActionRingPosition { folder, slot } = position;
        match folder {
            Some(folder) => self.folder_mut(folder)?.slots.get_mut(&slot),
            None => match self.slots.get_mut(&slot)? {
                ActionRingItem::Action(entry) => Some(entry),
                ActionRingItem::Folder(_) => None,
            },
        }
    }

    fn folder_mut(&mut self, slot: ActionRingSlot) -> Option<&mut ActionRingFolder> {
        match self.slots.get_mut(&slot)? {
            ActionRingItem::Folder(folder) => Some(folder),
            ActionRingItem::Action(_) => None,
        }
    }

    /// Put a complete entry at `position`, replacing what was there. A position in
    /// a folder that does not exist is ignored.
    pub fn place(&mut self, position: impl Into<ActionRingPosition>, entry: ActionRingEntry) {
        let ActionRingPosition { folder, slot } = position.into();
        match folder {
            Some(folder) => {
                if let Some(folder) = self.folder_mut(folder) {
                    folder.slots.insert(slot, entry);
                }
            }
            None => {
                self.slots.insert(slot, entry.into());
            }
        }
    }

    /// Replace or clear a position while preserving its custom icon when replaced.
    /// Clearing a ring slot that holds a folder removes the folder.
    pub fn set_action(
        &mut self,
        position: impl Into<ActionRingPosition>,
        action: Option<RingAction>,
    ) {
        let position = position.into();
        match action {
            Some(action) => {
                if let Some(entry) = self.entry_mut(position) {
                    entry.replace_action(action);
                } else {
                    self.place(position, ActionRingEntry::new(action));
                }
            }
            None => match position.folder {
                Some(folder) => {
                    if let Some(folder) = self.folder_mut(folder) {
                        folder.slots.remove(&position.slot);
                    }
                }
                None => {
                    self.slots.remove(&position.slot);
                }
            },
        }
    }

    /// Set a custom icon for a populated position, folders included. Empty
    /// positions remain empty.
    pub fn set_icon(
        &mut self,
        position: impl Into<ActionRingPosition>,
        icon: Option<ActionRingIcon>,
    ) {
        let position = position.into();
        if let Some(entry) = self.entry_mut(position) {
            entry.set_icon(icon);
        } else if position.folder.is_none()
            && let Some(folder) = self.folder_mut(position.slot)
        {
            folder.icon = icon;
        }
    }

    /// Set a custom label for a populated position, folders included. Empty
    /// positions remain empty.
    pub fn set_label(&mut self, position: impl Into<ActionRingPosition>, label: Option<String>) {
        let position = position.into();
        if let Some(entry) = self.entry_mut(position) {
            entry.set_label(label);
        } else if position.folder.is_none()
            && let Some(folder) = self.folder_mut(position.slot)
        {
            folder.label = label;
        }
    }

    /// Turn `slot` into a folder. An action already there becomes the folder's
    /// first entry, and a folder stays as it is.
    pub fn make_folder(&mut self, slot: ActionRingSlot) {
        let slots = match self.slots.remove(&slot) {
            Some(folder @ ActionRingItem::Folder(_)) => {
                self.slots.insert(slot, folder);
                return;
            }
            Some(ActionRingItem::Action(entry)) => BTreeMap::from([(ActionRingSlot::Top, entry)]),
            None => BTreeMap::new(),
        };
        self.slots.insert(
            slot,
            ActionRingItem::Folder(ActionRingFolder {
                slots,
                ..ActionRingFolder::default()
            }),
        );
    }
}

impl Default for ActionRingLayout {
    #[expect(
        clippy::expect_used,
        reason = "the built-in ring actions are statically known to satisfy RingAction's invariant"
    )]
    fn default() -> Self {
        use ActionRingSlot as Slot;

        let actions = [
            (Slot::Top, Action::Cut),
            (Slot::TopRight, Action::Copy),
            (Slot::Right, Action::Paste),
            (Slot::BottomRight, Action::BrowserForward),
            (Slot::Bottom, Action::PlayPause),
            (Slot::BottomLeft, Action::BrowserBack),
            (Slot::Left, Action::Undo),
            (Slot::TopLeft, Action::Redo),
        ];
        let slots = actions
            .into_iter()
            .map(|(slot, action)| {
                (
                    slot,
                    ActionRingEntry::new(
                        RingAction::new(action).expect("default ring actions must be valid"),
                    )
                    .into(),
                )
            })
            .collect();
        Self { slots }
    }
}

/// The core stores the semantic choice; the overlay owns the geometry each size
/// maps to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionRingSize {
    /// A tighter ring, for a hand that barely moves the mouse.
    Small,
    /// The standard ring.
    #[default]
    Medium,
    /// A wider ring with larger slots.
    Large,
}

impl ActionRingSize {
    /// Every size, smallest first: the order the settings offer them.
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];
}

/// Per-device Actions Ring settings and application-specific layouts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionRingConfig {
    /// Whether `ShowActionsRing` opens this device's ring.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Whether ring hover and activation transitions play device haptics.
    #[serde(default = "default_true")]
    pub haptics: bool,
    /// How large the ring is drawn.
    #[serde(default)]
    pub size: ActionRingSize,
    /// Layout used when the foreground application has no override.
    #[serde(default)]
    pub default: ActionRingLayout,
    /// Complete layout overrides keyed by application profile selector.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub per_app: BTreeMap<AppProfileKey, ActionRingLayout>,
}

impl Default for ActionRingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            haptics: true,
            size: ActionRingSize::default(),
            default: ActionRingLayout::default(),
            per_app: BTreeMap::new(),
        }
    }
}

impl ActionRingConfig {
    /// Whether this value can be omitted from `config.toml`.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    /// `per_app` takes the same selectors as `per_app_bindings` and is matched
    /// the same way ([`overlay_for`]).
    #[must_use]
    pub fn effective_layout(
        &self,
        aliases: &AppAliases,
        app_id: Option<&AppId>,
    ) -> ActionRingLayout {
        app_id
            .and_then(|app| overlay_for(&self.per_app, aliases, AppContext::Foreground(app)))
            .cloned()
            .unwrap_or_else(|| self.default.clone())
    }

    /// The `per_app` key [`Self::effective_layout`] resolves `app` to.
    #[must_use]
    pub fn profile_for<'a>(
        &'a self,
        aliases: &AppAliases,
        app: &AppId,
    ) -> Option<&'a AppProfileKey> {
        profile_key_for(&self.per_app, aliases, app)
    }

    /// What an editor that addresses `key` shows. Unlike
    /// [`Self::effective_layout`], no other key's layout stands in, because the
    /// first edit creates `key`'s layout from the default, and the editor must
    /// show the layout that edit changes.
    #[must_use]
    pub fn profile_layout(&self, key: Option<&AppProfileKey>) -> ActionRingLayout {
        key.and_then(|key| self.per_app.get(key))
            .cloned()
            .unwrap_or_else(|| self.default.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(layout: &ActionRingLayout, slot: ActionRingSlot) -> &ActionRingEntry {
        layout.entry(slot).expect("the slot holds an action")
    }

    fn ring_action(action: Action) -> RingAction {
        RingAction::new(action).expect("a valid ring action")
    }

    const fn in_folder(folder: ActionRingSlot, slot: ActionRingSlot) -> ActionRingPosition {
        ActionRingPosition {
            folder: Some(folder),
            slot,
        }
    }

    #[test]
    fn a_folder_roundtrips_beside_plain_actions() {
        let mut layout = ActionRingLayout::default();
        layout.make_folder(ActionRingSlot::Right);
        layout.set_label(ActionRingSlot::Right, Some("Nodes".to_string()));
        layout.set_icon(ActionRingSlot::Right, Some(ActionRingIcon::Star));
        layout.set_action(
            in_folder(ActionRingSlot::Right, ActionRingSlot::Left),
            Some(ring_action(Action::CustomShortcut(
                "Alt+S".parse().expect("a valid chord"),
            ))),
        );
        layout.set_label(
            in_folder(ActionRingSlot::Right, ActionRingSlot::Left),
            Some("Serial node".to_string()),
        );
        // An empty folder has to survive a save as well.
        layout.set_action(ActionRingSlot::Left, None);
        layout.make_folder(ActionRingSlot::Left);

        let encoded = toml::to_string(&layout).expect("could not serialize a folder");
        let decoded: ActionRingLayout =
            toml::from_str(&encoded).expect("could not deserialize a folder");
        assert_eq!(decoded, layout);
        let folder = decoded.folder(ActionRingSlot::Right).expect("a folder");
        assert_eq!(folder.custom_label(), Some("Nodes"));
        assert_eq!(folder.icon(), ActionRingIcon::Star);
        assert_eq!(
            folder.slots[&ActionRingSlot::Top].action(),
            &Action::Paste,
            "the action the folder replaced is its first entry"
        );
        assert_eq!(
            decoded
                .entry(in_folder(ActionRingSlot::Right, ActionRingSlot::Left))
                .and_then(ActionRingEntry::custom_label),
            Some("Serial node")
        );
    }

    #[test]
    fn a_layout_without_folders_is_written_as_before() {
        let text = "[slots]\nTop = { action = \"Copy\", icon = \"Keyboard\", label = \"Mine\" }\n";
        let layout: ActionRingLayout = toml::from_str(text).expect("a plain layout");
        let encoded = toml::to_string(&layout).expect("could not serialize the layout");
        assert_eq!(
            encoded,
            "[slots.Top]\naction = \"Copy\"\nicon = \"Keyboard\"\nlabel = \"Mine\"\n"
        );
    }

    #[test]
    fn a_slot_is_an_action_or_a_folder_but_not_both_neither_or_nested() {
        for (slot, reason) in [
            ("label = \"Mine\"", "needs an `action` or a `folder`"),
            (
                "action = \"Copy\"\nfolder = { Top = { action = \"Cut\" } }",
                "not both",
            ),
            ("folder = { Top = { folder = {} } }", "unknown field"),
            (
                "folder = { Top = { action = \"ShowActionsRing\" } }",
                "inside an Actions Ring",
            ),
        ] {
            let error = match toml::from_str::<ActionRingItem>(slot) {
                Ok(item) => panic!("{slot} must be rejected, got {item:?}"),
                Err(error) => error.to_string(),
            };
            assert!(error.contains(reason), "{slot}: {error}");
        }
    }

    #[test]
    fn edits_reach_only_the_position_they_name() {
        let mut layout = ActionRingLayout::default();
        layout.make_folder(ActionRingSlot::Top);
        let before = layout.clone();
        layout.make_folder(ActionRingSlot::Top);
        assert_eq!(layout, before, "a folder is not wrapped in another");

        layout.set_action(
            in_folder(ActionRingSlot::Top, ActionRingSlot::Bottom),
            Some(ring_action(Action::NewTab)),
        );
        assert_eq!(
            entry(&layout, ActionRingSlot::Bottom).action(),
            &Action::PlayPause,
            "the ring's own bottom slot"
        );
        layout.set_action(in_folder(ActionRingSlot::Top, ActionRingSlot::Top), None);
        let folder = layout.folder(ActionRingSlot::Top).expect("still a folder");
        assert_eq!(folder.slots.len(), 1);

        // Right holds an action, so there is no folder to put anything in.
        let before = layout.clone();
        layout.set_action(
            in_folder(ActionRingSlot::Right, ActionRingSlot::Top),
            Some(ring_action(Action::NewTab)),
        );
        assert_eq!(layout, before);

        layout.set_action(ActionRingSlot::Top, None);
        assert!(!layout.slots.contains_key(&ActionRingSlot::Top));
    }

    #[test]
    fn default_layout_populates_every_position() {
        let layout = ActionRingLayout::default();
        assert_eq!(layout.slots.len(), ActionRingSlot::ALL.len());
        assert!(
            ActionRingSlot::ALL
                .iter()
                .all(|slot| layout.slots.contains_key(slot))
        );
    }

    #[test]
    fn each_slot_owns_the_sector_around_its_own_direction() {
        for slot in ActionRingSlot::ALL {
            let (x, y) = slot.unit_offset();
            assert_eq!(ActionRingSlot::toward(x, y), slot);
        }
        // Sector edges sit 22.5° either side of a slot, with Y pointing down.
        let at = |degrees: f32| {
            let radians = degrees.to_radians();
            ActionRingSlot::toward(radians.cos(), radians.sin())
        };
        assert_eq!(at(22.0), ActionRingSlot::Right);
        assert_eq!(at(23.0), ActionRingSlot::BottomRight);
        assert_eq!(at(-22.0), ActionRingSlot::Right);
        assert_eq!(at(-23.0), ActionRingSlot::TopRight);
        // Either side of the wrap from +180° to -180°.
        assert_eq!(at(179.0), ActionRingSlot::Left);
        assert_eq!(at(-179.0), ActionRingSlot::Left);
        assert_eq!(at(-158.0), ActionRingSlot::Left);
        assert_eq!(at(-157.0), ActionRingSlot::TopLeft);
    }

    #[test]
    fn ring_size_is_a_snake_case_key_that_defaults_to_medium() {
        let config: ActionRingConfig =
            toml::from_str("size = \"large\"").expect("could not parse ring size");
        assert_eq!(config.size, ActionRingSize::Large);
        let config: ActionRingConfig = toml::from_str("").expect("could not parse empty ring");
        assert_eq!(config.size, ActionRingSize::Medium);
    }

    #[test]
    fn invalid_ring_actions_are_rejected() {
        assert_eq!(
            RingAction::new(Action::None),
            Err(RingActionError::EmptyAction)
        );
        assert_eq!(
            RingAction::new(Action::ShowActionsRing),
            Err(RingActionError::RecursiveTrigger)
        );
    }

    #[test]
    fn ring_action_serializes_like_the_wrapped_action() {
        #[derive(Serialize)]
        struct Wrapper {
            action: RingAction,
        }

        let action = RingAction::new(Action::Copy).expect("copy must be a valid ring action");
        let encoded =
            toml::to_string(&Wrapper { action }).expect("could not serialize ring action");
        assert_eq!(encoded, "action = \"Copy\"\n");
    }

    #[test]
    fn custom_labels_roundtrip_and_survive_action_replacement() {
        let mut layout: ActionRingLayout = toml::from_str(
            r#"
            [slots]
            Top = { action = "Copy", label = "Copy Invoice" }
            "#,
        )
        .expect("could not deserialize labelled layout");
        assert_eq!(
            entry(&layout, ActionRingSlot::Top).custom_label(),
            Some("Copy Invoice")
        );

        let encoded = toml::to_string(&layout).expect("could not serialize labelled layout");
        let decoded = toml::from_str::<ActionRingLayout>(&encoded)
            .expect("could not deserialize labelled layout");
        assert_eq!(decoded, layout);

        layout.set_action(
            ActionRingSlot::Top,
            Some(RingAction::new(Action::Paste).expect("paste must be a valid ring action")),
        );
        assert_eq!(
            entry(&layout, ActionRingSlot::Top).custom_label(),
            Some("Copy Invoice")
        );
    }

    #[test]
    fn unlabelled_entries_serialize_without_a_label_key() {
        let layout = ActionRingLayout::default();
        let encoded = toml::to_string(&layout).expect("could not serialize ring layout");
        assert!(!encoded.contains("label"));
    }

    #[test]
    fn clearing_a_slot_cannot_leave_an_orphan_icon() {
        let mut layout = ActionRingLayout::default();
        layout.set_icon(ActionRingSlot::Top, Some(ActionRingIcon::Keyboard));
        layout.set_action(ActionRingSlot::Top, None);
        assert!(!layout.slots.contains_key(&ActionRingSlot::Top));
    }

    #[test]
    fn custom_icons_roundtrip_without_changing_slot_actions() {
        let mut layout = ActionRingLayout::default();
        layout.set_icon(ActionRingSlot::Top, Some(ActionRingIcon::Keyboard));
        let encoded = toml::to_string(&layout).expect("could not serialize ring layout");
        let decoded = toml::from_str::<ActionRingLayout>(&encoded)
            .expect("could not deserialize ring layout");
        assert_eq!(decoded, layout);
        assert_eq!(entry(&decoded, ActionRingSlot::Top).action(), &Action::Cut);
        assert_eq!(
            entry(&decoded, ActionRingSlot::Top).custom_icon(),
            Some(ActionRingIcon::Keyboard)
        );
    }

    #[test]
    fn documented_inline_slots_deserialize() {
        let layout = toml::from_str::<ActionRingLayout>(
            r#"
[slots]
Top = { action = "Copy", icon = "Keyboard" }
Bottom = { action = { CustomShortcut = "Cmd+Shift+P" } }
"#,
        )
        .expect("documented ring layout failed");
        assert_eq!(entry(&layout, ActionRingSlot::Top).action(), &Action::Copy);
        assert_eq!(
            entry(&layout, ActionRingSlot::Top).custom_icon(),
            Some(ActionRingIcon::Keyboard)
        );
        assert!(matches!(
            entry(&layout, ActionRingSlot::Bottom).action(),
            Action::CustomShortcut(_)
        ));
    }

    #[test]
    fn recursive_action_fails_deserialization() {
        // A bare `"ShowActionsRing"` is not a TOML document, so the slot has to
        // be deserialized the way config.toml stores it — otherwise the parse
        // fails on syntax and never reaches the recursion guard.
        let error = match toml::from_str::<ActionRingItem>("action = \"ShowActionsRing\"") {
            Ok(entry) => panic!("a ring slot must not recursively open the ring, got {entry:?}"),
            Err(error) => error,
        };
        assert!(
            error
                .to_string()
                .contains(&RingActionError::RecursiveTrigger.to_string()),
            "expected the recursion guard to reject the slot, got: {error}"
        );
    }

    #[test]
    fn app_layout_replaces_the_default_layout() {
        let mut config = ActionRingConfig::default();
        let safari = ActionRingLayout {
            slots: BTreeMap::from([(
                ActionRingSlot::Top,
                ActionRingEntry::new(
                    RingAction::new(Action::NewTab).expect("new tab must be a valid ring action"),
                )
                .into(),
            )]),
        };
        config
            .per_app
            .insert("com.apple.Safari".into(), safari.clone());

        let aliases = AppAliases::default();
        assert_eq!(
            config.effective_layout(&aliases, Some(&"com.apple.Safari".into())),
            safari
        );
        assert_eq!(
            config.effective_layout(&aliases, Some(&"other".into())),
            config.default
        );
        assert_eq!(
            config.profile_for(&aliases, &"com.apple.Safari".into()),
            Some(&"com.apple.Safari".into())
        );
        assert_eq!(config.profile_for(&aliases, &"other".into()), None);
    }

    #[test]
    fn a_ring_layout_keyed_by_executable_survives_a_versioned_install_path() {
        let mut config = ActionRingConfig::default();
        let sharex = ActionRingLayout {
            slots: BTreeMap::from([(
                ActionRingSlot::Top,
                ActionRingEntry::new(
                    RingAction::new(Action::Copy).expect("copy must be a valid ring action"),
                )
                .into(),
            )]),
        };
        config
            .per_app
            .insert("exe:sharex.exe".into(), sharex.clone());

        // The same selector `per_app_bindings` honours: a Store app's path
        // changes with every update, its executable name does not.
        let aliases = AppAliases::default();
        assert_eq!(
            config.effective_layout(
                &aliases,
                Some(&r"c:\program files\windowsapps\sharex_17.1_x64\sharex.exe".into())
            ),
            sharex
        );
        assert_eq!(
            config.effective_layout(&aliases, Some(&"com.getsharex.exe".into())),
            config.default,
            "a bundle id is never reinterpreted as an executable"
        );
    }

    #[test]
    fn an_editor_sees_only_the_layout_saved_under_its_key() {
        #[derive(Deserialize)]
        struct Apps {
            apps: AppAliases,
        }
        let Apps { apps } = toml::from_str(concat!(
            "[apps.sharex]\n",
            "macos = \"sharex-id\"\nlinux = \"sharex-id\"\nwindows = \"sharex-id\"\n",
        ))
        .expect("alias table");
        let top = |action| ActionRingLayout {
            slots: BTreeMap::from([(
                ActionRingSlot::Top,
                ActionRingEntry::new(RingAction::new(action).expect("a valid ring action")).into(),
            )]),
        };
        let (copy, paste) = (top(Action::Copy), top(Action::Paste));
        let mut config = ActionRingConfig::default();
        config.per_app.insert("exe:sharex.exe".into(), copy.clone());
        config.per_app.insert("app:sharex".into(), paste.clone());
        let path = r"c:\tools\sharex.exe";

        // The application in front takes another key's layout when its own
        // key has none ...
        assert_eq!(config.effective_layout(&apps, Some(&path.into())), copy);
        assert_eq!(
            config.effective_layout(&apps, Some(&"sharex-id".into())),
            paste
        );
        // ... but an editor shows what its first edit would start from.
        assert_eq!(config.profile_layout(Some(&path.into())), config.default);
        assert_eq!(
            config.profile_layout(Some(&"sharex-id".into())),
            config.default
        );
        assert_eq!(config.profile_layout(Some(&"exe:sharex.exe".into())), copy);
        assert_eq!(config.profile_layout(Some(&"app:sharex".into())), paste);
        assert_eq!(config.profile_layout(None), config.default);
    }
}
