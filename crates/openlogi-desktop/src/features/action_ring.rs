//! Eight-slot Actions Ring editor for the active device.

mod action_icons;
pub(crate) mod app_functions;
pub(crate) mod browser;
mod editor;
pub(crate) mod figma;
pub(crate) mod illustrator;
pub(crate) mod lightroom;
pub(crate) mod photoshop;
pub(crate) mod resolve;

use crate::ui::theme::FocusRingStyle as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled, Subscription, Window, div,
    prelude::FluentBuilder as _, px, rgb, svg,
};
use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::{
    Icon, IconName, Selectable as _,
    button::{Button, ButtonGroup},
    h_flex,
    input::InputState,
    tooltip::Tooltip,
    v_flex,
};
use openlogi_core::binding::{
    ActionRingConfig, ActionRingEntry, ActionRingFolder, ActionRingIcon, ActionRingItem,
    ActionRingLayout, ActionRingPosition, ActionRingSize, ActionRingSlot,
};
use openlogi_ui::action_icons::{RING_BACK_ICON, RING_CANCEL_ICON};

use self::action_icons::action_icon_path;
use self::editor::{LibraryProfile, PowerUserInputs, SelectedSlot, action_library, folder_editor};
use crate::features::keyboard::editors::{PowerUserKind, text_editor_placeholder};
use crate::state::{ActionRingLayoutKey, AppState, StateEvent};
use crate::ui::action::localized_action_label;
use crate::ui::components::{Toggle, stacked_row, toggle_row};
use crate::ui::theme::{self, Palette, PressableStyle as _, SelectableStyle as _, Typography as _};

/// The folder whose slots the editor shows, and the layout it is in. Another
/// device or profile can have a different folder at the same slot.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OpenFolder {
    slot: ActionRingSlot,
    layout: Option<ActionRingLayoutKey>,
}

impl OpenFolder {
    fn at(slot: ActionRingSlot, cx: &App) -> Self {
        Self {
            slot,
            layout: AppState::try_read(cx).and_then(AppState::open_action_ring_layout),
        }
    }
}

/// Stateful Actions Ring editor. Ring configuration itself lives in
/// [`AppState`]; this entity owns selection and editor input state.
pub struct ActionRingPanel {
    focus_handle: FocusHandle,
    /// A slot of the ring, or of [`Self::open_folder`] while one is open.
    selected_slot: ActionRingSlot,
    open_folder: Option<OpenFolder>,
    invalid_input: Option<PowerUserKind>,
    application_input: Option<Entity<InputState>>,
    shortcut_input: Option<Entity<InputState>>,
    type_text_input: Option<Entity<InputState>>,
    applescript_input: Option<Entity<InputState>>,
    shell_command_input: Option<Entity<InputState>>,
    library_scroll: ScrollHandle,
    folder_scroll: ScrollHandle,
    #[expect(dead_code, reason = "held to keep the AppState subscription alive")]
    state_obs: Subscription,
}

impl ActionRingPanel {
    /// Create the editor and repaint it after any config/device change.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let state_obs =
            AppState::repaint_on(cx, |event| matches!(event, StateEvent::BindingsChanged(_)));
        Self {
            focus_handle: cx.focus_handle(),
            selected_slot: ActionRingSlot::Top,
            open_folder: None,
            invalid_input: None,
            application_input: None,
            shortcut_input: None,
            type_text_input: None,
            applescript_input: None,
            shell_command_input: None,
            library_scroll: ScrollHandle::new(),
            folder_scroll: ScrollHandle::new(),
            state_obs,
        }
    }

    fn show_folder(&mut self, slot: ActionRingSlot, cx: &mut Context<Self>) {
        self.open_folder = Some(OpenFolder::at(slot, cx));
        self.selected_slot = ActionRingSlot::Top;
        self.invalid_input = None;
        cx.notify();
    }

    fn leave_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(folder) = self.open_folder.take() {
            self.selected_slot = folder.slot;
            self.invalid_input = None;
            cx.notify();
        }
    }

    /// The open folder's slot. A folder that is gone, or that belongs to another
    /// layout than the one shown, is closed.
    fn current_folder(&mut self, layout: &ActionRingLayout, cx: &App) -> Option<ActionRingSlot> {
        let open = self.open_folder.as_ref()?;
        let slot = open.slot;
        if *open == OpenFolder::at(slot, cx) && layout.folder(slot).is_some() {
            return Some(slot);
        }
        self.open_folder = None;
        self.selected_slot = slot;
        None
    }

    fn slot_editor(
        &self,
        layout: &ActionRingLayout,
        position: ActionRingPosition,
        inputs: &LibraryInputs,
        pal: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let selected_folder = position
            .folder
            .is_none()
            .then(|| layout.folder(position.slot))
            .flatten();
        if let Some(folder) = selected_folder {
            let panel = cx.entity();
            return folder_editor(
                position.slot,
                folder,
                move |cx| panel.update(cx, |panel, cx| panel.show_folder(position.slot, cx)),
                &self.folder_scroll,
                pal,
            )
            .into_any_element();
        }
        action_library(
            SelectedSlot {
                position,
                entry: layout.entry(position),
            },
            &inputs.application,
            &inputs.shortcut,
            &inputs.power_user,
            LibraryProfile::open(cx),
            &self.library_scroll,
            pal,
        )
        .into_any_element()
    }

    /// Split out of `render` to keep it under clippy's line budget.
    fn power_user_inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PowerUserInputs {
        let panel = cx.entity();
        PowerUserInputs {
            invalid: self.invalid_input,
            on_validation: std::rc::Rc::new(move |invalid, cx| {
                panel.update(cx, |panel, cx| {
                    panel.invalid_input = invalid;
                    cx.notify();
                });
            }),
            type_text: editor_input(
                &mut self.type_text_input,
                text_editor_placeholder(PowerUserKind::TypeText),
                window,
                cx,
            ),
            applescript: editor_input(
                &mut self.applescript_input,
                text_editor_placeholder(PowerUserKind::RunAppleScript),
                window,
                cx,
            ),
            shell_command: editor_input(
                &mut self.shell_command_input,
                text_editor_placeholder(PowerUserKind::RunShellCommand),
                window,
                cx,
            ),
        }
    }
}

