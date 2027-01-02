//! The functions and mouse controls of both Lightrooms.
//!
//! Lightroom Classic and Lightroom are separate applications with separate
//! shortcuts, but on Windows both are `lightroom.exe`, so only the folder they
//! are installed in tells them apart.
//!
//! No chord needs a bracket, a slash, or an apostrophe, which many keyboards
//! have on AltGr or not at all. Brush sizes, photo rotation, and virtual copies
//! are left out for that reason.

use openlogi_core::binding::{Action, ActionRingIcon, ActionRingItem, ActionRingSlot, ButtonId};
use openlogi_core::config::AppControls;

use super::app_functions::{AppFunctions, Function, Group, REDO, folder, function};
use crate::features::mouse::thumbwheel::ThumbwheelPreset;

/// Lightroom's default folder below Program Files.
const CLOUD_FOLDER: &str = "adobe lightroom cc";

/// Lightroom Classic.
pub(crate) const CLASSIC: AppFunctions = AppFunctions {
    id: "lightroom-classic",
    title_key: "lightroom.functions",
    description_key: "lightroom.functions_description",
    use_starter_set_key: "lightroom.use_starter_set",
    matches: |file, folder| {
        (file == "lightroom.exe" && folder != CLOUD_FOLDER)
            || file.starts_with("com.adobe.lightroomclassic")
    },
    groups: CLASSIC_GROUPS,
    starter_set: classic_starter_set,
    mouse_controls,
    marker: AppControls::LightroomClassic,
    profile: if cfg!(target_os = "windows") {
        Some("exe:lightroom.exe")
    } else if cfg!(target_os = "macos") {
        Some("com.adobe.LightroomClassicCC7")
    } else {
        None
    },
};

/// The Lightroom that keeps its photos in Adobe's cloud.
pub(crate) const CLOUD: AppFunctions = AppFunctions {
    id: "lightroom",
    title_key: "lightroom.cloud_functions",
    description_key: "lightroom.cloud_functions_description",
    use_starter_set_key: "lightroom.use_cloud_starter_set",
    matches: |file, folder| {
        (file == "lightroom.exe" && folder == CLOUD_FOLDER) || file == "com.adobe.lightroomcc"
    },
    groups: CLOUD_GROUPS,
    starter_set: cloud_starter_set,
    mouse_controls,
    marker: AppControls::Lightroom,
    // A full path wins over the `exe:` key of Lightroom Classic.
    profile: if cfg!(target_os = "windows") {
        Some(r"c:\program files\adobe\adobe lightroom cc\lightroom.exe")
    } else if cfg!(target_os = "macos") {
        Some("com.adobe.lightroomCC")
    } else {
        None
    },
};

const PICK_ICON: ActionRingIcon = ActionRingIcon::Heart;

const BEFORE_AFTER: Function = function("lightroom.before_after", "Y", ActionRingIcon::Swap);
const AUTO_TONE: Function = function("lightroom.auto_tone", "Cmd+U", ActionRingIcon::Wand);
const CROP: Function = function("lightroom.crop", "R", ActionRingIcon::Crop);
const REMOVE: Function = function("lightroom.remove_tool", "Q", ActionRingIcon::Bandage);
const COPY_SETTINGS: Function = function(
    "lightroom.copy_settings",
    "Cmd+Shift+C",
    ActionRingIcon::Copy,
);
const PASTE_SETTINGS: Function = function(
    "lightroom.paste_settings",
    "Cmd+Shift+V",
    ActionRingIcon::Paste,
);

const MASKING_PANEL: Function =
    function("lightroom.masking_panel", "Shift+W", ActionRingIcon::Layers);
const BRUSH: Function = function("lightroom.brush_mask", "K", ActionRingIcon::Brush);
const LINEAR: Function = function("lightroom.linear_gradient", "M", ActionRingIcon::Gradient);
const RADIAL: Function = function(
    "lightroom.radial_gradient",
    "Shift+M",
    ActionRingIcon::Aperture,
);
const COLOR_RANGE: Function = function("lightroom.color_range", "Shift+J", ActionRingIcon::Palette);
const LUMINANCE_RANGE: Function = function(
    "lightroom.luminance_range",
    "Shift+Q",
    ActionRingIcon::Levels,
);
const OVERLAY: Function = function("lightroom.mask_overlay", "O", ActionRingIcon::Scan);

