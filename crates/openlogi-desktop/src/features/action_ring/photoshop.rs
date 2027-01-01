//! Photoshop's functions, offered as ready-made ring slots.
//!
//! Each one is the default Photoshop shortcut of a function, stored as an
//! ordinary [`Action::CustomShortcut`] with an icon and a name. The agent
//! therefore needs no knowledge of Photoshop, and no plug-in runs inside it.
//! The cost is that a shortcut changed in Photoshop no longer matches.

use std::rc::Rc;

use gpui::{
    InteractiveElement as _, ParentElement, Role, StatefulInteractiveElement as _, Styled, div,
};
use gpui_kit::component::{Icon, Selectable as _, button::Button, v_flex};
use openlogi_core::app::{AppAliases, AppProfileKey};
use openlogi_core::binding::{
    Action, ActionRingEntry, ActionRingIcon, ActionRingSlot, ButtonId, KeyCombo, RingAction,
};

use crate::features::binding_editor::editor_section;
use crate::features::mouse::thumbwheel::ThumbwheelPreset;
use crate::state::AppState;
use crate::ui::components::MenuRow;
use crate::ui::theme::{Palette, Typography as _};

/// One function. `chord` is a [`KeyCombo`] literal, where `Cmd` is Control on
/// Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Function {
    name_key: &'static str,
    chord: &'static str,
    icon: ActionRingIcon,
}

struct Group {
    title_key: &'static str,
    functions: &'static [Function],
}

const fn function(name_key: &'static str, chord: &'static str, icon: ActionRingIcon) -> Function {
    Function {
        name_key,
        chord,
        icon,
    }
}

const REDO: Function = function("photoshop.redo", "Cmd+Shift+Z", ActionRingIcon::Redo);
const SWAP_COLORS: Function = function("photoshop.swap_colors", "X", ActionRingIcon::Swap);
const NEW_LAYER: Function = function(
    "photoshop.new_layer",
    "Cmd+Alt+Shift+N",
    ActionRingIcon::NewLayer,
);
const DUPLICATE_LAYER: Function =
    function("photoshop.duplicate_layer", "Cmd+J", ActionRingIcon::Copy);
const DESELECT: Function = function("photoshop.deselect", "Cmd+D", ActionRingIcon::Deselect);
const FREE_TRANSFORM: Function = function(
    "photoshop.free_transform",
    "Cmd+T",
    ActionRingIcon::Transform,
);
const CURVES: Function = function("photoshop.curves", "Cmd+M", ActionRingIcon::Curves);

