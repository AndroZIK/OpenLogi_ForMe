//! Photoshop's functions and mouse controls.

use openlogi_core::app::AppAliases;
use openlogi_core::binding::{
    Action, ActionRingEntry, ActionRingFolder, ActionRingIcon, ActionRingItem, ActionRingSlot,
    ButtonId, PhotoshopAdjustment, RingAction,
};
use openlogi_core::config::{AppControls, DeviceConfig};

use super::app_functions::{AppFunctions, Command, Function, Group, REDO, function};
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
pub(crate) const CURVES: Function = function("photoshop.curves", "Cmd+M", ActionRingIcon::Curves);

/// Only Windows lets another program run a script in Photoshop.
const SLIDERS_WORK: bool = cfg!(any(target_os = "windows", test));

const fn slider(adjustment: PhotoshopAdjustment) -> Function {
    Function {
        name_key: adjustment.translation_key(),
        command: Command::Adjust(adjustment),
        icon: ActionRingIcon::for_adjustment(adjustment),
    }
}

const EXPOSURE: Function = slider(PhotoshopAdjustment::Exposure);
const BRIGHTNESS: Function = slider(PhotoshopAdjustment::Brightness);
const CONTRAST: Function = slider(PhotoshopAdjustment::Contrast);
const VIBRANCE: Function = slider(PhotoshopAdjustment::Vibrance);
const SATURATION: Function = slider(PhotoshopAdjustment::Saturation);
const TEMPERATURE: Function = slider(PhotoshopAdjustment::Temperature);
const TINT: Function = slider(PhotoshopAdjustment::Tint);
const LAYER_OPACITY: Function = slider(PhotoshopAdjustment::LayerOpacity);

const ADJUSTMENTS: Group = Group {
    title_key: "photoshop.adjustments",
    description_key: Some("photoshop.adjustments_description"),
    functions: if SLIDERS_WORK {
        &[
            EXPOSURE,
            slider(PhotoshopAdjustment::Offset),
            slider(PhotoshopAdjustment::Gamma),
            BRIGHTNESS,
            CONTRAST,
            VIBRANCE,
            TEMPERATURE,
            TINT,
            slider(PhotoshopAdjustment::Hue),
            SATURATION,
            slider(PhotoshopAdjustment::Lightness),
            slider(PhotoshopAdjustment::CyanRed),
            slider(PhotoshopAdjustment::MagentaGreen),
            slider(PhotoshopAdjustment::YellowBlue),
            LAYER_OPACITY,
            slider(PhotoshopAdjustment::LayerFill),
            slider(PhotoshopAdjustment::Clarity),
            slider(PhotoshopAdjustment::Dehaze),
            slider(PhotoshopAdjustment::Grain),
            slider(PhotoshopAdjustment::Highlights),
            slider(PhotoshopAdjustment::Shadows),
            slider(PhotoshopAdjustment::Whites),
            slider(PhotoshopAdjustment::Blacks),
        ]
    } else {
        &[]
    },
};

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
    ADJUSTMENTS,
    Group::new(
        "photoshop.tools",
        &[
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
    ),
    Group::new(
        "photoshop.color_and_brush",
        &[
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
    ),
    Group::new(
        "photoshop.layers",
        &[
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
    ),
    Group::new(
        "photoshop.selection",
        &[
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
    ),
    Group::new(
        "photoshop.image",
        &[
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
    ),
    Group::new(
        "photoshop.view",
        &[
            function("photoshop.fit_on_screen", "Cmd+0", ActionRingIcon::Monitor),
            ACTUAL_SIZE,
            RULERS,
            TOGGLE_PANELS,
            SCREEN_MODE,
        ],
    ),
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
        .chain(SLIDERS_WORK.then(|| (ADJUSTMENTS_SLOT, adjustments_folder().into())))
        .collect()
}

/// Curves are in the starter set where the sliders do not work.
const ADJUSTMENTS_SLOT: ActionRingSlot = ActionRingSlot::TopLeft;

fn adjustments_folder() -> ActionRingFolder {
    let slots = [
        (ActionRingSlot::Top, EXPOSURE),
        (ActionRingSlot::TopRight, CONTRAST),
        (ActionRingSlot::Right, BRIGHTNESS),
        (ActionRingSlot::BottomRight, VIBRANCE),
        (ActionRingSlot::Bottom, LAYER_OPACITY),
        (ActionRingSlot::BottomLeft, SATURATION),
        (ActionRingSlot::Left, TINT),
        (ActionRingSlot::TopLeft, TEMPERATURE),
    ]
    .map(|(slot, function)| (slot, function.entry()));
    ActionRingFolder::presented(
        Some(ActionRingIcon::Sliders),
        Some(rust_i18n::t!("photoshop.adjustments_folder").into_owned()),
        slots.into(),
    )
}

/// Puts the folder on a ring an earlier version filled, where Curves still are.
pub(crate) fn add_adjustments(device: &mut DeviceConfig, aliases: &AppAliases) {
    if !SLIDERS_WORK {
        return;
    }
    for (key, layout) in &mut device.action_ring.per_app {
        if APP.applies_to_profile(key, aliases)
            && layout
                .entry(ADJUSTMENTS_SLOT)
                .and_then(|entry| APP.function_of(entry))
                == Some(CURVES)
        {
            layout
                .slots
                .insert(ADJUSTMENTS_SLOT, adjustments_folder().into());
        }
    }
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
