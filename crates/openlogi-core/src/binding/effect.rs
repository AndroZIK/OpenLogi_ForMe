//! The `openlogi-inject` backends care about *mechanism*, not about one variant
//! per user-facing behaviour, so each backend matches on ~10-variant [`Effect`]
//! instead of re-deriving the full [`Action`] vocabulary three times.
//!
//! [`Shortcut`], [`MediaKey`], and [`NativeAction`] are semantic, not
//! mechanical: the same named shortcut is not the same chord on every OS
//! (`BrowserBack` is ⌘\[ on macOS, Alt+Left on Linux, and a dedicated
//! virtual key with no modifier on Windows), so each backend owns its own
//! lookup table from these enums to its platform's key/API. The
//! exhaustiveness check on those enums is what keeps all three backends
//! honest when a variant is added — a backend that forgets a case fails to
//! compile rather than silently no-op-ing.

use super::action::{Action, WorkflowStep};
use super::audio_output::AudioOutput;
use super::illustrator::IllustratorCommand;
use super::key_combo::KeyCombo;

/// What firing an [`Action`] should do, independent of platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect<'a> {
    /// Suppress the input entirely: no OS event at all.
    None,
    /// Synthesise a physical mouse button click.
    Click(MouseButton),
    /// Fire a named shortcut.
    Shortcut(Shortcut),
    /// Press an already-resolved keyboard chord.
    Key(&'a KeyCombo),
    /// A user-recorded chord whose output is held by a lifecycle-aware
    /// runtime. A one-shot executor treats this as [`Effect::Key`] so direct
    /// dispatch remains balanced when no matching release can arrive.
    ///
    /// [`Action::HoldShortcut`] and [`Action::TapKeyHoldingModifiers`] both
    /// degrade to the same balanced chord tap here, so which keys are held lives
    /// in [`Action::held_chord`] rather than in this IR.
    HeldKey(&'a KeyCombo),
    /// Synthesise one scroll tick; each backend applies its own tick magnitude.
    Scroll(ScrollDirection),
    /// Step the focused value field, or the brush when none is focused. In
    /// Photoshop on Windows, a tool without a brush zooms instead, and text
    /// being edited gets its cursor moved.
    Value(ValueStep),
    /// Move the text cursor, or scroll when no text is being edited.
    Caret(CaretStep),
    /// Step the focused value field or the brush, or scroll when there is
    /// neither.
    ValueOrScroll(ValueStep, ScrollDirection),
    /// Move a video editor's playhead.
    Playhead(PlayheadStep),
    /// Step the slider under the pointer.
    Slider(ValueStep),
    /// Zoom the document in on an increase, and out on a decrease.
    Zoom(ValueStep),
    /// Put an effect on the color node under the pointer.
    Node(NodeEffect),
    /// Have Adobe Illustrator run a menu command.
    Illustrator(IllustratorCommand),
    /// Mute or unmute the program in front.
    ActiveAppMute,
    /// Fire a media/volume key.
    Media(MediaKey),
    /// Play sound through the next of these devices that is connected, or the
    /// next connected device of any kind when none is named.
    AudioOutput(&'a [AudioOutput]),
    /// A window-manager or power action with no shared cross-platform chord.
    Native(NativeAction),
    /// A power-user scripting escape hatch.
    Script(Script<'a>),
    /// Type this text via unicode input.
    Text(&'a str),
    /// Handled entirely by the agent/hook layer: the injector logs and does
    /// nothing.
    ///
    /// [`Action::OpenApplication`] is included here even though
    /// `openlogi_inject::execute` does open it: that happens in the
    /// platform-independent dispatcher *before* a backend ever sees the action.
    ///
    /// [`Action::HoldModifier`] is here because the agent holds its modifiers
    /// for the lifetime of the press (`openlogi_inject::press_hold_modifier`),
    /// so a one-shot dispatch has nothing to post.
    ///
    /// [`Action::AdjustPhotoshop`] is turned by the wheel while the Actions Ring
    /// is open, never fired.
    AgentSide,
}

impl Effect<'_> {
    /// The scrolling that replaces the effect where it has nothing to step.
    #[must_use]
    pub const fn scroll_fallback(&self) -> Option<ScrollDirection> {
        match self {
            Self::Caret(step) => Some(step.scroll()),
            Self::ValueOrScroll(_, scroll) => Some(*scroll),
            _ => None,
        }
    }
}

/// One of the four axis-aligned scroll actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollDirection {
    /// Scroll vertically upward.
    Up,
    /// Scroll vertically downward.
    Down,
    /// Scroll horizontally leftward.
    Left,
    /// Scroll horizontally rightward.
    Right,
}

impl ScrollDirection {
    /// Return horizontal and vertical components for the backend's distance.
    #[must_use]
    pub const fn components(self, distance: i32) -> (i32, i32) {
        match self {
            Self::Up => (0, distance),
            Self::Down => (0, -distance),
            Self::Left => (-distance, 0),
            Self::Right => (distance, 0),
        }
    }

    /// The action that scrolls this way.
    #[must_use]
    pub const fn action(self) -> Action {
        match self {
            Self::Up => Action::ScrollUp,
            Self::Down => Action::ScrollDown,
            Self::Left => Action::HorizontalScrollLeft,
            Self::Right => Action::HorizontalScrollRight,
        }
    }
}

/// Which way an [`Effect::Value`] or an [`Effect::Slider`] steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueStep {
    /// Towards a larger value.
    Increase,
    /// Towards a smaller value.
    Decrease,
}

impl ValueStep {
    /// The key that steps a focused value field, or the slider under the
    /// pointer.
    #[must_use]
    pub fn field_key(self) -> KeyCombo {
        named_key(match self {
            Self::Increase => "Up",
            Self::Decrease => "Down",
        })
    }

    /// The key that steps the brush size.
    #[must_use]
    pub fn brush_key(self) -> KeyCombo {
        named_key(match self {
            Self::Increase => "]",
            Self::Decrease => "[",
        })
    }

    /// The step that moves the text cursor of a text layer being edited. It
    /// goes the way the thumb wheel scrolls by default: up is left.
    #[must_use]
    pub const fn caret_step(self) -> CaretStep {
        match self {
            Self::Increase => CaretStep::Left,
            Self::Decrease => CaretStep::Right,
        }
    }

    /// The chord that zooms the document in or out.
    #[must_use]
    pub fn zoom_key(self) -> KeyCombo {
        named_key(match self {
            Self::Increase => "Cmd+=",
            Self::Decrease => "Cmd+-",
        })
    }
}

/// Which way an [`Effect::Caret`] goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaretStep {
    /// Towards the start of the line.
    Left,
    /// Towards the end of the line.
    Right,
}