const GROUPS: &[Group] = &[
    Group {
        title_key: "photoshop.tools",
        functions: &[
            function("photoshop.move_tool", "V", ActionRingIcon::Move),
            function("photoshop.brush_tool", "B", ActionRingIcon::Brush),
            function("photoshop.eraser_tool", "E", ActionRingIcon::Eraser),
            function("photoshop.clone_stamp_tool", "S", ActionRingIcon::Stamp),
            function("photoshop.healing_tool", "J", ActionRingIcon::Bandage),
            function("photoshop.lasso_tool", "L", ActionRingIcon::Lasso),
            function("photoshop.quick_selection_tool", "W", ActionRingIcon::Wand),
            function("photoshop.crop_tool", "C", ActionRingIcon::Crop),
            function("photoshop.eyedropper_tool", "I", ActionRingIcon::Pipette),
            function("photoshop.type_tool", "T", ActionRingIcon::Text),
            function("photoshop.pen_tool", "P", ActionRingIcon::Pen),
            function("photoshop.gradient_tool", "G", ActionRingIcon::Gradient),
        ],
    },
    Group {
        title_key: "photoshop.color_and_brush",
        functions: &[
            function("photoshop.brush_larger", "]", ActionRingIcon::Plus),
            function("photoshop.brush_smaller", "[", ActionRingIcon::Minus),
            function("photoshop.brush_harder", "Shift+]", ActionRingIcon::ArrowUp),
            function(
                "photoshop.brush_softer",
                "Shift+[",
                ActionRingIcon::ArrowDown,
            ),
            SWAP_COLORS,
            function("photoshop.default_colors", "D", ActionRingIcon::Palette),
            function(
                "photoshop.fill_foreground",
                "Alt+Backspace",
                ActionRingIcon::PaintBucket,
            ),
            function(
                "photoshop.fill_background",
                "Cmd+Backspace",
                ActionRingIcon::PaintBucket,
            ),
        ],
    },
    Group {
        title_key: "photoshop.layers",
        functions: &[
            NEW_LAYER,
            DUPLICATE_LAYER,
            function("photoshop.group_layers", "Cmd+G", ActionRingIcon::Group),
            function(
                "photoshop.ungroup_layers",
                "Cmd+Shift+G",
                ActionRingIcon::Ungroup,
            ),
            function("photoshop.merge_down", "Cmd+E", ActionRingIcon::Merge),
            function(
                "photoshop.merge_visible",
                "Cmd+Shift+E",
                ActionRingIcon::Layers,
            ),
            function(
                "photoshop.stamp_visible",
                "Cmd+Alt+Shift+E",
                ActionRingIcon::Stamp,
            ),
            function(
                "photoshop.clipping_mask",
                "Cmd+Alt+G",
                ActionRingIcon::TwoLayers,
            ),
            function("photoshop.layer_up", "Cmd+]", ActionRingIcon::BringForward),
            function(
                "photoshop.layer_down",
                "Cmd+[",
                ActionRingIcon::SendBackward,
            ),
        ],
    },
    Group {
        title_key: "photoshop.selection",
        functions: &[
            DESELECT,
            function("photoshop.reselect", "Cmd+Shift+D", ActionRingIcon::Reload),
            function(
                "photoshop.inverse_selection",
                "Cmd+Shift+I",
                ActionRingIcon::Contrast,
            ),
            function(
                "photoshop.select_and_mask",
                "Cmd+Alt+R",
                ActionRingIcon::User,
            ),
            function("photoshop.feather", "Shift+F6", ActionRingIcon::Feather),
            function("photoshop.quick_mask", "Q", ActionRingIcon::Scan),
        ],
    },
    Group {
        title_key: "photoshop.image",
        functions: &[
            REDO,
            FREE_TRANSFORM,
            function("photoshop.levels", "Cmd+L", ActionRingIcon::Levels),
            CURVES,
            function("photoshop.hue_saturation", "Cmd+U", ActionRingIcon::Sliders),
            function("photoshop.color_balance", "Cmd+B", ActionRingIcon::Palette),
            function(
                "photoshop.black_and_white",
                "Cmd+Alt+Shift+B",
                ActionRingIcon::Contrast,
            ),
            function(
                "photoshop.desaturate",
                "Cmd+Shift+U",
                ActionRingIcon::Droplet,
            ),
            function("photoshop.invert_colors", "Cmd+I", ActionRingIcon::Contrast),
            function(
                "photoshop.image_size",
                "Cmd+Alt+I",
                ActionRingIcon::ImageSize,
            ),
            function("photoshop.canvas_size", "Cmd+Alt+C", ActionRingIcon::Expand),
            function(
                "photoshop.camera_raw",
                "Cmd+Shift+A",
                ActionRingIcon::Aperture,
            ),
            function("photoshop.liquify", "Cmd+Shift+X", ActionRingIcon::Waves),
            function(
                "photoshop.export_as",
                "Cmd+Alt+Shift+W",
                ActionRingIcon::File,
            ),
        ],
    },
    Group {
        title_key: "photoshop.view",
        functions: &[
            function("photoshop.fit_on_screen", "Cmd+0", ActionRingIcon::Monitor),
            function("photoshop.actual_size", "Cmd+1", ActionRingIcon::ZoomIn),
            function("photoshop.rulers", "Cmd+R", ActionRingIcon::Ruler),
            function(
                "photoshop.toggle_panels",
                "Tab",
                ActionRingIcon::Applications,
            ),
            function("photoshop.screen_mode", "F", ActionRingIcon::Expand),
        ],
    },
];

impl Function {
    fn name(self) -> String {
        rust_i18n::t!(self.name_key).into_owned()
    }

    #[expect(
        clippy::expect_used,
        reason = "every chord is a literal of this file, and a test parses them all"
    )]
    fn action(self) -> Action {
        Action::CustomShortcut(self.chord.parse::<KeyCombo>().expect("a valid chord"))
    }

    #[expect(
        clippy::expect_used,
        reason = "a custom shortcut is neither empty nor the ring's own trigger"
    )]
    fn entry(self) -> ActionRingEntry {
        ActionRingEntry::presented(
            RingAction::new(self.action()).expect("a shortcut is a ring action"),
            Some(self.icon),
            Some(self.name()),
        )
    }

    /// The name is stored in the language it was picked in, so every catalog
    /// has to be asked.
    fn is_named(self, label: &str) -> bool {
        openlogi_core::locale::SUPPORTED
            .iter()
            .any(|(locale, _)| rust_i18n::t!(self.name_key, locale = locale) == label)
    }
}

fn functions() -> impl Iterator<Item = Function> {
    GROUPS
        .iter()
        .flat_map(|group| group.functions.iter().copied())
}

/// The function `entry` was filled from. A shortcut someone typed or named
/// themselves is not one, even when it is the same chord.
pub(super) fn function_of(entry: &ActionRingEntry) -> Option<Function> {
    let label = entry.custom_label()?;
    functions().find(|function| &function.action() == entry.action() && function.is_named(label))
}