const PICK: Function = function("lightroom.pick", "P", PICK_ICON);
const REJECT: Function = function("lightroom.reject", "X", ActionRingIcon::Ban);
const UNFLAG: Function = function("lightroom.unflag", "U", ActionRingIcon::Deselect);
const STARS: [Function; 5] = [
    function("lightroom.stars_1", "1", ActionRingIcon::Star),
    function("lightroom.stars_2", "2", ActionRingIcon::Star),
    function("lightroom.stars_3", "3", ActionRingIcon::Star),
    function("lightroom.stars_4", "4", ActionRingIcon::Star),
    function("lightroom.stars_5", "5", ActionRingIcon::Star),
];

const GRID: Function = function("lightroom.library_grid", "G", ActionRingIcon::Grid);
const PREVIOUS_PHOTO: Function = function(
    "lightroom.previous_photo",
    "Left",
    ActionRingIcon::ArrowLeft,
);
const NEXT_PHOTO: Function = function("lightroom.next_photo", "Right", ActionRingIcon::ArrowRight);

const CLASSIC_GROUPS: &[Group] = &[
    Group {
        title_key: "lightroom.editing",
        description_key: None,
        functions: &[
            BEFORE_AFTER,
            AUTO_TONE,
            function(
                "lightroom.auto_white_balance",
                "Cmd+Shift+U",
                ActionRingIcon::Droplet,
            ),
            function("lightroom.white_balance_tool", "W", ActionRingIcon::Pipette),
            CROP,
            REMOVE,
            function("lightroom.black_and_white", "V", ActionRingIcon::Contrast),
            COPY_SETTINGS,
            PASTE_SETTINGS,
            function(
                "lightroom.paste_previous",
                "Cmd+Alt+V",
                ActionRingIcon::Stamp,
            ),
            function(
                "lightroom.reset_settings",
                "Cmd+Shift+R",
                ActionRingIcon::Reload,
            ),
            REDO,
        ],
    },
    Group {
        title_key: "lightroom.masks",
        description_key: None,
        functions: &[
            MASKING_PANEL,
            BRUSH,
            LINEAR,
            RADIAL,
            COLOR_RANGE,
            LUMINANCE_RANGE,
            OVERLAY,
        ],
    },
    Group {
        title_key: "lightroom.rating",
        description_key: None,
        functions: &[
            PICK, REJECT, UNFLAG, STARS[0], STARS[1], STARS[2], STARS[3], STARS[4],
        ],
    },
    Group {
        title_key: "lightroom.view",
        description_key: None,
        functions: &[
            GRID,
            function("lightroom.single_photo", "E", ActionRingIcon::Monitor),
            function("lightroom.develop_module", "D", ActionRingIcon::Sliders),
            function("lightroom.toggle_zoom", "Z", ActionRingIcon::ZoomIn),
            PREVIOUS_PHOTO,
            NEXT_PHOTO,
            function("lightroom.export", "Cmd+Shift+E", ActionRingIcon::File),
        ],
    },
];

const CLOUD_AUTO_TONE: Function = function("lightroom.auto_tone", "Shift+A", ActionRingIcon::Wand);
const CLOUD_CROP: Function = function("lightroom.crop", "C", ActionRingIcon::Crop);
const CLOUD_REMOVE: Function = function("lightroom.remove_tool", "H", ActionRingIcon::Bandage);
const CLOUD_COPY: Function = function("lightroom.copy_settings", "Cmd+C", ActionRingIcon::Copy);
const CLOUD_PASTE: Function = function("lightroom.paste_settings", "Cmd+V", ActionRingIcon::Paste);
const CLOUD_PRESETS: Function = function("lightroom.presets", "Shift+P", ActionRingIcon::Palette);
const CLOUD_BRUSH: Function = function("lightroom.brush_mask", "B", ActionRingIcon::Brush);
const CLOUD_LINEAR: Function = function("lightroom.linear_gradient", "L", ActionRingIcon::Gradient);
const CLOUD_RADIAL: Function = function("lightroom.radial_gradient", "R", ActionRingIcon::Aperture);
const CLOUD_PICK: Function = function("lightroom.pick", "Z", PICK_ICON);