impl CaretStep {
    /// The key that moves the text cursor.
    #[must_use]
    pub fn key(self) -> KeyCombo {
        named_key(match self {
            Self::Left => "Left",
            Self::Right => "Right",
        })
    }

    /// The scrolling done where no text is being edited.
    #[must_use]
    pub const fn scroll(self) -> ScrollDirection {
        match self {
            Self::Left => ScrollDirection::Left,
            Self::Right => ScrollDirection::Right,
        }
    }
}

/// Which way an [`Effect::Playhead`] goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayheadStep {
    /// Towards the start of the timeline.
    Back,
    /// Towards the end of the timeline.
    Forward,
}

impl PlayheadStep {
    /// The key that moves the playhead by one frame.
    #[must_use]
    pub fn frame_key(self) -> KeyCombo {
        named_key(match self {
            Self::Back => "Left",
            Self::Forward => "Right",
        })
    }

    /// The chord that moves the playhead by a longer step, one second in
    /// DaVinci Resolve.
    #[must_use]
    pub fn long_key(self) -> KeyCombo {
        named_key(match self {
            Self::Back => "Shift+Left",
            Self::Forward => "Shift+Right",
        })
    }
}

/// An effect of DaVinci Resolve's library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeEffect {
    /// Resolve FX Color's Color Space Transform.
    ColorSpaceTransform,
}

impl NodeEffect {
    /// Its full name in the library, which finds it alone.
    #[must_use]
    pub const fn library_name(self) -> &'static str {
        match self {
            Self::ColorSpaceTransform => "Color Space Transform",
        }
    }
}

#[expect(
    clippy::expect_used,
    reason = "every name is a literal of this file, and a test parses them all"
)]
fn named_key(name: &str) -> KeyCombo {
    name.parse().expect("a supported key")
}

/// A physical mouse button an [`Effect::Click`] should press.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    /// Primary button.
    Left,
    /// Secondary button.
    Right,
    /// Wheel-click button.
    Middle,
    /// Extra "back" side button (button 4).
    Back,
    /// Extra "forward" side button (button 5).
    Forward,
    /// Extra button 6.
    Button6,
    /// Extra button 7.
    Button7,
    /// Extra button 8.
    Button8,
    /// Extra button 9.
    Button9,
}

/// A named shortcut whose chord is the same *concept* on every OS but not
/// the same keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, strum::VariantArray)]
pub enum Shortcut {
    /// Copy the selection.
    Copy,
    /// Paste from the clipboard.
    Paste,
    /// Cut the selection.
    Cut,
    /// Undo the last action.
    Undo,
    /// Redo the last undone action.
    Redo,
    /// Select all content.
    SelectAll,
    /// Open find/search.
    Find,
    /// Save the current document.
    Save,
    /// Navigate backward in browser history.
    BrowserBack,
    /// Navigate forward in browser history.
    BrowserForward,
    /// Open a new tab.
    NewTab,
    /// Close the current tab.
    CloseTab,
    /// Reopen the last closed tab.
    ReopenTab,
    /// Switch to the next tab.
    NextTab,
    /// Switch to the previous tab.
    PrevTab,
    /// Switch to the tab on the left in the tab strip.
    TabLeft,
    /// Switch to the tab on the right in the tab strip.
    TabRight,
    /// Reload the current page.
    ReloadPage,
}

