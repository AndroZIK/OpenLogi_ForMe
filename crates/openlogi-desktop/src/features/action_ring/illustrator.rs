//! Illustrator's functions and mouse controls.
//!
//! The chords are Illustrator's defaults that every keyboard layout can type.
//! Left out are those with punctuation, such as `Ctrl+]` to bring an object
//! forward, and those with Ctrl+Alt and a digit, which many European layouts
//! turn into a character. On Windows, [`IllustratorCommand`] runs those
//! commands, and others that have no default shortcut at all.

use openlogi_core::binding::{
    Action, ActionRingIcon, ActionRingItem, ActionRingSlot, ButtonId, IllustratorCommand,
};
use openlogi_core::config::AppControls;

use super::app_functions::{AppFunctions, Command, Function, Group, REDO, folder, function};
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
    matches: |file, _| file == "illustrator.exe" || file.starts_with("com.adobe.illustrator"),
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

const fn command(command: IllustratorCommand, icon: ActionRingIcon) -> Function {
    Function {
        name_key: command.translation_key(),
        command: Command::Illustrator(command),
        icon,
    }
}

const UNITE: Function = command(IllustratorCommand::Unite, ActionRingIcon::Plus);
const MINUS_FRONT: Function = command(IllustratorCommand::MinusFront, ActionRingIcon::Minus);
const INTERSECT: Function = command(IllustratorCommand::Intersect, ActionRingIcon::TwoLayers);
const EXCLUDE: Function = command(IllustratorCommand::Exclude, ActionRingIcon::Contrast);
const DIVIDE: Function = command(IllustratorCommand::Divide, ActionRingIcon::Grid);
const OUTLINE_STROKE: Function =
    command(IllustratorCommand::OutlineStroke, ActionRingIcon::Feather);
const EXPAND_APPEARANCE: Function =
    command(IllustratorCommand::ExpandAppearance, ActionRingIcon::Expand);
const TO_FRONT: Function = command(
    IllustratorCommand::BringToFront,
    ActionRingIcon::BringForward,
);
const FORWARD: Function = command(IllustratorCommand::BringForward, ActionRingIcon::ArrowUp);
const BACKWARD: Function = command(IllustratorCommand::SendBackward, ActionRingIcon::ArrowDown);
const TO_BACK: Function = command(IllustratorCommand::SendToBack, ActionRingIcon::SendBackward);
const ALIGN_LEFT: Function = command(IllustratorCommand::AlignLeft, ActionRingIcon::ArrowLeft);
const ALIGN_HORIZONTAL_CENTER: Function = command(
    IllustratorCommand::AlignHorizontalCenter,
    ActionRingIcon::Levels,
);
const ALIGN_RIGHT: Function = command(IllustratorCommand::AlignRight, ActionRingIcon::ArrowRight);
const ALIGN_TOP: Function = command(IllustratorCommand::AlignTop, ActionRingIcon::ArrowUp);
const ALIGN_VERTICAL_CENTER: Function = command(
    IllustratorCommand::AlignVerticalCenter,
    ActionRingIcon::Sliders,
);
const ALIGN_BOTTOM: Function = command(IllustratorCommand::AlignBottom, ActionRingIcon::ArrowDown);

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
const UNGROUP: Function = function(
    "illustrator.ungroup",
    "Cmd+Shift+G",
    ActionRingIcon::Ungroup,
);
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

const TOOLS: Group = Group {
    title_key: "illustrator.tools",
    description_key: None,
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
};