struct LibraryInputs {
    application: Entity<InputState>,
    shortcut: Entity<InputState>,
    power_user: PowerUserInputs,
}

impl Focusable for ActionRingPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ActionRingPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx);
        let (ring, layout) = action_ring_editor_state(cx);
        let haptics_supported = current_device_supports_haptics(cx);
        let position = ActionRingPosition {
            folder: self.current_folder(&layout, cx),
            slot: self.selected_slot,
        };
        let application = editor_input(
            &mut self.application_input,
            tr!("action_ring.application_folder_path_or_url"),
            window,
            cx,
        );
        let shortcut = editor_input(
            &mut self.shortcut_input,
            tr!("action_ring.shortcut_e_g_cmd_plus_shift_plus_p"),
            window,
            cx,
        );
        let inputs = LibraryInputs {
            application,
            shortcut,
            power_user: self.power_user_inputs(window, cx),
        };
        let slot_editor = self.slot_editor(&layout, position, &inputs, pal, cx);
        let view = cx.entity();

        v_flex()
            .w_full()
            .gap_4()
            .tab_group()
            .track_focus(&self.focus_handle)
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_subheading()
                            .child(tr!("action_ring.actions_ring")),
                    )
                    .child(
                        div()
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(tr!("action_ring.action_ring_description")),
                    ),
            )
            .child(
                // The editor wraps below the ring when the window is too narrow
                // for both, rather than clipping them. The ring's own switches
                // sit under it, beside the taller editor, so the page fits one
                // screen at the larger interface scales.
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_start()
                    .justify_center()
                    .gap_4()
                    .child(
                        v_flex()
                            .flex_none()
                            .w(px(PREVIEW_SIZE))
                            .gap_4()
                            .child(ring_preview(&layout, position, &view, pal))
                            .child(ring_switches(&ring, haptics_supported, pal, cx)),
                    )
                    .child(slot_editor),
            )
    }
}

fn ring_switches(
    ring: &ActionRingConfig,
    haptics_supported: bool,
    pal: Palette,
    cx: &App,
) -> impl IntoElement {
    v_flex()
        .gap_3()
        .child(toggle_row(
            "ring-enabled-row",
            pal,
            tr!("action_ring.enable_ring"),
            tr!("action_ring.open_at_the_current_cursor_position"),
            Toggle::new("ring-enabled-toggle")
                .selected(ring.enabled)
                .on_change(|enabled, _, cx| {
                    AppState::apply(cx, |state| state.commit_action_ring_enabled(*enabled));
                }),
        ))
        // Three segments beside the caption leave it a few words per line in
        // this column, so the segment goes under the text instead.
        .child(stacked_row(
            "ring-size-row",
            pal,
            tr!("action_ring.ring_size"),
            tr!("action_ring.ring_size_description"),
            size_segment(ring.size, cx),
        ))
        .when(haptics_supported, |switches| {
            switches.child(toggle_row(
                "ring-haptics-row",
                pal,
                tr!("action_ring.haptic_feedback"),
                tr!("action_ring.action_ring_haptic_description"),
                Toggle::new("ring-haptics-toggle")
                    .selected(ring.haptics)
                    .on_change(|haptics, _, cx| {
                        AppState::apply(cx, |state| state.commit_action_ring_haptics(*haptics));
                    }),
            ))
        })
}