impl Shortcut {
    /// Every named shortcut, derived from the enum so it cannot go stale the way
    /// a hand-written array literal could.
    pub const ALL: &'static [Shortcut] = <Shortcut as strum::VariantArray>::VARIANTS;
}

/// Every backend reaches these through a dedicated OS mechanism — NX
/// system-defined keys on macOS, MPRIS/XF86 keys on Linux, dedicated media
/// virtual keys on Windows — rather than an ordinary keyboard chord.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaKey {
    /// Toggle play/pause.
    PlayPause,
    /// Skip to the next track.
    NextTrack,
    /// Go back to the previous track.
    PrevTrack,
    /// Increase system volume.
    VolumeUp,
    /// Decrease system volume.
    VolumeDown,
    /// Toggle system mute.
    Mute,
    /// Toggle the default microphone mute.
    MicrophoneMute,
}

/// A window-manager or power action with no shared cross-platform chord; a
/// debug-logged no-op where the OS has no equivalent at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NativeAction {
    /// Show all windows across spaces (macOS Mission Control).
    MissionControl,
    /// Show all windows of the frontmost app (macOS App Exposé).
    AppExpose,
    /// Switch to the previous desktop/space.
    PreviousDesktop,
    /// Switch to the next desktop/space.
    NextDesktop,
    /// Hide all windows to reveal the desktop.
    ShowDesktop,
    /// Open the application launcher.
    LaunchpadShow,
    /// Lock the screen.
    LockScreen,
    /// Capture a full-screen screenshot.
    Screenshot,
    /// Capture a selected screen region.
    CaptureRegion,
    /// Put the computer to sleep.
    Sleep,
    /// Open the history of copied items.
    ClipboardHistory,
}

