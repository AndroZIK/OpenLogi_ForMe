//! Illustrator's functions and mouse controls.
//!
//! The chords are Illustrator's defaults that every keyboard layout can type.
//! Left out are those with punctuation, such as `Ctrl+]` to bring an object
//! forward, and those with Ctrl+Alt and a digit, which many European layouts
//! turn into a character.

use openlogi_core::binding::{Action, ActionRingIcon, ActionRingItem, ActionRingSlot, ButtonId};
use openlogi_core::config::AppControls;

use super::app_functions::{AppFunctions, Function, Group, REDO, folder, function};
use super::photoshop::{
    ACTUAL_SIZE, BRUSH_TOOL, EYEDROPPER_TOOL, GRADIENT_TOOL, PEN_TOOL, RULERS, SCREEN_MODE,
    TOGGLE_PANELS, TYPE_TOOL,
};
use crate::features::mouse::thumbwheel::ThumbwheelPreset;

pub(crate) const APP: AppFunctions = AppFunctions {
    id: "illustrator",
    title_key: "illustrator.functions",
    description_key: "illustrator.functions_description",
    use_starter_set_key: "illustrator.use_starter_set",
    matches: |file| file == "illustrator.exe" || file.starts_with("com.adobe.illustrator"),
    groups: GROUPS,
    starter_set,
    mouse_controls,
    marker: AppControls::Illustrator,
    profile: if cfg!(target_os = "windows") {
        Some("exe:illustrator.exe")
    } else if cfg!(target_os = "macos") {
        Some("com.adobe.illustrator")
    } else {
        None
    },
};

const SELECTION_TOOL: Function =
    function("illustrator.selection_tool", "V", ActionRingIcon::Pointer);
const DIRECT_SELECTION_TOOL: Function = function(
    "illustrator.direct_selection_tool",
    "A",
    ActionRingIcon::Move,
);
const RECTANGLE_TOOL: Function =
    function("illustrator.rectangle_tool", "M", ActionRingIcon::Deselect);
const SHAPE_BUILDER_TOOL: Function = function(
    "illustrator.shape_builder_tool",
    "Shift+M",
    ActionRingIcon::Plus,
);
const ALIGN_PANEL: Function = function(
    "illustrator.align_panel",
    "Shift+F7",
    ActionRingIcon::Levels,
);
const STROKE_PANEL: Function =
    function("illustrator.stroke_panel", "Cmd+F10", ActionRingIcon::Minus);
const APPEARANCE_PANEL: Function = function(
    "illustrator.appearance_panel",
    "Shift+F6",
    ActionRingIcon::Star,
);
const LAYERS_PANEL: Function = function("illustrator.layers_panel", "F7", ActionRingIcon::Layers);
const GROUP: Function = function("illustrator.group", "Cmd+G", ActionRingIcon::Group);
const CLIPPING_MASK: Function = function(
    "illustrator.clipping_mask",
    "Cmd+7",
    ActionRingIcon::TwoLayers,
);
const TRANSFORM_AGAIN: Function = function(
    "illustrator.transform_again",
    "Cmd+D",
    ActionRingIcon::Refresh,
);
const JOIN_PATHS: Function = function("illustrator.join_paths", "Cmd+J", ActionRingIcon::Curves);
const CREATE_OUTLINES: Function = function(
    "illustrator.create_outlines",
    "Cmd+Shift+O",
    ActionRingIcon::Text,
);
const SWAP_FILL_AND_STROKE: Function = function(
    "illustrator.swap_fill_and_stroke",
    "Shift+X",
    ActionRingIcon::Swap,
);
const PATHFINDER_PANEL: Function = function(
    "illustrator.pathfinder_panel",
    "Cmd+Shift+F9",
    ActionRingIcon::Merge,
);

