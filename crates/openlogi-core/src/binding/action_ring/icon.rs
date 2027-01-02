use serde::{Deserialize, Serialize};

use super::super::{Action, PhotoshopAdjustment};

/// Variant names are persisted in TOML and declaration order is part of the
/// agent IPC wire format, so variants are append-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, strum::VariantArray)]
pub enum ActionRingIcon {
    /// Pointer click glyph.
    Pointer,
    /// Physical mouse glyph.
    Mouse,
    /// Copy glyph.
    Copy,
    /// Clipboard/paste glyph.
    Paste,
    /// Scissors/cut glyph.
    Cut,
    /// Search glyph.
    Search,
    /// Save glyph.
    Save,
    /// Keyboard glyph.
    Keyboard,
    /// Application grid glyph.
    Applications,
    /// Actions grid glyph.
    Grid,
    /// Layer stack glyph.
    Layers,
    /// Display glyph.
    Monitor,
    /// Lock glyph.
    Lock,
    /// Camera glyph.
    Camera,
    /// Playback glyph.
    Play,
    /// Audio glyph.
    Volume,
    /// Gauge glyph.
    Gauge,
    /// Refresh glyph.
    Refresh,
    /// Up arrow glyph.
    ArrowUp,
    /// Down arrow glyph.
    ArrowDown,
    /// Left arrow glyph.
    ArrowLeft,
    /// Right arrow glyph.
    ArrowRight,
    /// Undo glyph.
    Undo,
    /// Redo glyph.
    Redo,
    /// Selection checklist glyph.
    SelectAll,
    /// Circular back glyph.
    MouseBack,
    /// Circular forward glyph.
    MouseForward,
    /// New-tab glyph.
    NewTab,
    /// Close-tab glyph.
    CloseTab,
    /// Reopen-tab glyph.
    ReopenTab,
    /// Next-tab glyph.
    NextTab,
    /// Previous-tab glyph.
    PreviousTab,
    /// Reload glyph.
    Reload,
    /// Previous-desktop glyph.
    PreviousDesktop,
    /// Next-desktop glyph.
    NextDesktop,
    /// Previous-track glyph.
    PreviousTrack,
    /// Next-track glyph.
    NextTrack,
    /// Lower-volume glyph.
    VolumeDown,
    /// Muted-volume glyph.
    Mute,
    /// Horizontal scroll-left glyph.
    ScrollLeft,
    /// Horizontal scroll-right glyph.
    ScrollRight,
    /// Folder glyph.
    Folder,
    /// File glyph.
    File,
    /// Globe glyph.
    Globe,
    /// Terminal glyph.
    Terminal,
    /// Settings glyph.
    Settings,
    /// Star glyph.
    Star,
    /// Heart glyph.
    Heart,
    /// Calendar glyph.
    Calendar,
    /// Notification bell glyph.
    Bell,
    /// User glyph.
    User,
    /// Color palette glyph.
    Palette,
    /// Open book glyph.
    Book,
    /// Prohibited action glyph.
    Ban,
    /// Easy-Switch channel 1 glyph.
    Channel1,
    /// Easy-Switch channel 2 glyph.
    Channel2,
    /// Easy-Switch channel 3 glyph.
    Channel3,
    /// Four-way move glyph.
    Move,
    /// Paint brush glyph.
    Brush,
    /// Eraser glyph.
    Eraser,
    /// Rubber stamp glyph.
    Stamp,
    /// Adhesive bandage glyph.
    Bandage,
    /// Lasso glyph.
    Lasso,
    /// Magic wand glyph.
    Wand,
    /// Crop frame glyph.
    Crop,
    /// Eyedropper glyph.
    Pipette,
    /// Letter T glyph.
    Text,
    /// Vector pen glyph.
    Pen,
    /// Two blended circles glyph.
    Gradient,
    /// Circled plus glyph.
    Plus,
    /// Circled minus glyph.
    Minus,
    /// Opposed arrows glyph.
    Swap,
    /// Paint bucket glyph.
    PaintBucket,
    /// Droplet glyph.
    Droplet,
    /// Scan frame glyph.
    Scan,
    /// Layer stack with a plus glyph.
    NewLayer,
    /// Two-layer stack glyph.
    TwoLayers,
    /// Grouped objects glyph.
    Group,
    /// Ungrouped objects glyph.
    Ungroup,
    /// Merging lines glyph.
    Merge,
    /// Raised object glyph.
    BringForward,
    /// Lowered object glyph.
    SendBackward,
    /// Dashed square glyph.
    Deselect,
    /// Feather glyph.
    Feather,
    /// Half-filled circle glyph.
    Contrast,
    /// Scaling corner glyph.
    Transform,
    /// Column chart glyph.
    Levels,
    /// Curve chart glyph.
    Curves,
    /// Sliders glyph.
    Sliders,
    /// Image resize glyph.
    ImageSize,
    /// Expanding corners glyph.
    Expand,
    /// Camera aperture glyph.
    Aperture,
    /// Waves glyph.
    Waves,
    /// Magnifier with a plus glyph.
    ZoomIn,
    /// Ruler glyph.
    Ruler,
    /// Headphones glyph.
    Headphones,
    /// Sun glyph.
    Sun,
    /// Thermometer glyph.
    Thermometer,
}