const OBJECTS: Group = Group {
    title_key: "illustrator.objects",
    description_key: None,
    functions: &[
        REDO,
        GROUP,
        UNGROUP,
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
};

const COLOR_AND_PANELS: Group = Group {
    title_key: "illustrator.color_and_panels",
    description_key: None,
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
};

const VIEW: Group = Group {
    title_key: "illustrator.view",
    description_key: None,
    functions: &[
        function("illustrator.outline_view", "Cmd+Y", ActionRingIcon::Globe),
        function("illustrator.fit_artboard", "Cmd+0", ActionRingIcon::Monitor),
        ACTUAL_SIZE,
        function("illustrator.smart_guides", "Cmd+U", ActionRingIcon::Wand),
        RULERS,
        TOGGLE_PANELS,
        SCREEN_MODE,
    ],
};

const PATHFINDER: Group = Group {
    title_key: "illustrator.pathfinder_and_paths",
    description_key: None,
    functions: &[
        UNITE,
        MINUS_FRONT,
        INTERSECT,
        EXCLUDE,
        DIVIDE,
        OUTLINE_STROKE,
        EXPAND_APPEARANCE,
    ],
};

const ARRANGE: Group = Group {
    title_key: "illustrator.arrange_and_align",
    description_key: None,
    functions: &[
        TO_FRONT,
        FORWARD,
        BACKWARD,
        TO_BACK,
        ALIGN_LEFT,
        ALIGN_HORIZONTAL_CENTER,
        ALIGN_RIGHT,
        ALIGN_TOP,
        ALIGN_VERTICAL_CENTER,
        ALIGN_BOTTOM,
        command(IllustratorCommand::Lock, ActionRingIcon::Lock),
        command(IllustratorCommand::UnlockAll, ActionRingIcon::Refresh),
        command(IllustratorCommand::Hide, ActionRingIcon::Ban),
        command(IllustratorCommand::ShowAll, ActionRingIcon::Monitor),
        command(
            IllustratorCommand::ReleaseClippingMask,
            ActionRingIcon::Layers,
        ),
    ],
};

/// Nothing runs an [`IllustratorCommand`] on macOS.
const GROUPS: &[Group] = if cfg!(target_os = "macos") {
    &[TOOLS, OBJECTS, COLOR_AND_PANELS, VIEW]
} else {
    &[TOOLS, PATHFINDER, ARRANGE, OBJECTS, COLOR_AND_PANELS, VIEW]
};

/// Undo and redo are left to the side buttons.
fn starter_set() -> Vec<(ActionRingSlot, ActionRingItem)> {
    use ActionRingSlot::{Bottom, BottomLeft, BottomRight, Left, Right, Top, TopLeft, TopRight};
    let tools = folder(
        "illustrator.tools_folder",
        ActionRingIcon::Pen,
        [
            (Top, SELECTION_TOOL),
            (TopRight, DIRECT_SELECTION_TOOL),
            (Right, PEN_TOOL),
            (BottomRight, TYPE_TOOL),
            (Bottom, BRUSH_TOOL),
            (BottomLeft, RECTANGLE_TOOL),
            (Left, EYEDROPPER_TOOL),
            (TopLeft, SHAPE_BUILDER_TOOL),
        ],
    );
    let (top_right, bottom_right, bottom) = if cfg!(target_os = "macos") {
        (
            GROUP.entry().into(),
            TRANSFORM_AGAIN.entry().into(),
            panels(),
        )
    } else {
        (pathfinder(), arrange(), align())
    };
    vec![
        (Top, tools),
        (TopRight, top_right),
        (Right, CLIPPING_MASK.entry().into()),
        (BottomRight, bottom_right),
        (Bottom, bottom),
        (BottomLeft, SWAP_FILL_AND_STROKE.entry().into()),
        (Left, JOIN_PATHS.entry().into()),
        (TopLeft, CREATE_OUTLINES.entry().into()),
    ]
}

fn panels() -> ActionRingItem {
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
    )
}

fn pathfinder() -> ActionRingItem {
    folder(
        "illustrator.pathfinder_folder",
        ActionRingIcon::Merge,
        [
            (ActionRingSlot::Top, UNITE),
            (ActionRingSlot::TopRight, MINUS_FRONT),
            (ActionRingSlot::Right, INTERSECT),
            (ActionRingSlot::BottomRight, EXCLUDE),
            (ActionRingSlot::Bottom, DIVIDE),
            (ActionRingSlot::BottomLeft, OUTLINE_STROKE),
            (ActionRingSlot::Left, EXPAND_APPEARANCE),
            (ActionRingSlot::TopLeft, PATHFINDER_PANEL),
        ],
    )
}

fn arrange() -> ActionRingItem {
    folder(
        "illustrator.arrange_folder",
        ActionRingIcon::Layers,
        [
            (ActionRingSlot::Top, TO_FRONT),
            (ActionRingSlot::TopRight, FORWARD),
            (ActionRingSlot::BottomRight, BACKWARD),
            (ActionRingSlot::Bottom, TO_BACK),
            (ActionRingSlot::BottomLeft, UNGROUP),
            (ActionRingSlot::TopLeft, GROUP),
        ],
    )
}

/// Each edge lies in its own direction.
fn align() -> ActionRingItem {
    folder(
        "illustrator.align_folder",
        ActionRingIcon::Levels,
        [
            (ActionRingSlot::Top, ALIGN_TOP),
            (ActionRingSlot::TopRight, ALIGN_HORIZONTAL_CENTER),
            (ActionRingSlot::Right, ALIGN_RIGHT),
            (ActionRingSlot::Bottom, ALIGN_BOTTOM),
            (ActionRingSlot::BottomLeft, ALIGN_VERTICAL_CENTER),
            (ActionRingSlot::Left, ALIGN_LEFT),
        ],
    )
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
