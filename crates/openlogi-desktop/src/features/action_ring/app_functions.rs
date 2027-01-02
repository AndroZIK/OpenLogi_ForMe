//! Ready-made functions and mouse controls of single applications.
//!
//! Nearly every function is a default shortcut of the application, stored as an
//! ordinary [`Action::CustomShortcut`] with an icon and a name. The agent
//! therefore needs no knowledge of the application, and no plug-in runs inside
//! it. The cost is that a shortcut changed there no longer matches.

use std::rc::Rc;

use gpui::{
    InteractiveElement as _, ParentElement, Role, StatefulInteractiveElement as _, Styled, div,
};
use gpui_kit::component::{Icon, Selectable as _, button::Button, v_flex};
use openlogi_core::app::{AppAliases, AppProfileKey};
use openlogi_core::binding::{
    Action, ActionRingEntry, ActionRingFolder, ActionRingIcon, ActionRingItem, ActionRingPosition,
    ActionRingSlot, ButtonId, IllustratorCommand, KeyCombo, PhotoshopAdjustment, RingAction,
};
use openlogi_core::config::AppControls;

use super::{browser, figma, illustrator, lightroom, photoshop, resolve};
use crate::features::binding_editor::editor_section;
use crate::state::AppState;
use crate::ui::components::MenuRow;
use crate::ui::theme::{Palette, Typography as _};

/// Every application with functions of its own.
pub(crate) const APPS: [&AppFunctions; 8] = [
    &photoshop::APP,
    &resolve::APP,
    &lightroom::CLASSIC,
    &lightroom::CLOUD,
    &browser::CHROMIUM,
    &browser::FIREFOX,
    &illustrator::APP,
    &figma::APP,
];

/// What OpenLogi knows about one application.
pub(crate) struct AppFunctions {
    /// Names the application's elements in the UI tests.
    pub(super) id: &'static str,
    pub(super) title_key: &'static str,
    pub(super) description_key: &'static str,
    pub(super) use_starter_set_key: &'static str,
    /// Whether a lower-cased executable name or bundle id is the application's.
    /// The second argument is the name of the executable's folder, empty where
    /// it is not known.
    pub(super) matches: fn(&str, &str) -> bool,
    pub(super) groups: &'static [Group],
    /// Fills an empty ring.
    pub(crate) starter_set: fn() -> Vec<(ActionRingSlot, ActionRingItem)>,
    /// What the thumb wheel and the side buttons do.
    pub(crate) mouse_controls: fn() -> [(ButtonId, Action); 4],
    /// Records that a mouse was given the controls.
    pub(crate) marker: AppControls,
    /// Keys a profile that matches every installed version. `None` where the
    /// application does not run.
    pub(crate) profile: Option<&'static str>,
}

/// One function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Function {
    pub(super) name_key: &'static str,
    pub(super) command: Command,
    pub(super) icon: ActionRingIcon,
}

/// What a function has the application do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    /// Press a [`KeyCombo`] literal, where `Cmd` is Control on Windows.
    Chord(&'static str),
    /// [`Action::ApplyColorSpaceTransform`].
    ColorSpaceTransform,
    /// [`Action::RunIllustratorCommand`].
    Illustrator(IllustratorCommand),
    /// [`Action::AdjustPhotoshop`].
    Adjust(PhotoshopAdjustment),
}

pub(super) struct Group {
    pub(super) title_key: &'static str,
    /// What these functions need explained.
    pub(super) description_key: Option<&'static str>,
    pub(super) functions: &'static [Function],
}

impl Group {
    pub(super) const fn new(title_key: &'static str, functions: &'static [Function]) -> Self {
        Self {
            title_key,
            description_key: None,
            functions,
        }
    }
}

pub(super) const fn function(
    name_key: &'static str,
    chord: &'static str,
    icon: ActionRingIcon,
) -> Function {
    Function {
        name_key,
        command: Command::Chord(chord),
        icon,
    }
}

