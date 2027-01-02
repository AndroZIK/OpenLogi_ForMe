//! DaVinci Resolve's functions and mouse controls.
//!
//! The chords are those of Resolve's own keyboard preset that every keyboard
//! layout can type. On a Norwegian keyboard, Resolve 21 takes neither `Ctrl+\`,
//! its other shortcut to split a clip, nor `Shift+[` and `Shift+]`, which trim
//! one.

use openlogi_core::app::AppAliases;
use openlogi_core::binding::{
    Action, ActionRingEntry, ActionRingIcon, ActionRingSlot, ButtonId, RingAction,
};
use openlogi_core::config::{AppControls, DeviceConfig};

use super::app_functions::{AppFunctions, Command, Function, Group, REDO, function};
use crate::features::mouse::thumbwheel::ThumbwheelPreset;

pub(crate) const APP: AppFunctions = AppFunctions {
    id: "resolve",
    title_key: "resolve.functions",
    description_key: "resolve.functions_description",
    use_starter_set_key: "resolve.use_starter_set",
    matches: |file| {
        file == "resolve.exe" || file.starts_with("com.blackmagic-design.davinciresolve")
    },
    groups: GROUPS,
    starter_set,
    mouse_controls,
    marker: AppControls::Resolve,
    profile: if cfg!(target_os = "windows") {
        Some("exe:resolve.exe")
    } else if cfg!(target_os = "macos") {
        Some("com.blackmagic-design.DaVinciResolve")
    } else {
        None
    },
};

const ADD_SERIAL: Function = function("resolve.add_serial_node", "Alt+S", ActionRingIcon::Plus);
const ADD_PARALLEL: Function = function(
    "resolve.add_parallel_node",
    "Alt+P",
    ActionRingIcon::TwoLayers,
);
const ADD_LAYER: Function = function("resolve.add_layer_node", "Alt+L", ActionRingIcon::Layers);
const ADD_OUTSIDE: Function = function(
    "resolve.add_outside_node",
    "Alt+O",
    ActionRingIcon::Contrast,
);
const ADD_CIRCULAR: Function = function(
    "resolve.add_circular_node",
    "Alt+C",
    ActionRingIcon::Aperture,
);
const COLOR_SPACE_TRANSFORM: Function = Function {
    name_key: "resolve.color_space_transform",
    command: Command::ColorSpaceTransform,
    icon: ActionRingIcon::Palette,
};
/// Only Windows can put an effect on a node.
const BOTTOM_RIGHT: Function = if cfg!(target_os = "macos") {
    ADD_OUTSIDE
} else {
    COLOR_SPACE_TRANSFORM
};
const TOGGLE_NODE: Function = function("resolve.toggle_node", "Cmd+D", ActionRingIcon::Ban);
const BYPASS_GRADES: Function =
    function("resolve.bypass_grades", "Shift+D", ActionRingIcon::Monitor);
/// Razor. On the Color page, where there is nothing to cut, the same chord
/// selects the previous grade version.
const SPLIT_CLIP: Function = function("resolve.split_clip", "Cmd+B", ActionRingIcon::Cut);
/// Backspace lifts the clip out, where Delete would also close the gap.
const DELETE_CLIP: Function = function("resolve.delete_clip", "Backspace", ActionRingIcon::Eraser);

const GROUPS: &[Group] = &[
    Group {
        title_key: "resolve.nodes",
        functions: &[
            ADD_SERIAL,
            function(
                "resolve.add_node_before",
                "Shift+S",
                ActionRingIcon::ArrowLeft,
            ),
            ADD_PARALLEL,
            ADD_LAYER,
            ADD_OUTSIDE,
            ADD_CIRCULAR,
            COLOR_SPACE_TRANSFORM,
            TOGGLE_NODE,
            function("resolve.toggle_all_nodes", "Alt+D", ActionRingIcon::Group),
            BYPASS_GRADES,
        ],
    },
    Group {
        title_key: "resolve.editing",
        functions: &[
            SPLIT_CLIP,
            DELETE_CLIP,
            function("resolve.ripple_delete", "Delete", ActionRingIcon::Merge),
            function("resolve.add_marker", "M", ActionRingIcon::Star),
            REDO,
        ],
    },
];

fn starter_set() -> Vec<(ActionRingSlot, ActionRingEntry)> {
    let undo = RingAction::new(Action::Undo).ok().map(ActionRingEntry::new);
    undo.map(|entry| (ActionRingSlot::TopLeft, entry))
        .into_iter()
        .chain(
            [
                (ActionRingSlot::Top, ADD_SERIAL),
                (ActionRingSlot::TopRight, ADD_PARALLEL),
                (ActionRingSlot::Right, ADD_LAYER),
                (ActionRingSlot::BottomRight, BOTTOM_RIGHT),
                (ActionRingSlot::Bottom, ADD_CIRCULAR),
                (ActionRingSlot::BottomLeft, TOGGLE_NODE),
                (ActionRingSlot::Left, BYPASS_GRADES),
            ]
            .map(|(slot, function)| (slot, function.entry())),
        )
        .collect()
}

/// The thumb wheel moves the playhead, so the side buttons beside it cut and
/// delete where it stands.
fn mouse_controls() -> [(ButtonId, Action); 4] {
    let wheel = ThumbwheelPreset::Playhead.pair();
    [
        (ButtonId::ThumbwheelScrollUp, wheel.forward),
        (ButtonId::ThumbwheelScrollDown, wheel.backward),
        (ButtonId::Back, SPLIT_CLIP.action()),
        (ButtonId::Forward, DELETE_CLIP.action()),
    ]
}

/// Brings a profile that the first version of these controls set up to this
/// one. Only what is still as that version left it is changed.
pub(crate) fn update_first_controls(device: &mut DeviceConfig, aliases: &AppAliases) {
    let first_split = function("resolve.split_clip", "Cmd+\\", ActionRingIcon::Cut);
    for (key, buttons) in &mut device.per_app_bindings {
        if APP.applies_to_profile(key, aliases)
            && buttons.get(&ButtonId::Back) == Some(&first_split.action())
        {
            buttons.insert(ButtonId::Back, SPLIT_CLIP.action());
        }
    }
    for (key, layout) in &mut device.action_ring.per_app {
        if !APP.applies_to_profile(key, aliases) {
            continue;
        }
        let slots = [
            (ActionRingSlot::Top, ADD_SERIAL),
            (ActionRingSlot::BottomRight, ADD_OUTSIDE),
            (ActionRingSlot::BottomLeft, TOGGLE_NODE),
        ];
        let is_first = slots.into_iter().all(|(slot, function)| {
            layout
                .slots
                .get(&slot)
                .is_some_and(|entry| *entry.action() == function.action())
        });
        if is_first {
            layout
                .slots
                .insert(ActionRingSlot::BottomRight, BOTTOM_RIGHT.entry());
        }
    }
}