impl ActionRingIcon {
    /// Path of this glyph's embedded SVG. The catalogue of shipped glyphs is a
    /// property of the icon set, so it lives with the variants rather than in
    /// either frontend.
    #[must_use]
    pub const fn asset_path(self) -> &'static str {
        match self {
            Self::Pointer => "action-icons/mouse-pointer-click.svg",
            Self::Mouse => "action-icons/mouse.svg",
            Self::Copy => "action-icons/copy.svg",
            Self::Paste => "action-icons/clipboard-paste.svg",
            Self::Cut => "action-icons/scissors.svg",
            Self::Search => "action-icons/search.svg",
            Self::Save => "action-icons/save.svg",
            Self::Keyboard => "action-icons/keyboard.svg",
            Self::Applications => "action-icons/grid-3x3.svg",
            Self::Grid => "action-icons/layout-grid.svg",
            Self::Layers => "action-icons/layers.svg",
            Self::Monitor => "action-icons/monitor.svg",
            Self::Lock => "action-icons/lock.svg",
            Self::Camera => "action-icons/camera.svg",
            Self::Play => "action-icons/play.svg",
            Self::Volume => "action-icons/volume-2.svg",
            Self::Gauge => "action-icons/gauge.svg",
            Self::Refresh => "action-icons/refresh-cw.svg",
            Self::ArrowUp => "action-icons/chevrons-up.svg",
            Self::ArrowDown => "action-icons/chevrons-down.svg",
            Self::ArrowLeft => "action-icons/arrow-left.svg",
            Self::ArrowRight => "action-icons/arrow-right.svg",
            Self::Undo => "action-icons/undo-2.svg",
            Self::Redo => "action-icons/redo-2.svg",
            Self::SelectAll => "action-icons/list-checks.svg",
            Self::MouseBack => "action-icons/circle-arrow-left.svg",
            Self::MouseForward => "action-icons/circle-arrow-right.svg",
            Self::NewTab => "action-icons/square-plus.svg",
            Self::CloseTab => "action-icons/square-x.svg",
            Self::ReopenTab => "action-icons/rotate-ccw.svg",
            Self::NextTab => "action-icons/chevron-right.svg",
            Self::PreviousTab => "action-icons/chevron-left.svg",
            Self::Reload => "action-icons/rotate-cw.svg",
            Self::PreviousDesktop => "action-icons/square-arrow-left.svg",
            Self::NextDesktop => "action-icons/square-arrow-right.svg",
            Self::PreviousTrack => "action-icons/skip-back.svg",
            Self::NextTrack => "action-icons/skip-forward.svg",
            Self::VolumeDown => "action-icons/volume-1.svg",
            Self::Mute => "action-icons/volume-x.svg",
            Self::ScrollLeft => "action-icons/chevrons-left.svg",
            Self::ScrollRight => "action-icons/chevrons-right.svg",
            Self::Folder => "action-icons/folder.svg",
            Self::File => "action-icons/file.svg",
            Self::Globe => "action-icons/globe.svg",
            Self::Terminal => "action-icons/square-terminal.svg",
            Self::Settings => "action-icons/settings.svg",
            Self::Star => "action-icons/star.svg",
            Self::Heart => "action-icons/heart.svg",
            Self::Calendar => "action-icons/calendar.svg",
            Self::Bell => "action-icons/bell.svg",
            Self::User => "action-icons/user.svg",
            Self::Palette => "action-icons/palette.svg",
            Self::Book => "action-icons/book-open.svg",
            Self::Ban => "action-icons/ban.svg",
            Self::Channel1 => "action-icons/square-1.svg",
            Self::Channel2 => "action-icons/square-2.svg",
            Self::Channel3 => "action-icons/square-3.svg",
            Self::Move => "action-icons/move.svg",
            Self::Brush => "action-icons/brush.svg",
            Self::Eraser => "action-icons/eraser.svg",
            Self::Stamp => "action-icons/stamp.svg",
            Self::Bandage => "action-icons/bandage.svg",
            Self::Lasso => "action-icons/lasso.svg",
            Self::Wand => "action-icons/wand-sparkles.svg",
            Self::Crop => "action-icons/crop.svg",
            Self::Pipette => "action-icons/pipette.svg",
            Self::Text => "action-icons/type.svg",
            Self::Pen => "action-icons/pen-tool.svg",
            Self::Gradient => "action-icons/blend.svg",
            Self::Plus => "action-icons/circle-plus.svg",
            Self::Minus => "action-icons/circle-minus.svg",
            Self::Swap => "action-icons/arrow-left-right.svg",
            Self::PaintBucket => "action-icons/paint-bucket.svg",
            Self::Droplet => "action-icons/droplet.svg",
            Self::Scan => "action-icons/scan.svg",
            Self::NewLayer => "action-icons/layers-plus.svg",
            Self::TwoLayers => "action-icons/layers-2.svg",
            Self::Group => "action-icons/group.svg",
            Self::Ungroup => "action-icons/ungroup.svg",
            Self::Merge => "action-icons/merge.svg",
            Self::BringForward => "action-icons/bring-to-front.svg",
            Self::SendBackward => "action-icons/send-to-back.svg",
            Self::Deselect => "action-icons/square-dashed.svg",
            Self::Feather => "action-icons/feather.svg",
            Self::Contrast => "action-icons/contrast.svg",
            Self::Transform => "action-icons/scaling.svg",
            Self::Levels => "action-icons/chart-column-big.svg",
            Self::Curves => "action-icons/chart-spline.svg",
            Self::Sliders => "action-icons/sliders-horizontal.svg",
            Self::ImageSize => "action-icons/image-upscale.svg",
            Self::Expand => "action-icons/maximize.svg",
            Self::Aperture => "action-icons/aperture.svg",
            Self::Waves => "action-icons/waves.svg",
            Self::ZoomIn => "action-icons/zoom-in.svg",
            Self::Ruler => "action-icons/ruler.svg",
            Self::Headphones => "action-icons/headphones.svg",
            Self::Sun => "action-icons/sun.svg",
            Self::Thermometer => "action-icons/thermometer.svg",
        }
    }

    /// Every icon offered by the Actions Ring editor.
    pub const ALL: &'static [Self] = <Self as strum::VariantArray>::VARIANTS;

    /// Stable catalog key used as this icon's accessible label.
    #[must_use]
    pub fn translation_key(self) -> &'static str {
        match self {
            Self::Pointer => "actions.left_click",
            Self::Mouse => "actions.middle_click",
            Self::Copy => "common.copy",
            Self::Paste => "common.paste",
            Self::Cut => "common.cut",
            Self::Search => "actions.find",
            Self::Save => "common.save",
            Self::Keyboard => "action_ring.custom_shortcut",
            Self::Applications => "action_ring.open_application_or_folder",
            Self::Grid => "action_ring.actions_ring",
            Self::Layers => "actions.app_expose",
            Self::Monitor => "actions.show_desktop",
            Self::Lock => "actions.lock_screen",
            Self::Camera => "actions.screenshot",
            Self::Play => "actions.play_pause",
            Self::Volume => "actions.volume_up",
            Self::Gauge => "pointer.cycle_dpi_presets",
            Self::Refresh => "pointer.toggle_smartshift",
            Self::ArrowUp => "actions.scroll_up",
            Self::ArrowDown => "actions.scroll_down",
            Self::ArrowLeft | Self::ScrollLeft => "actions.scroll_left",
            Self::ArrowRight | Self::ScrollRight => "actions.scroll_right",
            Self::Undo => "common.undo",
            Self::Redo => "common.redo",
            Self::SelectAll => "common.select_all",
            Self::MouseBack => "actions.back_button_4",
            Self::MouseForward => "actions.forward_button_5",
            Self::NewTab => "actions.new_tab",
            Self::CloseTab => "actions.close_tab",
            Self::ReopenTab => "actions.reopen_tab",
            Self::NextTab => "actions.next_tab",
            Self::PreviousTab => "actions.previous_tab",
            Self::Reload => "actions.reload_page",
            Self::PreviousDesktop => "actions.previous_desktop",
            Self::NextDesktop => "actions.next_desktop",
            Self::PreviousTrack => "actions.previous_track",
            Self::NextTrack => "actions.next_track",
            Self::VolumeDown => "actions.volume_down",
            Self::Mute => "actions.mute",
            Self::Folder => "action_ring.folder",
            Self::File => "action_ring.file",
            Self::Globe => "action_ring.globe",
            Self::Terminal => "action_ring.terminal",
            Self::Settings => "app.settings",
            Self::Star => "action_ring.star",
            Self::Heart => "action_ring.heart",
            Self::Calendar => "action_ring.calendar",
            Self::Bell => "action_ring.bell",
            Self::User => "action_ring.user",
            Self::Palette => "action_ring.palette",
            Self::Book => "action_ring.book",
            Self::Ban => "pointer.do_nothing",
            Self::Channel1 => "actions.easy_switch_channel_1",
            Self::Channel2 => "actions.easy_switch_channel_2",
            Self::Channel3 => "actions.easy_switch_channel_3",
            Self::Move => "photoshop.move_tool",
            Self::Brush => "photoshop.brush_tool",
            Self::Eraser => "photoshop.eraser_tool",
            Self::Stamp => "photoshop.clone_stamp_tool",
            Self::Bandage => "photoshop.healing_tool",
            Self::Lasso => "photoshop.lasso_tool",
            Self::Wand => "photoshop.quick_selection_tool",
            Self::Crop => "photoshop.crop_tool",
            Self::Pipette => "photoshop.eyedropper_tool",
            Self::Text => "photoshop.type_tool",
            Self::Pen => "photoshop.pen_tool",
            Self::Gradient => "photoshop.gradient_tool",
            Self::Plus => "photoshop.brush_larger",
            Self::Minus => "photoshop.brush_smaller",
            Self::Swap => "photoshop.swap_colors",
            Self::PaintBucket => "photoshop.fill_foreground",
            Self::Droplet => "photoshop.desaturate",
            Self::Scan => "photoshop.quick_mask",
            Self::NewLayer => "photoshop.new_layer",
            Self::TwoLayers => "photoshop.clipping_mask",
            Self::Group => "photoshop.group_layers",
            Self::Ungroup => "photoshop.ungroup_layers",
            Self::Merge => "photoshop.merge_down",
            Self::BringForward => "photoshop.layer_up",
            Self::SendBackward => "photoshop.layer_down",
            Self::Deselect => "photoshop.deselect",
            Self::Feather => "photoshop.feather",
            Self::Contrast => "photoshop.invert_colors",
            Self::Transform => "photoshop.free_transform",
            Self::Levels => "photoshop.levels",
            Self::Curves => "photoshop.curves",
            Self::Sliders => "photoshop.hue_saturation",
            Self::ImageSize => "photoshop.image_size",
            Self::Expand => "photoshop.canvas_size",
            Self::Aperture => "photoshop.camera_raw",
            Self::Waves => "photoshop.liquify",
            Self::ZoomIn => "photoshop.actual_size",
            Self::Ruler => "photoshop.rulers",
            Self::Headphones => "action_ring.headphones",
            Self::Sun => "adjustments.brightness",
            Self::Thermometer => "adjustments.temperature",
        }
    }
}

