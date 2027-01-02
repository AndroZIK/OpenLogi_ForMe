//! Figma's functions and mouse controls, for its desktop app. In a browser the
//! foreground application is the browser, whichever page is open.
//!
//! Figma moves its bracket, backslash, and quote shortcuts to other keys
//! depending on the keyboard layout chosen in its preferences, so none of them
//! is here. `Ctrl+Alt` is `AltGr` on many layouts, and users report that Figma
//! misses such a chord where it types a character. That leaves out "Use as
//! mask": a Norwegian keyboard types `µ` with `Ctrl+Alt+M`.

use openlogi_core::binding::{Action, ActionRingIcon, ActionRingItem, ActionRingSlot, ButtonId};
use openlogi_core::config::AppControls;

use super::app_functions::{AppFunctions, Function, Group, REDO, folder, function};
use crate::features::mouse::thumbwheel::ThumbwheelPreset;

pub(crate) const APP: AppFunctions = AppFunctions {
    id: "figma",
    title_key: "figma.functions",
    description_key: "figma.functions_description",
    use_starter_set_key: "figma.use_starter_set",
    matches: |file, _| file == "figma.exe" || file == "com.figma.desktop",
    groups: GROUPS,
    starter_set,
    mouse_controls,
    marker: AppControls::Figma,
    // Each update installs into a new folder, which a full path would not follow.
    profile: if cfg!(target_os = "windows") {
        Some("exe:figma.exe")
    } else if cfg!(target_os = "macos") {
        Some("com.figma.Desktop")
    } else {
        None
    },
};

const ACTIONS_MENU: Function = function("figma.actions_menu", "Cmd+K", ActionRingIcon::Search);
const AUTO_LAYOUT: Function = function("figma.auto_layout", "Shift+A", ActionRingIcon::Grid);
const FRAME_SELECTION: Function =
    function("figma.frame_selection", "Cmd+Alt+G", ActionRingIcon::Scan);
const CREATE_COMPONENT: Function =
    function("figma.create_component", "Cmd+Alt+K", ActionRingIcon::Plus);
const COPY_PROPERTIES: Function = function(
    "figma.copy_properties",
    "Cmd+Alt+C",
    ActionRingIcon::Pipette,
);
const PASTE_PROPERTIES: Function = function(
    "figma.paste_properties",
    "Cmd+Alt+V",
    ActionRingIcon::PaintBucket,
);

const ALIGN_LEFT: Function = function("figma.align_left", "Alt+A", ActionRingIcon::ArrowLeft);
const ALIGN_RIGHT: Function = function("figma.align_right", "Alt+D", ActionRingIcon::ArrowRight);
const ALIGN_TOP: Function = function("figma.align_top", "Alt+W", ActionRingIcon::ArrowUp);
const ALIGN_BOTTOM: Function = function("figma.align_bottom", "Alt+S", ActionRingIcon::ArrowDown);
const ALIGN_HORIZONTAL_CENTERS: Function = function(
    "figma.align_horizontal_centers",
    "Alt+H",
    ActionRingIcon::Move,
);
const ALIGN_VERTICAL_CENTERS: Function = function(
    "figma.align_vertical_centers",
    "Alt+V",
    ActionRingIcon::Move,
);
const TIDY_UP: Function = function(
    "figma.tidy_up",
    if cfg!(target_os = "macos") {
        "Ctrl+Alt+T"
    } else {
        "Cmd+Alt+Shift+T"
    },
    ActionRingIcon::Wand,
);
const DISTRIBUTE_HORIZONTALLY: Function = function(
    "figma.distribute_horizontally",
    if cfg!(target_os = "macos") {
        "Ctrl+Alt+H"
    } else {
        "Alt+Shift+H"
    },
    ActionRingIcon::Levels,
);
const DISTRIBUTE_VERTICALLY: Function = function(
    "figma.distribute_vertically",
    if cfg!(target_os = "macos") {
        "Ctrl+Alt+V"
    } else {
        "Alt+Shift+V"
    },
    ActionRingIcon::Levels,
);

const ZOOM_TO_FIT: Function = function("figma.zoom_to_fit", "Shift+1", ActionRingIcon::Expand);
const ZOOM_TO_SELECTION: Function =
    function("figma.zoom_to_selection", "Shift+2", ActionRingIcon::ZoomIn);
const ACTUAL_SIZE: Function = function("figma.actual_size", "Shift+0", ActionRingIcon::ImageSize);
const NEXT_FRAME: Function = function("figma.next_frame", "N", ActionRingIcon::ArrowRight);
const PREVIOUS_FRAME: Function =
    function("figma.previous_frame", "Shift+N", ActionRingIcon::ArrowLeft);
const RULERS: Function = function("figma.rulers", "Shift+R", ActionRingIcon::Ruler);
const LAYOUT_GUIDES: Function = function(
    "figma.layout_guides",
    "Shift+G",
    ActionRingIcon::Applications,
);
const DEV_MODE: Function = function("figma.dev_mode", "Shift+D", ActionRingIcon::Terminal);