/// A power-user scripting escape hatch, borrowed from its [`Action`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script<'a> {
    /// Run an AppleScript source string. macOS-only; other backends warn.
    AppleScript(&'a str),
    /// Run a shell command string.
    ShellCommand(&'a str),
    /// Run an ordered sequence of workflow steps.
    Workflow(&'a [WorkflowStep]),
}

impl Action {
    /// Classify this action into the platform-neutral [`Effect`] IR.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "one arm for every action")]
    pub fn effect(&self) -> Effect<'_> {
        match self {
            Action::None => Effect::None,

            Action::LeftClick => Effect::Click(MouseButton::Left),
            Action::RightClick => Effect::Click(MouseButton::Right),
            Action::MiddleClick => Effect::Click(MouseButton::Middle),
            Action::MouseBack => Effect::Click(MouseButton::Back),
            Action::MouseForward => Effect::Click(MouseButton::Forward),
            Action::MouseButton6 => Effect::Click(MouseButton::Button6),
            Action::MouseButton7 => Effect::Click(MouseButton::Button7),
            Action::MouseButton8 => Effect::Click(MouseButton::Button8),
            Action::MouseButton9 => Effect::Click(MouseButton::Button9),

            Action::Copy => Effect::Shortcut(Shortcut::Copy),
            Action::Paste => Effect::Shortcut(Shortcut::Paste),
            Action::Cut => Effect::Shortcut(Shortcut::Cut),
            Action::Undo => Effect::Shortcut(Shortcut::Undo),
            Action::Redo => Effect::Shortcut(Shortcut::Redo),
            Action::SelectAll => Effect::Shortcut(Shortcut::SelectAll),
            Action::IncreaseValue => Effect::Value(ValueStep::Increase),
            Action::DecreaseValue => Effect::Value(ValueStep::Decrease),
            Action::TextCursorLeft => Effect::Caret(CaretStep::Left),
            Action::TextCursorRight => Effect::Caret(CaretStep::Right),
            Action::IncreaseBrushOrScrollLeft => {
                Effect::ValueOrScroll(ValueStep::Increase, ScrollDirection::Left)
            }
            Action::DecreaseBrushOrScrollRight => {
                Effect::ValueOrScroll(ValueStep::Decrease, ScrollDirection::Right)
            }
            Action::IncreaseBrushOrScrollRight => {
                Effect::ValueOrScroll(ValueStep::Increase, ScrollDirection::Right)
            }
            Action::DecreaseBrushOrScrollLeft => {
                Effect::ValueOrScroll(ValueStep::Decrease, ScrollDirection::Left)
            }
            Action::PlayheadBack => Effect::Playhead(PlayheadStep::Back),
            Action::PlayheadForward => Effect::Playhead(PlayheadStep::Forward),
            Action::IncreaseSlider => Effect::Slider(ValueStep::Increase),
            Action::DecreaseSlider => Effect::Slider(ValueStep::Decrease),
            Action::ApplyColorSpaceTransform => Effect::Node(NodeEffect::ColorSpaceTransform),
            Action::RunIllustratorCommand(command) => Effect::Illustrator(*command),
            Action::ZoomIn => Effect::Zoom(ValueStep::Increase),
            Action::ZoomOut => Effect::Zoom(ValueStep::Decrease),
            Action::NextAudioOutput => Effect::AudioOutput(&[]),
            Action::SwitchAudioOutput(outputs) => Effect::AudioOutput(outputs.as_slice()),
            Action::Find => Effect::Shortcut(Shortcut::Find),
            Action::Save => Effect::Shortcut(Shortcut::Save),

            Action::BrowserBack => Effect::Shortcut(Shortcut::BrowserBack),
            Action::BrowserForward => Effect::Shortcut(Shortcut::BrowserForward),
            Action::NewTab => Effect::Shortcut(Shortcut::NewTab),
            Action::CloseTab => Effect::Shortcut(Shortcut::CloseTab),
            Action::ReopenTab => Effect::Shortcut(Shortcut::ReopenTab),
            Action::NextTab => Effect::Shortcut(Shortcut::NextTab),
            Action::PrevTab => Effect::Shortcut(Shortcut::PrevTab),
            Action::TabLeft => Effect::Shortcut(Shortcut::TabLeft),
            Action::TabRight => Effect::Shortcut(Shortcut::TabRight),
            Action::ReloadPage => Effect::Shortcut(Shortcut::ReloadPage),

            Action::MissionControl => Effect::Native(NativeAction::MissionControl),
            Action::AppExpose => Effect::Native(NativeAction::AppExpose),
            Action::PreviousDesktop => Effect::Native(NativeAction::PreviousDesktop),
            Action::NextDesktop => Effect::Native(NativeAction::NextDesktop),
            Action::ShowDesktop => Effect::Native(NativeAction::ShowDesktop),
            Action::LaunchpadShow => Effect::Native(NativeAction::LaunchpadShow),

            Action::LockScreen => Effect::Native(NativeAction::LockScreen),
            Action::Screenshot => Effect::Native(NativeAction::Screenshot),
            Action::CaptureRegion => Effect::Native(NativeAction::CaptureRegion),
            Action::Sleep => Effect::Native(NativeAction::Sleep),
            Action::ClipboardHistory => Effect::Native(NativeAction::ClipboardHistory),

            Action::PlayPause => Effect::Media(MediaKey::PlayPause),
            Action::NextTrack => Effect::Media(MediaKey::NextTrack),
            Action::PrevTrack => Effect::Media(MediaKey::PrevTrack),
            Action::VolumeUp => Effect::Media(MediaKey::VolumeUp),
            Action::VolumeDown => Effect::Media(MediaKey::VolumeDown),
            Action::MuteVolume => Effect::Media(MediaKey::Mute),
            Action::ActiveAppVolume => Effect::ActiveAppMute,
            Action::MuteMicrophone => Effect::Media(MediaKey::MicrophoneMute),

            Action::CycleDpiPresets
            | Action::NextDpiPreset
            | Action::PreviousDpiPreset
            | Action::DpiShift
            | Action::GShift
            | Action::SetDpiPreset(_)
            | Action::ToggleSmartShift
            | Action::TogglePrecisionMode
            | Action::EasySwitchChannel1
            | Action::EasySwitchChannel2
            | Action::EasySwitchChannel3
            | Action::ShowActionsRing
            | Action::PreviousKeypadPage
            | Action::NextKeypadPage
            | Action::OpenApplication(_)
            | Action::HoldModifier(_)
            | Action::AdjustPhotoshop(_) => Effect::AgentSide,

            Action::ScrollUp => Effect::Scroll(ScrollDirection::Up),
            Action::ScrollDown => Effect::Scroll(ScrollDirection::Down),
            Action::HorizontalScrollLeft => Effect::Scroll(ScrollDirection::Left),
            Action::HorizontalScrollRight => Effect::Scroll(ScrollDirection::Right),

            Action::CustomShortcut(combo) => Effect::Key(combo),
            Action::HoldShortcut(combo) | Action::TapKeyHoldingModifiers(combo) => {
                Effect::HeldKey(combo)
            }

            Action::TypeText(text) => Effect::Text(text),
            Action::RunAppleScript(src) => Effect::Script(Script::AppleScript(src)),
            Action::RunShellCommand(cmd) => Effect::Script(Script::ShellCommand(cmd)),
            Action::Workflow(steps) => Effect::Script(Script::Workflow(steps)),
        }
    }
}