impl ActionRingIcon {
    /// The icon a Photoshop slider has unless the user picks another.
    #[must_use]
    pub const fn for_adjustment(adjustment: PhotoshopAdjustment) -> Self {
        match adjustment {
            PhotoshopAdjustment::Exposure => Self::Aperture,
            PhotoshopAdjustment::Offset | PhotoshopAdjustment::Lightness => Self::Levels,
            PhotoshopAdjustment::Gamma => Self::Curves,
            PhotoshopAdjustment::Brightness
            | PhotoshopAdjustment::Highlights
            | PhotoshopAdjustment::Whites => Self::Sun,
            PhotoshopAdjustment::Contrast
            | PhotoshopAdjustment::Shadows
            | PhotoshopAdjustment::Blacks => Self::Contrast,
            PhotoshopAdjustment::Vibrance => Self::Gradient,
            PhotoshopAdjustment::Saturation => Self::Droplet,
            PhotoshopAdjustment::Temperature => Self::Thermometer,
            PhotoshopAdjustment::Tint => Self::Pipette,
            PhotoshopAdjustment::CyanRed
            | PhotoshopAdjustment::MagentaGreen
            | PhotoshopAdjustment::YellowBlue => Self::Sliders,
            PhotoshopAdjustment::Hue => Self::Palette,
            PhotoshopAdjustment::LayerOpacity | PhotoshopAdjustment::LayerFill => Self::Layers,
            PhotoshopAdjustment::Clarity => Self::Feather,
            PhotoshopAdjustment::Dehaze => Self::Waves,
            PhotoshopAdjustment::Grain => Self::Scan,
        }
    }
}

