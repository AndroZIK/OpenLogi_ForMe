use std::collections::BTreeMap;

use gpui::{TestAppContext, VisualTestContext, size};
use openlogi_core::binding::{Action, KeyCombo, RingAction};
use openlogi_core::config::Config;

use super::*;
use crate::services::assets::AssetResolver;
use crate::state::Sources;

fn shortcut_layout(label: Option<&str>) -> ActionRingLayout {
    let combo: KeyCombo = "Super+K".parse().expect("a valid chord");
    let action = RingAction::new(Action::CustomShortcut(combo)).expect("a valid ring action");
    let mut layout = ActionRingLayout {
        slots: BTreeMap::new(),
    };
    layout.set_action(ActionRingSlot::Top, Some(action));
    layout.set_label(ActionRingSlot::Top, label.map(str::to_owned));
    layout
}

#[test]
fn preview_names_a_slot_by_its_custom_label() {
    let layout = shortcut_layout(Some("Kitty"));

    assert_eq!(
        entry_caption(layout.entry(ActionRingSlot::Top).unwrap()).as_ref(),
        "Kitty"
    );
}

#[test]
fn preview_names_an_unlabelled_slot_by_its_action() {
    let layout = shortcut_layout(None);

    assert_eq!(
        entry_caption(layout.entry(ActionRingSlot::Top).unwrap()).as_ref(),
        "Super+K"
    );
}

/// Narrower than the ring and the slot editor side by side, as the Actions Ring
/// tab is at the main window's minimum width.
struct NarrowHost {
    panel: Entity<ActionRingPanel>,
}

impl Render for NarrowHost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().w(px(NARROW_W)).child(self.panel.clone())
    }
}

const NARROW_W: f32 = 500.;

fn draw_narrow_panel(cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        let (commands, _) = tokio::sync::mpsc::unbounded_channel();
        let resolver = AssetResolver::new();
        let state =
            cx.new(|_| AppState::new(Sources::in_memory(Config::default(), &resolver, commands)));
        AppState::set_global(state, cx);
    });
    let (_, cx) = cx.add_window_view(|_, cx| NarrowHost {
        panel: cx.new(ActionRingPanel::new),
    });
    cx.simulate_resize(size(px(800.), px(1200.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx
}

#[gpui::test]
fn the_slot_editor_wraps_below_the_ring_in_a_narrow_column(cx: &mut TestAppContext) {
    let cx = draw_narrow_panel(cx);

    let editor = cx
        .debug_bounds("ring-slot-editor")
        .expect("the slot editor renders");
    assert!(
        editor.left() >= px(0.) && editor.right() <= px(NARROW_W),
        "the slot editor {editor:?} must stay inside the {NARROW_W}px column"
    );
    assert!(
        editor.top() >= px(PREVIEW_SIZE),
        "the slot editor {editor:?} wraps below the ring"
    );
}

#[gpui::test]
fn blank_ring_commands_show_an_error_and_valid_commands_clear_it(cx: &mut TestAppContext) {
    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        let state = cx.new(|_| {
            crate::state::tests::state_with_inventory(
                Config::default(),
                &[crate::state::tests::direct_inventory(
                    [0xa3, 0x93, 0xca, 0xe0].into(),
                )],
            )
            .0
        });
        AppState::set_global(state, cx);
    });
    let (panel, cx) = cx.add_window_view(|_, cx| ActionRingPanel::new(cx));
    cx.simulate_resize(size(px(1200.), px(1000.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let submit = |text: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel
                    .shell_command_input
                    .as_ref()
                    .unwrap()
                    .update(cx, |input, cx| {
                        input.set_value(text.to_string(), window, cx);
                    });
            });
            window.draw(cx).clear(cx);
        });
        let add = cx
            .debug_bounds("ring-custom-command-add")
            .expect("Add command is drawn");
        let editor = cx.debug_bounds("ring-slot-editor").unwrap();
        cx.simulate_event(gpui::ScrollEvent {
            position: editor.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(
                px(0.),
                editor.center().y - add.center().y,
            )),
            ..Default::default()
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let add = cx.debug_bounds("ring-custom-command-add").unwrap();
        cx.simulate_click(add.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    submit(" \t ", cx);
    assert!(cx.debug_bounds("ring-custom-command-error").is_some());
    cx.update(|_, cx| {
        assert_eq!(
            AppState::try_read(cx)
                .unwrap()
                .current_action_ring()
                .default
                .entry(ActionRingSlot::Top)
                .unwrap()
                .action(),
            &Action::Cut
        );
    });
    submit("echo hello", cx);
    assert!(cx.debug_bounds("ring-custom-command-error").is_none());
    cx.update(|_, cx| {
        let ring = AppState::try_read(cx).unwrap().current_action_ring();
        assert_eq!(
            ring.default.entry(ActionRingSlot::Top).unwrap().action(),
            &Action::RunShellCommand("echo hello".into())
        );
    });
}

/// Beside the text, the segment would leave the caption a few words per line.
#[gpui::test]
fn the_ring_size_segment_sits_under_its_caption(cx: &mut TestAppContext) {
    let cx = draw_narrow_panel(cx);

    let row = cx
        .debug_bounds("ring-size-row")
        .expect("the ring size row renders");
    let segment = cx
        .debug_bounds("ring-size-row-control")
        .expect("the ring size segment renders");
    assert_eq!(
        segment.left(),
        row.left(),
        "the segment {segment:?} starts at the row's leading edge {row:?}"
    );
    assert!(
        segment.top() > row.top() && segment.bottom() <= row.bottom(),
        "the segment {segment:?} is the row's last line {row:?}"
    );
    assert!(
        segment.right() <= row.right(),
        "the segment {segment:?} stays inside the row {row:?}"
    );
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// Scrolls the slot editor to `selector` if it is in there, then clicks it.
fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let editor = cx.debug_bounds("ring-slot-editor").expect("the editor");
    let bounds = |cx: &mut VisualTestContext| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is offered"))
    };
    let target = bounds(cx).center();
    if target.x >= editor.left() {
        cx.simulate_event(gpui::ScrollEvent {
            position: editor.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), editor.center().y - target.y)),
            ..Default::default()
        });
        draw(cx);
    }
    let target = bounds(cx).center();
    cx.simulate_click(target, gpui::Modifiers::none());
    draw(cx);
}