/// What a slot holds once `action` replaces its content. A function's name and
/// icon describe that function only, so they go with it, while an icon the
/// user chose stays.
pub(super) fn replacement(current: &ActionRingEntry, action: RingAction) -> ActionRingEntry {
    let function = function_of(current);
    let icon = current
        .custom_icon()
        .filter(|icon| function.is_none_or(|function| function.icon != *icon));
    let label = current
        .custom_label()
        .filter(|_| function.is_none())
        .map(str::to_owned);
    ActionRingEntry::presented(action, icon, label)
}

/// Whether the profile under `key` applies to Photoshop: the functions are bare
/// shortcuts that mean something else, or type letters, everywhere else.
pub(crate) fn is_photoshop_profile(key: &AppProfileKey, aliases: &AppAliases) -> bool {
    match aliases.for_profile_key(key) {
        Some((_, alias)) => alias
            .identifiers_here()
            .iter()
            .any(|identifier| is_photoshop(identifier)),
        None => is_photoshop(key.as_str()),
    }
}

/// Windows identifies an application by its executable path, macOS by its
/// bundle id, which ends in a version for some Photoshop releases.
fn is_photoshop(identifier: &str) -> bool {
    let identifier = identifier.to_lowercase();
    let file = identifier
        .strip_prefix("exe:")
        .unwrap_or(&identifier)
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    file == "photoshop.exe" || file.starts_with("com.adobe.photoshop")
}

pub(crate) fn starter_set() -> Vec<(ActionRingSlot, ActionRingEntry)> {
    let undo = RingAction::new(Action::Undo).ok().map(ActionRingEntry::new);
    undo.map(|entry| (ActionRingSlot::Left, entry))
        .into_iter()
        .chain(
            [
                (ActionRingSlot::Top, NEW_LAYER),
                (ActionRingSlot::TopRight, DUPLICATE_LAYER),
                (ActionRingSlot::Right, REDO),
                (ActionRingSlot::BottomRight, FREE_TRANSFORM),
                (ActionRingSlot::Bottom, DESELECT),
                (ActionRingSlot::BottomLeft, SWAP_COLORS),
                (ActionRingSlot::TopLeft, CURVES),
            ]
            .map(|(slot, function)| (slot, function.entry())),
        )
        .collect()
}

/// What the thumb wheel and the side buttons do in Photoshop, as Logi Options+
/// sets them: brush size, undo and redo. With a tool that has no brush size the
/// wheel scrolls sideways, as it does outside Photoshop.
pub(crate) fn mouse_controls() -> [(ButtonId, Action); 4] {
    let wheel = ThumbwheelPreset::BrushSizeOrScroll.pair();
    [
        (ButtonId::ThumbwheelScrollUp, wheel.forward),
        (ButtonId::ThumbwheelScrollDown, wheel.backward),
        (ButtonId::Back, Action::Undo),
        (ButtonId::Forward, REDO.action()),
    ]
}

/// Every function, for the slot editor of a Photoshop profile. The starter set
/// is offered only while nothing has been saved that it would replace.
pub(super) fn function_sections(
    slot: ActionRingSlot,
    current: Option<&ActionRingEntry>,
    profile_is_saved: bool,
    on_picked: &Rc<dyn Fn(&mut gpui::App)>,
    pal: Palette,
) -> gpui::Div {
    let current = current.and_then(function_of);
    let mut row = 0usize;
    let mut library = v_flex()
        .child(editor_section(tr!("photoshop.functions"), pal))
        .child(hint(tr!("photoshop.functions_description"), pal));
    if !profile_is_saved {
        let on_picked = on_picked.clone();
        library = library.child(
            div().px_2().py_1().child(
                Button::new("ring-photoshop-starter-set")
                    .debug_selector(|| "ring-photoshop-starter-set".into())
                    .w_full()
                    .label(tr!("photoshop.use_starter_set"))
                    .on_click(move |_, _, cx| {
                        on_picked(cx);
                        AppState::apply(cx, |state| {
                            state.commit_action_ring_entries(starter_set())
                        });
                    }),
            ),
        );
    }
    for group in GROUPS {
        library = library.child(editor_section(
            rust_i18n::t!(group.title_key).into_owned(),
            pal,
        ));
        for &function in group.functions {
            let name = function.name();
            let on_picked = on_picked.clone();
            library = library.child(
                MenuRow::choice(
                    ("ring-photoshop", row),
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
                        state.commit_action_ring_entries([(slot, function.entry())])
                    });
                }),
            );
            row += 1;
        }
    }
    library
}

/// Where the functions are, shown while another profile is open.
pub(super) fn profile_hint(pal: Palette) -> gpui::Div {
    hint(tr!("photoshop.add_profile_hint"), pal)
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