/// The arms for payload-carrying variants are hand-written so the generated
/// `match` still covers every [`Action`] variant exhaustively.
macro_rules! derive_action_icon {
    ( $( $variant:ident $label:literal $translation_key:literal $category:ident $icon:ident $( $tag:ident )? ),* $(,)? ) => {
        impl ActionRingIcon {
            /// Default icon for an executable action.
            #[must_use]
            pub fn for_action(action: &Action) -> Self {
                match action {
                    $( Action::$variant => Self::$icon, )*
                    Action::SetDpiPreset(_) => Self::Gauge,
                    Action::CustomShortcut(_)
                    | Action::TypeText(_)
                    | Action::Workflow(_)
                    | Action::HoldShortcut(_)
                    | Action::TapKeyHoldingModifiers(_)
                    | Action::HoldModifier(_) => Self::Keyboard,
                    Action::RunAppleScript(_) | Action::RunShellCommand(_) => Self::Terminal,
                    Action::OpenApplication(_) => Self::Applications,
                    Action::RunIllustratorCommand(_) => Self::Pen,
                    Action::SwitchAudioOutput(_) => Self::Headphones,
                    Action::AdjustPhotoshop(adjustment) => Self::for_adjustment(*adjustment),
                }
            }
        }
    };
}

super::super::action::for_each_unit_action!(derive_action_icon);
