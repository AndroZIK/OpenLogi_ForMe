//! DaVinci Resolve's functions and mouse controls.
//!
//! The chords are those of Resolve's own keyboard preset. Resolve has no
//! command that adds a given effect, such as Color Space Transform.

use openlogi_core::binding::{
    Action, ActionRingEntry, ActionRingIcon, ActionRingSlot, ButtonId, RingAction,
};
use openlogi_core::config::AppControls;

use super::app_functions::{AppFunctions, Function, Group, REDO, function};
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
const TOGGLE_NODE: Function = function("resolve.toggle_node", "Cmd+D", ActionRingIcon::Ban);
const BYPASS_GRADES: Function =
    function("resolve.bypass_grades", "Shift+D", ActionRingIcon::Monitor);
const SPLIT_CLIP: Function = function("resolve.split_clip", "Cmd+\\", ActionRingIcon::Cut);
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
            function("resolve.trim_start", "Shift+[", ActionRingIcon::ScrollLeft),
            function("resolve.trim_end", "Shift+]", ActionRingIcon::ScrollRight),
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
                (ActionRingSlot::BottomRight, ADD_OUTSIDE),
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