const GROUPS: &[Group] = &[
    Group {
        title_key: "figma.layout",
        description_key: None,
        functions: &[
            AUTO_LAYOUT,
            function(
                "figma.remove_auto_layout",
                "Alt+Shift+A",
                ActionRingIcon::Ban,
            ),
            FRAME_SELECTION,
            function("figma.group_selection", "Cmd+G", ActionRingIcon::Group),
            function("figma.ungroup", "Cmd+Shift+G", ActionRingIcon::Ungroup),
            function("figma.show_hide", "Cmd+Shift+H", ActionRingIcon::Contrast),
            function("figma.lock", "Cmd+Shift+L", ActionRingIcon::Lock),
            function("figma.flip_horizontal", "Shift+H", ActionRingIcon::Swap),
            function("figma.flip_vertical", "Shift+V", ActionRingIcon::Swap),
        ],
    },
    Group {
        title_key: "figma.align",
        description_key: None,
        functions: &[
            ALIGN_LEFT,
            ALIGN_HORIZONTAL_CENTERS,
            ALIGN_RIGHT,
            ALIGN_TOP,
            ALIGN_VERTICAL_CENTERS,
            ALIGN_BOTTOM,
            TIDY_UP,
            DISTRIBUTE_HORIZONTALLY,
            DISTRIBUTE_VERTICALLY,
        ],
    },
    Group {
        title_key: "figma.components",
        description_key: None,
        functions: &[
            CREATE_COMPONENT,
            function(
                "figma.detach_instance",
                "Cmd+Alt+B",
                ActionRingIcon::Ungroup,
            ),
            COPY_PROPERTIES,
            PASTE_PROPERTIES,
            function(
                "figma.paste_to_replace",
                "Cmd+Shift+R",
                ActionRingIcon::Paste,
            ),
            function("figma.duplicate", "Cmd+D", ActionRingIcon::Copy),
            REDO,
        ],
    },
    Group {
        title_key: "figma.view",
        description_key: None,
        functions: &[
            ACTIONS_MENU,
            ZOOM_TO_FIT,
            ZOOM_TO_SELECTION,
            ACTUAL_SIZE,
            NEXT_FRAME,
            PREVIOUS_FRAME,
            RULERS,
            LAYOUT_GUIDES,
            DEV_MODE,
            function("figma.present", "Cmd+Alt+Enter", ActionRingIcon::Play),
            function("figma.export", "Cmd+Shift+E", ActionRingIcon::Save),
        ],
    },
    Group {
        title_key: "figma.tools",
        description_key: None,
        functions: &[
            function("figma.move_tool", "V", ActionRingIcon::Pointer),
            function("figma.scale_tool", "K", ActionRingIcon::Transform),
            function("figma.frame_tool", "F", ActionRingIcon::Crop),
            function("figma.rectangle_tool", "R", ActionRingIcon::Deselect),
            function("figma.pen_tool", "P", ActionRingIcon::Pen),
            function("figma.text_tool", "T", ActionRingIcon::Text),
            function("figma.comment_tool", "C", ActionRingIcon::Bell),
            function("figma.eyedropper_tool", "I", ActionRingIcon::Pipette),
        ],
    },
];

/// In the alignment folder each side lies in its own direction.
fn starter_set() -> Vec<(ActionRingSlot, ActionRingItem)> {
    use ActionRingSlot as Slot;

    vec![
        (Slot::Top, AUTO_LAYOUT.entry().into()),
        (Slot::TopRight, FRAME_SELECTION.entry().into()),
        (
            Slot::Right,
            folder(
                "figma.align_folder",
                ActionRingIcon::Move,
                [
                    (Slot::Top, ALIGN_TOP),
                    (Slot::TopRight, ALIGN_VERTICAL_CENTERS),
                    (Slot::Right, ALIGN_RIGHT),
                    (Slot::Bottom, ALIGN_BOTTOM),
                    (Slot::BottomLeft, TIDY_UP),
                    (Slot::Left, ALIGN_LEFT),
                    (Slot::TopLeft, ALIGN_HORIZONTAL_CENTERS),
                ],
            ),
        ),
        (Slot::BottomRight, CREATE_COMPONENT.entry().into()),
        (
            Slot::Bottom,
            folder(
                "figma.view_folder",
                ActionRingIcon::ZoomIn,
                [
                    (Slot::Top, ZOOM_TO_FIT),
                    (Slot::TopRight, ZOOM_TO_SELECTION),
                    (Slot::Right, NEXT_FRAME),
                    (Slot::BottomRight, LAYOUT_GUIDES),
                    (Slot::Bottom, ACTUAL_SIZE),
                    (Slot::BottomLeft, RULERS),
                    (Slot::Left, PREVIOUS_FRAME),
                    (Slot::TopLeft, DEV_MODE),
                ],
            ),
        ),
        (Slot::BottomLeft, PASTE_PROPERTIES.entry().into()),
        (Slot::Left, COPY_PROPERTIES.entry().into()),
        (Slot::TopLeft, ACTIONS_MENU.entry().into()),
    ]
}

/// The wheel pans sideways, which Figma otherwise wants Shift held for;
/// [`ThumbwheelPreset::Zoom`] is there to choose instead. The scrolling is set here although it is also the default, so that it does not follow a
/// default profile that uses the wheel for something else.
fn mouse_controls() -> [(ButtonId, Action); 4] {
    let wheel = ThumbwheelPreset::HorizontalScroll.pair();
    [
        (ButtonId::ThumbwheelScrollUp, wheel.forward),
        (ButtonId::ThumbwheelScrollDown, wheel.backward),
        (ButtonId::Back, Action::Undo),
        (ButtonId::Forward, REDO.action()),
    ]
}