/// A folder of a starter set, named in the language in use as its functions are.
pub(super) fn folder(
    name_key: &str,
    icon: ActionRingIcon,
    functions: impl IntoIterator<Item = (ActionRingSlot, Function)>,
) -> ActionRingItem {
    ActionRingFolder::presented(
        Some(icon),
        Some(rust_i18n::t!(name_key).into_owned()),
        functions
            .into_iter()
            .map(|(slot, function)| (slot, function.entry()))
            .collect(),
    )
    .into()
}

/// Redo where it is Shift+Undo: on Windows [`Action::Redo`] presses Ctrl+Y.
pub(super) const REDO: Function =
    function("app_functions.redo", "Cmd+Shift+Z", ActionRingIcon::Redo);

impl AppFunctions {
    /// The application the profile under `key` applies to, when it is one of
    /// [`APPS`]: its functions are bare shortcuts that mean something else, or
    /// type letters, everywhere else.
    pub(crate) fn for_profile(key: &AppProfileKey, aliases: &AppAliases) -> Option<&'static Self> {
        APPS.into_iter()
            .find(|app| app.applies_to_profile(key, aliases))
    }

    pub(crate) fn applies_to_profile(&self, key: &AppProfileKey, aliases: &AppAliases) -> bool {
        match aliases.for_profile_key(key) {
            Some((_, alias)) => alias
                .identifiers_here()
                .iter()
                .any(|identifier| self.is_identified_by(identifier)),
            None => self.is_identified_by(key.as_str()),
        }
    }

    pub(crate) fn name(&self) -> String {
        rust_i18n::t!(self.title_key).into_owned()
    }

    /// Windows and Linux identify an application by its executable path, macOS
    /// by its bundle id.
    fn is_identified_by(&self, identifier: &str) -> bool {
        let identifier = identifier.to_lowercase();
        let mut parts = identifier
            .strip_prefix("exe:")
            .unwrap_or(&identifier)
            .rsplit(['/', '\\']);
        let file = parts.next().unwrap_or_default();
        let folder = parts.next().unwrap_or_default();
        (self.matches)(file, folder)
    }

    pub(super) fn functions(&self) -> impl Iterator<Item = Function> + use<> {
        self.groups
            .iter()
            .flat_map(|group| group.functions.iter().copied())
    }

    /// The function `entry` was filled from. A shortcut someone typed or named
    /// themselves is not one, even when it is the same chord.
    pub(super) fn function_of(&self, entry: &ActionRingEntry) -> Option<Function> {
        self.functions()
            .filter(|function| &function.action() == entry.action())
            .find(|function| match entry.custom_label() {
                Some(label) => function.is_named(label),
                None => matches!(function.command, Command::Adjust(_)),
            })
    }

    /// Every function, for the slot editor of the application's profile. The
    /// starter set is offered only while nothing has been saved that it would
    /// replace.
    pub(super) fn function_sections(
        &self,
        position: ActionRingPosition,
        current: Option<&ActionRingEntry>,
        profile_is_saved: bool,
        on_picked: &Rc<dyn Fn(&mut gpui::App)>,
        pal: Palette,
    ) -> gpui::Div {
        let current = current.and_then(|entry| self.function_of(entry));
        let mut row = 0usize;
        let mut library = v_flex().child(editor_section(self.name(), pal)).child(hint(
            rust_i18n::t!(self.description_key).into_owned().into(),
            pal,
        ));
        if !profile_is_saved {
            let id = self.id;
            let starter_set = self.starter_set;
            let on_picked = on_picked.clone();
            library = library.child(
                div().px_2().py_1().child(
                    Button::new("ring-starter-set")
                        .debug_selector(move || format!("ring-{id}-starter-set"))
                        .w_full()
                        .label(rust_i18n::t!(self.use_starter_set_key).into_owned())
                        .on_click(move |_, _, cx| {
                            on_picked(cx);
                            AppState::apply(cx, |state| state.fill_action_ring(starter_set()));
                        }),
                ),
            );
        }
        for group in self
            .groups
            .iter()
            .filter(|group| !group.functions.is_empty())
        {
            library = library.child(editor_section(
                rust_i18n::t!(group.title_key).into_owned(),
                pal,
            ));
            if let Some(key) = group.description_key {
                library = library.child(hint(rust_i18n::t!(key).into_owned().into(), pal));
            }
            for &function in group.functions {
                let name = function.name();
                let on_picked = on_picked.clone();
                library = library.child(
                    MenuRow::choice(
                        ("ring-function", row),
                        Icon::empty()
                            .path(function.icon.asset_path())
                            .text_color(pal.text_muted),
                        name.clone(),
                    )
                    .debug_selector(move || format!("ring-{}", function.name_key))
                    .selected(current == Some(function))
                    .role(Role::MenuItem)
                    .aria_label(name)
                    .on_click(move |_, _, cx| {
                        on_picked(cx);
                        AppState::apply(cx, |state| {
                            state.commit_action_ring_entries([(position, function.entry())])
                        });
                    }),
                );
                row += 1;
            }
        }
        library
    }
}