fn action_ring_editor_state(cx: &Context<ActionRingPanel>) -> (ActionRingConfig, ActionRingLayout) {
    AppState::try_read(cx).map_or_else(
        || {
            let ring = ActionRingConfig::default();
            let layout = ring.default.clone();
            (ring, layout)
        },
        |state| {
            let ring = state.current_action_ring();
            let layout = state.current_action_ring_layout();
            (ring, layout)
        },
    )
}

fn editor_input(
    state: &mut Option<Entity<InputState>>,
    placeholder: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut Context<ActionRingPanel>,
) -> Entity<InputState> {
    let placeholder = placeholder.into();
    let state = state
        .get_or_insert_with(|| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.clone()))
        })
        .clone();
    // Callers pass a per-render `tr!` string, so a cached input follows a live
    // language switch instead of keeping the placeholder it was built with.
    crate::ui::components::localize_placeholder(&state, placeholder, window, cx);
    state
}

/// Each button commits its own size: the group's own `on_click` hears only
/// pointer clicks, so Enter and Space on a focused segment would not reach it.
fn size_segment(current: ActionRingSize, cx: &App) -> ButtonGroup {
    ButtonGroup::new("ring-size")
        .outline()
        .children(ActionRingSize::ALL.map(|size| {
            let (id, label) = match size {
                ActionRingSize::Small => ("ring-size-small", tr!("action_ring.size_small")),
                ActionRingSize::Medium => ("ring-size-medium", tr!("action_ring.size_medium")),
                ActionRingSize::Large => ("ring-size-large", tr!("action_ring.size_large")),
            };
            Button::new(id)
                .label(label)
                .selected(current == size)
                .selected_segment(current == size, cx)
                .on_click(move |_, _, cx| {
                    AppState::apply(cx, |state| state.commit_action_ring_size(size));
                })
        }))
}

fn current_device_supports_haptics(cx: &Context<ActionRingPanel>) -> bool {
    AppState::try_read(cx).is_some_and(|state| {
        state
            .current_record()
            .is_some_and(|record| record.capabilities_or_presumed().haptic_feedback)
    })
}

const PREVIEW_SIZE: f32 = 320.0;
const PREVIEW_RADIUS: f32 = 106.0;
const PREVIEW_SLOT_SIZE: f32 = 50.0;
/// Fits between the slots either side of the centre.
const CENTRE_CAPTION_W: f32 = 140.0;

fn ring_preview(
    layout: &ActionRingLayout,
    selected: ActionRingPosition,
    view: &Entity<ActionRingPanel>,
    pal: Palette,
) -> impl IntoElement {
    let open_folder = selected.folder.and_then(|slot| layout.folder(slot));
    div()
        .relative()
        .flex_none()
        .size(px(PREVIEW_SIZE))
        .child(
            div()
                .absolute()
                .left(px(24.0))
                .top(px(24.0))
                .size(px(PREVIEW_SIZE - 48.0))
                .rounded_full()
                .border_1()
                .border_color(pal.border)
                .bg(pal.panel),
        )
        .child(preview_centre(open_folder, view, pal))
        .children(ActionRingSlot::ALL.into_iter().map(|slot| {
            let face = match open_folder {
                Some(folder) => folder.slots.get(&slot).map(SlotFace::of_entry),
                None => layout.slots.get(&slot).map(SlotFace::of_item),
            };
            slot_button(slot, face, selected.slot == slot, view, pal)
        }))
}