const GROUPS: &[Group] = &[
    Group {
        title_key: "illustrator.tools",
        functions: &[
            SELECTION_TOOL,
            DIRECT_SELECTION_TOOL,
            PEN_TOOL,
            TYPE_TOOL,
            BRUSH_TOOL,
            function(
                "illustrator.blob_brush_tool",
                "Shift+B",
                ActionRingIcon::PaintBucket,
            ),
            function("illustrator.pencil_tool", "N", ActionRingIcon::Feather),
            function("illustrator.eraser_tool", "Shift+E", ActionRingIcon::Eraser),
            function("illustrator.scissors_tool", "C", ActionRingIcon::Cut),
            RECTANGLE_TOOL,
            function("illustrator.ellipse_tool", "L", ActionRingIcon::Droplet),
            SHAPE_BUILDER_TOOL,
            function("illustrator.free_transform", "E", ActionRingIcon::Transform),
            function("illustrator.rotate_tool", "R", ActionRingIcon::Reload),
            function("illustrator.reflect_tool", "O", ActionRingIcon::Contrast),
            function("illustrator.scale_tool", "S", ActionRingIcon::Expand),
            function("illustrator.width_tool", "Shift+W", ActionRingIcon::Sliders),
            EYEDROPPER_TOOL,
            GRADIENT_TOOL,
            function("illustrator.artboard_tool", "Shift+O", ActionRingIcon::Crop),
        ],
    },
    Group {
        title_key: "illustrator.objects",
        functions: &[
            REDO,
            GROUP,
            function(
                "illustrator.ungroup",
                "Cmd+Shift+G",
                ActionRingIcon::Ungroup,
            ),
            CLIPPING_MASK,
            function("illustrator.compound_path", "Cmd+8", ActionRingIcon::Layers),
            JOIN_PATHS,
            TRANSFORM_AGAIN,
            CREATE_OUTLINES,
            function(
                "illustrator.paste_in_front",
                "Cmd+F",
                ActionRingIcon::BringForward,
            ),
            function(
                "illustrator.paste_in_back",
                "Cmd+B",
                ActionRingIcon::SendBackward,
            ),
            function(
                "illustrator.paste_in_place",
                "Cmd+Shift+V",
                ActionRingIcon::Paste,
            ),
            function(
                "illustrator.deselect",
                "Cmd+Shift+A",
                ActionRingIcon::Deselect,
            ),
        ],
    },
    Group {
        title_key: "illustrator.color_and_panels",
        functions: &[
            SWAP_FILL_AND_STROKE,
            function(
                "illustrator.toggle_fill_or_stroke",
                "X",
                ActionRingIcon::PaintBucket,
            ),
            function(
                "illustrator.default_fill_and_stroke",
                "D",
                ActionRingIcon::Palette,
            ),
            PATHFINDER_PANEL,
            ALIGN_PANEL,
            STROKE_PANEL,
            APPEARANCE_PANEL,
            LAYERS_PANEL,
        ],
    },
    Group {
        title_key: "illustrator.view",
        functions: &[
            function("illustrator.outline_view", "Cmd+Y", ActionRingIcon::Globe),
            function("illustrator.fit_artboard", "Cmd+0", ActionRingIcon::Monitor),
            ACTUAL_SIZE,
            function("illustrator.smart_guides", "Cmd+U", ActionRingIcon::Wand),
            RULERS,
            TOGGLE_PANELS,
            SCREEN_MODE,
        ],
    },
];

/// Undo and redo are left to the side buttons.
fn starter_set() -> Vec<(ActionRingSlot, ActionRingItem)> {
    vec![
        (
            ActionRingSlot::Top,
            folder(
                "illustrator.tools_folder",
                ActionRingIcon::Pen,
                [
                    (ActionRingSlot::Top, SELECTION_TOOL),
                    (ActionRingSlot::TopRight, DIRECT_SELECTION_TOOL),
                    (ActionRingSlot::Right, PEN_TOOL),
                    (ActionRingSlot::BottomRight, TYPE_TOOL),
                    (ActionRingSlot::Bottom, BRUSH_TOOL),
                    (ActionRingSlot::BottomLeft, RECTANGLE_TOOL),
                    (ActionRingSlot::Left, EYEDROPPER_TOOL),
                    (ActionRingSlot::TopLeft, SHAPE_BUILDER_TOOL),
                ],
            ),
        ),
        (ActionRingSlot::TopRight, GROUP.entry().into()),
        (ActionRingSlot::Right, CLIPPING_MASK.entry().into()),
        (ActionRingSlot::BottomRight, TRANSFORM_AGAIN.entry().into()),
        (
            ActionRingSlot::Bottom,
            folder(
                "illustrator.panels_folder",
                ActionRingIcon::Applications,
                [
                    (ActionRingSlot::Top, PATHFINDER_PANEL),
                    (ActionRingSlot::Right, ALIGN_PANEL),
                    (ActionRingSlot::BottomRight, STROKE_PANEL),
                    (ActionRingSlot::BottomLeft, APPEARANCE_PANEL),
                    (ActionRingSlot::Left, LAYERS_PANEL),
                ],
            ),
        ),
        (
            ActionRingSlot::BottomLeft,
            SWAP_FILL_AND_STROKE.entry().into(),
        ),
        (ActionRingSlot::Left, JOIN_PATHS.entry().into()),
        (ActionRingSlot::TopLeft, CREATE_OUTLINES.entry().into()),
    ]
}

/// As in Photoshop, except on macOS, where the tool cannot be told: with most
/// of Illustrator's tools the brush keys do nothing, and while text is being
/// edited they are typed into it.
fn mouse_controls() -> [(ButtonId, Action); 4] {
    let wheel = if cfg!(target_os = "macos") {
        ThumbwheelPreset::HorizontalScroll
    } else {
        ThumbwheelPreset::BrushSizeOrScroll
    }
    .pair();
    [
        (ButtonId::ThumbwheelScrollUp, wheel.forward),
        (ButtonId::ThumbwheelScrollDown, wheel.backward),
        (ButtonId::Back, Action::Undo),
        (ButtonId::Forward, REDO.action()),
    ]
}