impl Function {
    pub(super) fn name(self) -> String {
        rust_i18n::t!(self.name_key).into_owned()
    }

    #[expect(
        clippy::expect_used,
        reason = "every chord is a literal, and a test parses them all"
    )]
    pub(super) fn action(self) -> Action {
        match self.command {
            Command::Chord(chord) => {
                Action::CustomShortcut(chord.parse::<KeyCombo>().expect("a valid chord"))
            }
            Command::ColorSpaceTransform => Action::ApplyColorSpaceTransform,
            Command::Illustrator(command) => Action::RunIllustratorCommand(command),
            Command::Adjust(adjustment) => Action::AdjustPhotoshop(adjustment),
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "a custom shortcut is neither empty nor the ring's own trigger"
    )]
    pub(crate) fn entry(self) -> ActionRingEntry {
        let action = RingAction::new(self.action()).expect("a shortcut is a ring action");
        if matches!(self.command, Command::Adjust(_)) {
            // It has a name and an icon of its own, and the name follows the
            // language.
            return ActionRingEntry::new(action);
        }
        ActionRingEntry::presented(action, Some(self.icon), Some(self.name()))
    }

    /// The name is stored in the language it was picked in, so every catalog
    /// has to be asked.
    fn is_named(self, label: &str) -> bool {
        openlogi_core::locale::SUPPORTED
            .iter()
            .any(|(locale, _)| rust_i18n::t!(self.name_key, locale = locale) == label)
    }
}

/// What a slot holds once `action` replaces its content. A function's name and
/// icon describe that function only, so they go with it, while an icon the
/// user chose stays. Applications share some shortcuts and names, such as a move
/// tool on V, but not always the icon.
pub(super) fn replacement(current: &ActionRingEntry, action: RingAction) -> ActionRingEntry {
    let functions: Vec<Function> = APPS
        .into_iter()
        .filter_map(|app| app.function_of(current))
        .collect();
    let icon = current
        .custom_icon()
        .filter(|icon| functions.iter().all(|function| function.icon != *icon));
    let label = current
        .custom_label()
        .filter(|_| functions.is_empty())
        .map(str::to_owned);
    ActionRingEntry::presented(action, icon, label)
}

/// Where the functions are, shown while another profile is open.
pub(super) fn profile_hint(pal: Palette) -> gpui::Div {
    hint(tr!("app_functions.add_profile_hint"), pal)
}

fn hint(text: gpui::SharedString, pal: Palette) -> gpui::Div {
    div()
        .px_2()
        .py_1()
        .text_caption()
        .text_color(pal.text_muted)
        .child(text)
}

#[cfg(test)]
mod tests;