/// The cancel mark, or in a folder the way back to the ring, as the ring itself
/// shows them.
fn preview_centre(
    open_folder: Option<&ActionRingFolder>,
    view: &Entity<ActionRingPanel>,
    pal: Palette,
) -> AnyElement {
    const SIZE: f32 = 48.0;
    // An `svg` paints only with its own text colour.
    let glyph = |path| {
        svg()
            .path(path)
            .size(px(20.0))
            .flex_none()
            .text_color(pal.text_muted)
    };
    let Some(folder) = open_folder else {
        return div()
            .absolute()
            .left(px((PREVIEW_SIZE - SIZE) / 2.0))
            .top(px((PREVIEW_SIZE - SIZE) / 2.0))
            .size(px(SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(pal.muted)
            .child(glyph(RING_CANCEL_ICON))
            .into_any_element();
    };
    let view = view.clone();
    let label = tr!("action_ring.back_to_ring");
    v_flex()
        .absolute()
        .left(px(PREVIEW_SIZE / 2.0 - CENTRE_CAPTION_W / 2.0))
        .top(px((PREVIEW_SIZE - SIZE) / 2.0))
        .w(px(CENTRE_CAPTION_W))
        .items_center()
        .gap_1()
        .child(
            BaseButton::new("action-ring-back")
                .debug_selector(|| "action-ring-back".into())
                .size(px(SIZE))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(pal.muted)
                .cursor_pointer()
                .accessibility_label(label.clone())
                .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
                .child(glyph(RING_BACK_ICON))
                .pressable_fill(false, pal)
                .focus_visible(move |style| style.focus_ring(pal))
                .on_click(move |_, _, cx| {
                    view.update(cx, ActionRingPanel::leave_folder);
                }),
        )
        .child(
            div()
                .w_full()
                .text_center()
                .truncate()
                .text_caption()
                .text_color(pal.text_muted)
                .child(folder_caption(folder)),
        )
        .into_any_element()
}

/// How a populated slot looks in the preview.
struct SlotFace {
    label: SharedString,
    icon: &'static str,
    folder: bool,
}

impl SlotFace {
    fn of_entry(entry: &ActionRingEntry) -> Self {
        Self {
            label: entry_caption(entry),
            icon: entry.custom_icon().map_or_else(
                || action_icon_path(entry.action()),
                ActionRingIcon::asset_path,
            ),
            folder: false,
        }
    }

    fn of_item(item: &ActionRingItem) -> Self {
        match item {
            ActionRingItem::Action(entry) => Self::of_entry(entry),
            ActionRingItem::Folder(folder) => Self {
                label: folder_caption(folder),
                icon: folder.icon().asset_path(),
                folder: true,
            },
        }
    }
}

fn slot_button(
    slot: ActionRingSlot,
    face: Option<SlotFace>,
    selected: bool,
    view: &Entity<ActionRingPanel>,
    pal: Palette,
) -> impl IntoElement {
    let index = slot.index();
    let (left, top) = slot.placement(PREVIEW_SIZE, PREVIEW_RADIUS, PREVIEW_SLOT_SIZE);
    let icon_path = face.as_ref().map(|face| face.icon);
    let folder = face.as_ref().is_some_and(|face| face.folder);
    let marked = folder && icon_path != Some(ActionRingIcon::Folder.asset_path());
    let label = face.map_or_else(|| tr!("action_ring.empty_slot"), |face| face.label);
    let accessible_label = label.clone();
    let selected_view = view.clone();

    BaseButton::new(("action-ring-slot", index))
        .debug_selector(move || format!("action-ring-slot-{index}"))
        .selected(selected)
        .absolute()
        .left(px(left))
        .top(px(top))
        .size(px(PREVIEW_SLOT_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_2()
        .border_color(if selected {
            rgb(theme::ACCENT_BLUE).into()
        } else {
            pal.border
        })
        .bg(if selected {
            theme::accent_tint()
        } else {
            pal.control
        })
        .text_color(if selected {
            pal.text_primary
        } else {
            pal.text_muted
        })
        .cursor_pointer()
        .accessibility_label(accessible_label)
        .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
        .when_some(icon_path, |button, path| {
            button.child(svg().path(path).size(px(20.0)).text_color(if selected {
                pal.text_primary
            } else {
                pal.text_muted
            }))
        })
        .when(icon_path.is_none(), |button| {
            button.child(Icon::new(IconName::Plus).size_4())
        })
        .when(marked, |button| button.child(folder_badge(pal)))
        .pressable_fill(selected, pal)
        .focus_visible(move |style| style.focus_ring(pal))
        .on_click(move |_, _, cx| {
            selected_view.update(cx, |panel, cx| {
                // A second click on a folder goes into it, as one does on the ring.
                if folder && panel.selected_slot == slot {
                    panel.show_folder(slot, cx);
                    return;
                }
                panel.selected_slot = slot;
                cx.notify();
            });
        })
}

/// The overlay marks a folder with an icon of its own the same way.
fn folder_badge(pal: Palette) -> impl IntoElement {
    div()
        .absolute()
        .right(px(-4.0))
        .bottom(px(-4.0))
        .size(px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(pal.border)
        .bg(pal.muted)
        .child(
            svg()
                .path(ActionRingIcon::Folder.asset_path())
                .size(px(12.0))
                .text_color(pal.text_muted),
        )
}

fn folder_caption(folder: &ActionRingFolder) -> SharedString {
    folder.custom_label().map_or_else(
        || tr!("action_ring.folder"),
        |label| SharedString::from(label.to_owned()),
    )
}

/// The agent makes the same choice for the ring itself, so the preview and the
/// ring name a slot alike.
fn entry_caption(entry: &ActionRingEntry) -> SharedString {
    entry.custom_label().map_or_else(
        || localized_action_label(entry.action()),
        |label| SharedString::from(label.to_owned()),
    )
}

#[cfg(test)]
mod tests;
