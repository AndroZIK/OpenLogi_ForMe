//! Photoshop's functions and mouse controls.

use openlogi_core::binding::{
    Action, ActionRingEntry, ActionRingIcon, ActionRingItem, ActionRingSlot, ButtonId, RingAction,
};
use openlogi_core::config::AppControls;

use super::app_functions::{AppFunctions, Function, Group, REDO, function};
use crate::features::mouse::thumbwheel::ThumbwheelPreset;

pub(crate) const APP: AppFunctions = AppFunctions {
    id: "photoshop",
    title_key: "photoshop.functions",
    description_key: "photoshop.functions_description",
    use_starter_set_key: "photoshop.use_starter_set",
    // The bundle id ends in a version for some releases.
    matches: |file, _| file == "photoshop.exe" || file.starts_with("com.adobe.photoshop"),
    groups: GROUPS,
    starter_set,
    mouse_controls,
    marker: AppControls::Photoshop,
    profile: if cfg!(target_os = "windows") {
        Some("exe:photoshop.exe")
    } else if cfg!(target_os = "macos") {
        Some("com.adobe.Photoshop")
    } else {
        None
    },
};

const SWAP_COLORS: Function = function("photoshop.swap_colors", "X", ActionRingIcon::Swap);
pub(super) const NEW_LAYER: Function = function(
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

// Illustrator has these under the same names and shortcuts. One function for both
// keeps a stored one recognizable, whichever application it was picked for.
pub(super) const BRUSH_TOOL: Function =
    function("photoshop.brush_tool", "B", ActionRingIcon::Brush);
pub(super) const EYEDROPPER_TOOL: Function =
    function("photoshop.eyedropper_tool", "I", ActionRingIcon::Pipette);
pub(super) const TYPE_TOOL: Function = function("photoshop.type_tool", "T", ActionRingIcon::Text);
pub(super) const PEN_TOOL: Function = function("photoshop.pen_tool", "P", ActionRingIcon::Pen);
pub(super) const GRADIENT_TOOL: Function =
    function("photoshop.gradient_tool", "G", ActionRingIcon::Gradient);
pub(super) const ACTUAL_SIZE: Function =
    function("photoshop.actual_size", "Cmd+1", ActionRingIcon::ZoomIn);
pub(super) const RULERS: Function = function("photoshop.rulers", "Cmd+R", ActionRingIcon::Ruler);
pub(super) const TOGGLE_PANELS: Function = function(
    "photoshop.toggle_panels",
    "Tab",
    ActionRingIcon::Applications,
);
pub(super) const SCREEN_MODE: Function =
    function("photoshop.screen_mode", "F", ActionRingIcon::Expand);

const GROUPS: &[Group] = &[
    Group {
        title_key: "photoshop.tools",
        functions: &[
            function("photoshop.move_tool", "V", ActionRingIcon::Move),
            BRUSH_TOOL,
            function("photoshop.eraser_tool", "E", ActionRingIcon::Eraser),
            function("photoshop.clone_stamp_tool", "S", ActionRingIcon::Stamp),
            function("photoshop.healing_tool", "J", ActionRingIcon::Bandage),
            function("photoshop.lasso_tool", "L", ActionRingIcon::Lasso),
            function("photoshop.quick_selection_tool", "W", ActionRingIcon::Wand),
            function("photoshop.crop_tool", "C", ActionRingIcon::Crop),
            EYEDROPPER_TOOL,
            TYPE_TOOL,
            PEN_TOOL,
            GRADIENT_TOOL,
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
            ACTUAL_SIZE,
            RULERS,
            TOGGLE_PANELS,
            SCREEN_MODE,
        ],
    },
];

fn starter_set() -> Vec<(ActionRingSlot, ActionRingItem)> {
    let undo = RingAction::new(Action::Undo).ok().map(ActionRingEntry::new);
    undo.map(|entry| (ActionRingSlot::Left, entry.into()))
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
            .map(|(slot, function)| (slot, function.entry().into())),
        )
        .collect()
}

/// What the thumb wheel and the side buttons do in Photoshop, as Logi Options+
/// sets them: brush size, undo and redo. With a tool that has no brush size the
/// wheel scrolls sideways, as it does outside Photoshop.
fn mouse_controls() -> [(ButtonId, Action); 4] {
    let wheel = ThumbwheelPreset::BrushSizeOrScroll.pair();
    [
        (ButtonId::ThumbwheelScrollUp, wheel.forward),
        (ButtonId::ThumbwheelScrollDown, wheel.backward),
        (ButtonId::Back, Action::Undo),
        (ButtonId::Forward, REDO.action()),
    ]
}