fn open_panel(cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        let state = cx.new(|_| {
            crate::state::tests::state_with_inventory(
                Config::default(),
                &[crate::state::tests::direct_inventory(
                    [0xa3, 0x93, 0xca, 0xe0].into(),
                )],
            )
            .0
        });
        AppState::set_global(state, cx);
    });
    let (_, cx) = cx.add_window_view(|_, cx| ActionRingPanel::new(cx));
    cx.simulate_resize(size(px(1200.), px(1000.)));
    draw(cx);
    cx
}

fn default_layout(cx: &mut VisualTestContext) -> ActionRingLayout {
    cx.update(|_, cx| {
        let state = AppState::try_read(cx).expect("state");
        state.current_action_ring().default
    })
}

#[gpui::test]
fn a_slot_becomes_a_folder_that_is_filled_from_the_same_library(cx: &mut TestAppContext) {
    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    let cx = open_panel(cx);

    click("ring-make-folder", cx);
    assert!(
        cx.debug_bounds("ring-action-Copy").is_none(),
        "no action is offered that would replace the folder"
    );
    click("ring-open-folder", cx);
    assert!(
        cx.debug_bounds("ring-make-folder").is_none(),
        "folders do not nest"
    );
    click("action-ring-slot-2", cx);
    click("ring-action-NewTab", cx);

    let layout = default_layout(cx);
    let folder = layout.folder(ActionRingSlot::Top).expect("a folder");
    assert_eq!(folder.slots.len(), 2);
    assert_eq!(
        folder.slots[&ActionRingSlot::Top].action(),
        &Action::Cut,
        "the slot's action moved into the folder"
    );
    assert_eq!(
        folder.slots[&ActionRingSlot::Right].action(),
        &Action::NewTab
    );
    assert_eq!(
        layout.entry(ActionRingSlot::Right).unwrap().action(),
        &Action::Paste,
        "the ring's own slot is untouched"
    );

    click("action-ring-back", cx);
    assert!(cx.debug_bounds("ring-open-folder").is_some());
    click("action-ring-slot-0", cx);
    assert!(
        cx.debug_bounds("action-ring-back").is_some(),
        "clicking the selected folder goes into it"
    );
}

#[gpui::test]
fn another_profile_does_not_show_the_folder_that_was_open(cx: &mut TestAppContext) {
    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    let cx = open_panel(cx);
    click("ring-make-folder", cx);
    click("ring-open-folder", cx);
    cx.update(|_, cx| {
        AppState::apply(cx, |state| {
            state.set_editing_action_ring_app(Some("exe:other.exe".into()))
        });
    });
    draw(cx);
    assert!(cx.debug_bounds("action-ring-back").is_none());
    assert!(
        cx.debug_bounds("ring-open-folder").is_some(),
        "the new profile starts from the default layout, folder included"
    );
}