const CLOUD_GROUPS: &[Group] = &[
    Group {
        title_key: "lightroom.editing",
        description_key: None,
        functions: &[
            CLOUD_AUTO_TONE,
            CLOUD_CROP,
            CLOUD_REMOVE,
            CLOUD_PRESETS,
            CLOUD_COPY,
            CLOUD_PASTE,
            REDO,
        ],
    },
    Group {
        title_key: "lightroom.masks",
        description_key: None,
        functions: &[CLOUD_BRUSH, CLOUD_LINEAR, CLOUD_RADIAL, OVERLAY],
    },
    Group {
        title_key: "lightroom.rating",
        description_key: None,
        functions: &[
            CLOUD_PICK, REJECT, UNFLAG, STARS[0], STARS[1], STARS[2], STARS[3], STARS[4],
        ],
    },
    Group {
        title_key: "lightroom.view",
        description_key: None,
        functions: &[
            GRID,
            function("lightroom.single_photo", "D", ActionRingIcon::Monitor),
            function("lightroom.edit_panel", "E", ActionRingIcon::Sliders),
            function("lightroom.toggle_zoom", "Space", ActionRingIcon::ZoomIn),
            PREVIOUS_PHOTO,
            NEXT_PHOTO,
            function("lightroom.export", "Shift+E", ActionRingIcon::File),
        ],
    },
];

fn classic_starter_set() -> Vec<(ActionRingSlot, ActionRingItem)> {
    use ActionRingSlot as Slot;

    let masks = folder(
        "lightroom.masks",
        ActionRingIcon::Layers,
        [
            (Slot::Top, MASKING_PANEL),
            (Slot::TopRight, BRUSH),
            (Slot::Right, LINEAR),
            (Slot::BottomRight, RADIAL),
            (Slot::Bottom, OVERLAY),
            (Slot::BottomLeft, COLOR_RANGE),
            (Slot::Left, LUMINANCE_RANGE),
        ],
    );
    vec![
        (Slot::Top, BEFORE_AFTER.entry().into()),
        (Slot::TopRight, COPY_SETTINGS.entry().into()),
        (Slot::Right, PASTE_SETTINGS.entry().into()),
        (Slot::BottomRight, masks),
        (Slot::Bottom, CROP.entry().into()),
        (Slot::BottomLeft, rating(PICK)),
        (Slot::Left, AUTO_TONE.entry().into()),
        (Slot::TopLeft, REMOVE.entry().into()),
    ]
}

/// Lightroom's before and after is a backslash, so its presets take that slot.
fn cloud_starter_set() -> Vec<(ActionRingSlot, ActionRingItem)> {
    use ActionRingSlot as Slot;

    let masks = folder(
        "lightroom.masks",
        ActionRingIcon::Layers,
        [
            (Slot::TopRight, CLOUD_BRUSH),
            (Slot::Right, CLOUD_LINEAR),
            (Slot::BottomRight, CLOUD_RADIAL),
            (Slot::Bottom, OVERLAY),
        ],
    );
    vec![
        (Slot::Top, CLOUD_PRESETS.entry().into()),
        (Slot::TopRight, CLOUD_COPY.entry().into()),
        (Slot::Right, CLOUD_PASTE.entry().into()),
        (Slot::BottomRight, masks),
        (Slot::Bottom, CLOUD_CROP.entry().into()),
        (Slot::BottomLeft, rating(CLOUD_PICK)),
        (Slot::Left, CLOUD_AUTO_TONE.entry().into()),
        (Slot::TopLeft, CLOUD_REMOVE.entry().into()),
    ]
}

/// The stars go round clockwise between the two flags.
fn rating(pick: Function) -> ActionRingItem {
    use ActionRingSlot as Slot;

    folder(
        "lightroom.rating",
        ActionRingIcon::Star,
        [
            (Slot::Top, pick),
            (Slot::TopRight, STARS[0]),
            (Slot::Right, STARS[1]),
            (Slot::BottomRight, STARS[2]),
            (Slot::Bottom, STARS[3]),
            (Slot::BottomLeft, STARS[4]),
            (Slot::Left, UNFLAG),
            (Slot::TopLeft, REJECT),
        ],
    )
}

/// The thumb wheel moves the slider under the pointer. The side buttons undo
/// and redo, as in Photoshop.
fn mouse_controls() -> [(ButtonId, Action); 4] {
    let wheel = ThumbwheelPreset::Slider.pair();
    [
        (ButtonId::ThumbwheelScrollUp, wheel.forward),
        (ButtonId::ThumbwheelScrollDown, wheel.backward),
        (ButtonId::Back, Action::Undo),
        (ButtonId::Forward, REDO.action()),
    ]
}
