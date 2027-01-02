use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, WindowHandle};
use openlogi_core::binding::{ActionRingIcon, ActionRingSize};

use super::*;

fn window(id: u64) -> WindowId {
    WindowId::from(id)
}

#[test]
fn overlay_origin_is_clamped_to_the_display() {
    let display = Bounds::new(point(px(100.0), px(50.0)), Size::new(px(800.0), px(600.0)));
    let size = Size::new(px(400.0), px(400.0));
    assert_eq!(
        clamp_window_origin(point(px(-50.0), px(-50.0)), size, display),
        point(px(100.0), px(50.0))
    );
    assert_eq!(
        clamp_window_origin(point(px(700.0), px(500.0)), size, display),
        point(px(500.0), px(250.0))
    );
}

const MEDIUM: Geometry = Geometry::sized(ActionRingSize::Medium, false);

#[test]
fn a_window_sized_ring_fills_its_window() {
    assert_eq!(
        panel_origin(
            Placement::Window,
            MEDIUM,
            None,
            Size::new(px(MEDIUM.window), px(MEDIUM.window))
        ),
        Some(Point::default())
    );
}

#[test]
fn a_display_sized_ring_draws_nothing_until_the_pointer_is_known() {
    assert_eq!(
        panel_origin(
            Placement::AtPointer,
            MEDIUM,
            None,
            Size::new(px(1920.0), px(1080.0))
        ),
        None
    );
}

/// Where the ring's centre lands in a window covering a 1920 by 1080 display.
#[track_caller]
fn centre_at(geometry: Geometry, pointer: Point<Pixels>) -> Point<Pixels> {
    let origin = panel_origin(
        Placement::AtPointer,
        geometry,
        Some(pointer),
        Size::new(px(1920.0), px(1080.0)),
    );
    origin.unwrap() + half_window(geometry)
}

#[test]
fn a_display_sized_ring_centers_on_the_pointer() {
    let pointer = point(px(900.0), px(500.0));
    for size in ActionRingSize::ALL {
        for has_folder in [false, true] {
            assert_eq!(
                centre_at(Geometry::sized(size, has_folder), pointer),
                pointer
            );
        }
    }
}

#[test]
fn only_the_room_for_labels_leaves_the_display() {
    for (geometry, outermost) in [
        (MEDIUM, MEDIUM.radius),
        (
            Geometry::sized(ActionRingSize::Medium, true),
            MEDIUM.fan_radius,
        ),
    ] {
        let shown = px(outermost + MEDIUM.slot / 2.0 + 6.0);
        let centre = centre_at(geometry, point(px(4.0), px(1076.0)));
        let off = centre - point(shown, px(1080.0) - shown);
        assert!(
            off.x.as_f32().abs() < 0.01 && off.y.as_f32().abs() < 0.01,
            "{centre:?}"
        );
    }
}

#[test]
fn no_window_draws_the_panel_before_one_hears_the_pointer() {
    assert_eq!(RingPointer::default().center_in(window(1)), None);
}

#[test]
fn only_the_window_that_heard_the_pointer_draws_the_panel() {
    let mut pointer = RingPointer::default();
    assert!(pointer.hear(window(1), point(px(900.0), px(500.0))));
    assert_eq!(
        pointer.center_in(window(1)),
        Some(point(px(900.0), px(500.0)))
    );
    assert_eq!(pointer.center_in(window(2)), None);
}

#[test]
fn the_panel_stays_where_its_window_first_heard_the_pointer() {
    let mut pointer = RingPointer::default();
    pointer.hear(window(1), point(px(900.0), px(500.0)));
    assert!(
        !pointer.hear(window(1), point(px(960.0), px(540.0))),
        "a later move in the drawing window does not move the panel"
    );
    assert_eq!(
        pointer.center_in(window(1)),
        Some(point(px(900.0), px(500.0)))
    );
}

#[test]
fn the_window_that_hears_the_pointer_last_takes_the_panel() {
    // GNOME stacks the ring's windows on one display, and the one mapped
    // on top hears the pointer after the one below it (#1901).
    let (below, above) = (window(1), window(2));
    let mut pointer = RingPointer::default();
    pointer.hear(below, point(px(300.0), px(200.0)));
    assert!(pointer.hear(above, point(px(900.0), px(500.0))));
    assert_eq!(
        pointer.center_in(below),
        None,
        "the covered window stops drawing"
    );
    assert_eq!(pointer.center_in(above), Some(point(px(900.0), px(500.0))));
    assert!(
        pointer.hear(below, point(px(10.0), px(20.0))),
        "a window takes the panel back when it hears the pointer again"
    );
    assert_eq!(pointer.center_in(above), None);
    assert_eq!(pointer.center_in(below), Some(point(px(10.0), px(20.0))));
}

fn invocation() -> ActionRingInvocation {
    sized_invocation(ActionRingSize::Medium)
}

fn sized_invocation(size: ActionRingSize) -> ActionRingInvocation {
    ActionRingInvocation {
        session_id: ActionRingSessionId::new(7),
        slots: [(ActionRingSlot::Top, action("Copy"))].into(),
        language: None,
        size,
        value: None,
    }
}

fn action(label: &str) -> ActionRingPresentation {
    ActionRingPresentation {
        label: label.to_string(),
        literal: true,
        icon: ActionRingIcon::Copy,
        folder: None,
    }
}

fn folder(items: BTreeMap<ActionRingSlot, ActionRingPresentation>) -> ActionRingPresentation {
    ActionRingPresentation {
        folder: Some(items),
        ..action("Nodes")
    }
}

/// The top slot is a folder of one item, and the right one an action.
pub(super) fn folder_ring() -> ActionRingInvocation {
    ActionRingInvocation {
        slots: [
            (
                ActionRingSlot::Top,
                folder([(ActionRingSlot::Top, action("Serial node"))].into()),
            ),
            (ActionRingSlot::Right, action("Copy")),
        ]
        .into(),
        ..invocation()
    }
}

/// A full folder at `slot`, which has neighbours on both sides.
pub(super) fn full_folder_ring(slot: ActionRingSlot) -> ActionRingInvocation {
    let full = |label: &str| ActionRingSlot::ALL.map(|slot| (slot, action(label)));
    let mut ring = ActionRingInvocation {
        slots: full("Copy").into(),
        ..invocation()
    };
    ring.slots.insert(slot, folder(full("Node").into()));
    ring
}

pub(super) fn in_folder(folder: ActionRingSlot, slot: ActionRingSlot) -> ActionRingPosition {
    ActionRingPosition {
        folder: Some(folder),
        slot,
    }
}

fn hover(position: Option<ActionRingPosition>) -> OverlayCommand {
    OverlayCommand::Hover {
        session_id: ActionRingSessionId::new(7),
        position,
    }
}

/// Opens `invocation` in a window of its own.
fn open_ring(
    invocation: ActionRingInvocation,
    live: &Arc<ClickAwaySession>,
    cx: &mut TestAppContext,
) -> (
    WindowHandle<RingView>,
    mpsc::UnboundedReceiver<OverlayCommand>,
) {
    let live = Arc::clone(live);
    let (commands, sent) = mpsc::unbounded_channel();
    let pointer = cx.new(|_| RingPointer::default());
    let ring = cx.add_window(move |window, cx| {
        RingView::new(
            invocation,
            commands,
            &live,
            Placement::Window,
            pointer,
            window,
            cx,
        )
    });
    (ring, sent)
}

fn top_slot_at(center: Point<Pixels>) -> Point<Pixels> {
    center - point(px(0.0), px(MEDIUM.radius))
}

#[gpui::test]
fn a_ring_window_that_loses_the_pointer_stops_drawing_and_hovering(cx: &mut TestAppContext) {
    let live = Arc::new(ClickAwaySession::new());
    let (commands, mut sent) = mpsc::unbounded_channel();
    let pointer = cx.new(|_| RingPointer::default());
    let open = |cx: &mut TestAppContext| -> WindowHandle<RingView> {
        let (commands, pointer, live) = (commands.clone(), pointer.clone(), Arc::clone(&live));
        cx.add_window(move |window, cx| {
            RingView::new(
                invocation(),
                commands,
                &live,
                Placement::AtPointer,
                pointer,
                window,
                cx,
            )
        })
    };
    let below = open(cx);
    let above = open(cx);
    let center = point(px(600.0), px(500.0));
    let below_view = below.update(cx, |_, _, cx| cx.entity()).unwrap();
    let below_redraws = Rc::new(Cell::new(0_u32));
    cx.update(|cx| {
        let redraws = Rc::clone(&below_redraws);
        cx.observe(&below_view, move |_, _| redraws.set(redraws.get() + 1))
            .detach();
    });

    let mut below_cx = VisualTestContext::from_window(below.into(), cx);
    below_cx.simulate_mouse_move(center, None, Modifiers::default());
    below_cx.simulate_mouse_move(top_slot_at(center), None, Modifiers::default());
    assert_eq!(
        below.read_with(cx, |view, _| view.hovered()).unwrap(),
        Some(ActionRingSlot::Top.into()),
        "the window that heard the pointer draws the panel"
    );
    assert!(matches!(
        sent.try_recv(),
        Ok(OverlayCommand::Hover {
            session_id,
            position: Some(ActionRingPosition { folder: None, slot: ActionRingSlot::Top })
        }) if session_id == ActionRingSessionId::new(7)
    ));

    let mut above_cx = VisualTestContext::from_window(above.into(), cx);
    let redraws_before = below_redraws.get();
    above_cx.simulate_mouse_move(center, None, Modifiers::default());
    let below_id = below.window_id();
    let above_id = above.window_id();
    assert_eq!(
        pointer.read_with(cx, |pointer, _| pointer.center_in(below_id)),
        None
    );
    assert_eq!(
        pointer.read_with(cx, |pointer, _| pointer.center_in(above_id)),
        Some(center)
    );
    assert_eq!(
        below.read_with(cx, |view, _| view.hovered()).unwrap(),
        None,
        "the covered window no longer has a slot under the pointer"
    );
    assert!(
        below_redraws.get() > redraws_before,
        "the covered window redraws without its panel"
    );

    above_cx.simulate_mouse_move(top_slot_at(center), None, Modifiers::default());
    assert_eq!(
        above.read_with(cx, |view, _| view.hovered()).unwrap(),
        Some(ActionRingSlot::Top.into()),
        "the window on top draws a working panel"
    );
}

#[gpui::test]
fn the_pointer_aims_at_a_slot_by_direction(cx: &mut TestAppContext) {
    for size in ActionRingSize::ALL {
        let live = Arc::new(ClickAwaySession::new());
        let (ring, mut sent) = open_ring(sized_invocation(size), &live, cx);
        let mut ring_cx = VisualTestContext::from_window(ring.into(), cx);
        let geometry = Geometry::sized(size, false);
        let centre = geometry.window / 2.0;
        let at = |x: f32, y: f32| point(px(centre + x), px(centre + y));
        let hovered =
            |cx: &mut VisualTestContext| ring.read_with(cx, |view, _| view.hovered()).unwrap();

        // Well past the top slot and off its axis, but inside its sector.
        ring_cx.simulate_mouse_move(at(30.0, -150.0), None, Modifiers::default());
        assert_eq!(
            hovered(&mut ring_cx),
            Some(ActionRingSlot::Top.into()),
            "{size:?}"
        );
        assert_eq!(
            sent.try_recv().ok(),
            Some(hover(Some(ActionRingSlot::Top.into())))
        );

        // Straight up toward the top slot, either side of the centre
        // circle's drawn edge.
        let edge = geometry.cancel / 2.0;
        ring_cx.simulate_mouse_move(at(0.0, 2.0 - edge), None, Modifiers::default());
        assert_eq!(
            hovered(&mut ring_cx),
            None,
            "{size:?}: the centre chooses nothing"
        );
        assert_eq!(sent.try_recv().ok(), Some(hover(None)));
        ring_cx.simulate_mouse_move(at(0.0, -2.0 - edge), None, Modifiers::default());
        assert_eq!(
            hovered(&mut ring_cx),
            Some(ActionRingSlot::Top.into()),
            "{size:?}"
        );
        assert_eq!(
            sent.try_recv().ok(),
            Some(hover(Some(ActionRingSlot::Top.into())))
        );

        // Right has no action in this ring.
        ring_cx.simulate_mouse_move(at(geometry.radius, 0.0), None, Modifiers::default());
        assert_eq!(hovered(&mut ring_cx), None, "{size:?}");
        assert_eq!(sent.try_recv().ok(), Some(hover(None)));

        ring_cx.simulate_click(at(10.0, -60.0), Modifiers::default());
        let mut last = None;
        while let Ok(command) = sent.try_recv() {
            last = Some(command);
        }
        assert_eq!(
            last,
            Some(OverlayCommand::Activate {
                session_id: ActionRingSessionId::new(7),
                position: ActionRingSlot::Top.into()
            }),
            "{size:?}"
        );
    }
}

fn drain(sent: &mut mpsc::UnboundedReceiver<OverlayCommand>) -> Vec<OverlayCommand> {
    std::iter::from_fn(|| sent.try_recv().ok()).collect()
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>, button: MouseButton, count: usize) {
    cx.simulate_event(gpui::MouseDownEvent {
        position: at,
        button,
        modifiers: Modifiers::default(),
        click_count: count,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        position: at,
        button,
        modifiers: Modifiers::default(),
        click_count: count,
    });
}

/// A ring with a folder, in a window of its own.
struct OpenFolder {
    ring: WindowHandle<RingView>,
    sent: mpsc::UnboundedReceiver<OverlayCommand>,
    live: Arc<ClickAwaySession>,
    cx: VisualTestContext,
    centre: Point<Pixels>,
}

impl OpenFolder {
    fn new(invocation: ActionRingInvocation, cx: &mut TestAppContext) -> Self {
        let live = Arc::new(ClickAwaySession::new());
        let centre = half_window(Geometry::of(&invocation));
        let (ring, sent) = open_ring(invocation, &live, cx);
        let cx = VisualTestContext::from_window(ring.into(), cx);
        Self {
            ring,
            sent,
            live,
            cx,
            centre,
        }
    }

    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        self.centre + point(px(x), px(y))
    }

    fn point_at(&mut self, x: f32, y: f32) {
        let at = self.at(x, y);
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
    }

    fn hovered(&self) -> Option<ActionRingPosition> {
        self.ring
            .read_with(&self.cx, |view, _| view.hovered())
            .unwrap()
    }

    fn wait(&mut self, time: Duration) {
        self.cx.executor().advance_clock(time);
        self.cx.run_until_parked();
    }
}

const FOLDER: ActionRingPosition = ActionRingPosition {
    folder: None,
    slot: ActionRingSlot::Top,
};
const ITEM: ActionRingPosition = ActionRingPosition {
    folder: Some(ActionRingSlot::Top),
    slot: ActionRingSlot::Top,
};

#[gpui::test]
fn a_folder_fans_out_beside_the_ring_and_its_item_runs(cx: &mut TestAppContext) {
    let mut open = OpenFolder::new(folder_ring(), cx);
    open.point_at(0.0, -MEDIUM.radius);
    let folder = open.at(0.0, -MEDIUM.radius);
    for count in [1, 2] {
        click(&mut open.cx, folder, MouseButton::Left, count);
    }
    assert_eq!(
        drain(&mut open.sent),
        [hover(Some(FOLDER))],
        "a click on an open folder does nothing"
    );
    open.wait(FAN_SETTLES);

    open.point_at(0.0, -MEDIUM.fan_radius);
    open.point_at(MEDIUM.radius, 0.0);
    assert_eq!(
        drain(&mut open.sent),
        [hover(Some(ITEM)), hover(Some(ActionRingSlot::Right.into()))],
        "the ring is still there to choose from"
    );

    open.point_at(0.0, -MEDIUM.radius);
    open.wait(FAN_SETTLES);
    let item = open.at(0.0, -MEDIUM.fan_radius);
    click(&mut open.cx, item, MouseButton::Left, 1);
    assert_eq!(
        drain(&mut open.sent).last(),
        Some(&OverlayCommand::Activate {
            session_id: ActionRingSessionId::new(7),
            position: ITEM
        })
    );
    assert_eq!(open.live.observe(), None, "an action closes the ring");
    if !cfg!(target_os = "macos") {
        assert!(
            open.cx.windows().is_empty(),
            "the action must not meet a fading ring"
        );
    }
}

#[gpui::test]
fn a_flick_past_a_folder_waits_for_its_items(cx: &mut TestAppContext) {
    let mut open = OpenFolder::new(folder_ring(), cx);
    open.point_at(0.0, -MEDIUM.fan_radius);
    assert_eq!(open.hovered(), Some(FOLDER));
    open.wait(FAN_SETTLES);
    assert_eq!(
        open.hovered(),
        Some(ITEM),
        "the resting pointer chooses the item once it has come out"
    );
}

#[gpui::test]
fn a_folder_stays_open_while_the_pointer_crosses_to_its_outermost_item(cx: &mut TestAppContext) {
    let mut open = OpenFolder::new(full_folder_ring(ActionRingSlot::Top), cx);
    open.point_at(0.0, -MEDIUM.radius);
    open.wait(FAN_SETTLES);
    // Right of the folder's own sector, and short of its items.
    open.point_at(70.0, -85.0);
    assert_eq!(open.hovered(), Some(FOLDER));
    open.point_at(150.0, -80.0);
    let item = open.hovered();
    assert!(
        item.is_some_and(|item| item.folder == Some(ActionRingSlot::Top)),
        "{item:?}"
    );

    open.point_at(0.0, -MEDIUM.radius);
    open.point_at(70.0, -85.0);
    open.wait(CROSSING);
    assert_eq!(
        open.hovered(),
        Some(ActionRingSlot::TopRight.into()),
        "a pointer that stays there aims at that slot"
    );
    open.point_at(0.0, -MEDIUM.radius);
    open.point_at(56.0, -56.0);
    assert_eq!(
        open.hovered(),
        Some(ActionRingSlot::TopRight.into()),
        "along the ring the next slot answers at once"
    );
}

#[gpui::test]
fn a_newer_state_of_the_ring_keeps_what_is_hovered(cx: &mut TestAppContext) {
    let mut open = OpenFolder::new(folder_ring(), cx);
    open.point_at(0.0, -MEDIUM.radius);
    drain(&mut open.sent);
    let mut newer = folder_ring();
    newer.slots.insert(ActionRingSlot::Left, action("Paste"));
    assert!((*open.cx).update(|cx| refresh(cx, &newer)));
    assert_eq!(open.hovered(), Some(FOLDER));
    open.point_at(-MEDIUM.radius, 0.0);
    assert_eq!(
        drain(&mut open.sent),
        [hover(Some(ActionRingSlot::Left.into()))]
    );

    newer.session_id = ActionRingSessionId::new(8);
    assert!(
        !(*open.cx).update(|cx| refresh(cx, &newer)),
        "another session is another ring"
    );
}

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn a_ring_the_agent_ended_fades_unless_it_ran_an_action(cx: &mut TestAppContext) {
    for (at, fades) in [
        ((0.0, 0.0), true),
        ((0.0, -MEDIUM.radius), true),
        ((MEDIUM.radius, 0.0), false),
    ] {
        let mut open = OpenFolder::new(folder_ring(), cx);
        open.point_at(at.0, at.1);
        (*open.cx).update(session::fade_all_ring_windows);
        assert_eq!(open.live.observe(), None);
        assert_eq!(open.cx.windows().is_empty(), !fades, "{at:?}");
        if fades {
            drain(&mut open.sent);
            // Reported again, and clicked, on its way out.
            (*open.cx).update(session::fade_all_ring_windows);
            let right = open.at(MEDIUM.radius, 0.0);
            click(&mut open.cx, right, MouseButton::Left, 1);
            assert_eq!(drain(&mut open.sent), []);
            assert_eq!(open.cx.windows().len(), 1, "{at:?}");
            open.wait(CLOSING);
            assert!(open.cx.windows().is_empty(), "{at:?}");
        }
    }
}

#[gpui::test]
fn a_right_click_cancels_the_ring_over_any_slot(cx: &mut TestAppContext) {
    let live = Arc::new(ClickAwaySession::new());
    let (ring, mut sent) = open_ring(invocation(), &live, cx);
    let mut ring_cx = VisualTestContext::from_window(ring.into(), cx);
    let centre = MEDIUM.window / 2.0;
    let top = point(px(centre), px(centre - MEDIUM.radius));
    ring_cx.simulate_mouse_move(top, None, Modifiers::default());
    ring_cx.simulate_mouse_down(top, MouseButton::Right, Modifiers::default());
    ring_cx.simulate_mouse_up(top, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();

    if cfg!(target_os = "macos") {
        assert_eq!(
            cx.windows().len(),
            1,
            "macOS keeps the dismissed ring window parked for reuse"
        );
        assert_eq!(
            ring.read_with(cx, |view, _| view.session_id()).unwrap(),
            None,
            "a right click must park the active session"
        );
    } else {
        assert_eq!(
            ring.read_with(cx, |view, _| view.session_id()).unwrap(),
            None,
            "a fading ring answers for no session"
        );
        cx.executor().advance_clock(CLOSING);
        cx.run_until_parked();
        assert!(
            cx.windows().is_empty(),
            "a right click must dismiss the ring window"
        );
    }
    assert_eq!(
        live.observe(),
        None,
        "dismissal must drop the click-away session guard"
    );

    let mut commands = Vec::new();
    while let Ok(command) = sent.try_recv() {
        commands.push(command);
    }
    assert!(
        !commands
            .iter()
            .any(|command| matches!(command, OverlayCommand::Activate { .. })),
        "a right click must not activate a slot: {commands:?}"
    );
    assert!(
        commands.iter().any(|command| {
            matches!(
                command,
                OverlayCommand::Hover {
                    session_id,
                    position: Some(ActionRingPosition { folder: None, slot: ActionRingSlot::Top }),
                } if *session_id == ActionRingSessionId::new(7)
            )
        }),
        "the move onto the top slot should still hover: {commands:?}"
    );
    assert_eq!(
        commands.last(),
        Some(&OverlayCommand::Cancel {
            session_id: ActionRingSessionId::new(7)
        }),
        "commands: {commands:?}"
    );
}

#[test]
fn overlay_origin_stays_cursor_centered_away_from_edges() {
    let display = Bounds::new(Point::default(), Size::new(px(1600.0), px(1000.0)));
    let desired = point(px(600.0), px(300.0));
    assert_eq!(
        clamp_window_origin(desired, Size::new(px(400.0), px(400.0)), display),
        desired
    );
}

#[gpui::test]
fn reusable_ring_window_resets_hover_hands_off_session_and_retitles(cx: &mut TestAppContext) {
    let _locale_lock = crate::tests::LOCALE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    rust_i18n::set_locale("en");

    let live = Arc::new(ClickAwaySession::new());
    let (commands, mut sent) = mpsc::unbounded_channel();
    let hidden = || WindowOptions {
        show: false,
        ..ring_window_options()
    };

    let first_invocation = ActionRingInvocation {
        session_id: ActionRingSessionId::new(11),
        ..sized_invocation(ActionRingSize::Medium)
    };
    let show = |cx: &mut TestAppContext, invocation: &ActionRingInvocation| {
        let mut app = cx.to_async();
        let presented = present_reusable(&mut app, hidden(), invocation, &commands, &live);
        cx.foreground_executor().block_test(presented)
    };
    let first = show(cx, &first_invocation).expect("first reusable invocation opens one window");
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
    assert_eq!(live.observe(), Some(ActionRingSessionId::new(11)));

    let mut ring_cx = VisualTestContext::from_window(first.into(), cx);
    let centre = MEDIUM.window / 2.0;
    let top = point(px(centre), px(centre - MEDIUM.radius));
    ring_cx.simulate_mouse_move(top, None, Modifiers::default());
    assert_eq!(
        first.read_with(&ring_cx, |view, _| view.hovered()).unwrap(),
        Some(ActionRingSlot::Top.into())
    );
    assert_eq!(
        ring_cx.window_title().as_deref(),
        Some("OpenLogi Actions Ring")
    );

    rust_i18n::set_locale("zh-CN");
    let second_invocation = ActionRingInvocation {
        session_id: ActionRingSessionId::new(12),
        ..sized_invocation(ActionRingSize::Large)
    };
    let second = show(cx, &second_invocation)
        .expect("second reusable invocation reuses the existing window");
    assert_eq!(
        second.window_id(),
        first.window_id(),
        "reusable ring must keep the same window handle"
    );
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
    assert_eq!(
        second.read_with(cx, |view, _| view.session_id()).unwrap(),
        Some(ActionRingSessionId::new(12))
    );
    assert_eq!(
        second.read_with(cx, |view, _| view.hovered()).unwrap(),
        None,
        "previous session's hover must not leak into the new session"
    );
    assert_eq!(live.observe(), Some(ActionRingSessionId::new(12)));
    assert_eq!(
        VisualTestContext::from_window(second.into(), cx)
            .window_title()
            .as_deref(),
        Some("OpenLogi 操作环")
    );

    assert!(
        !second
            .update(cx, |view, _, cx| view
                .park_session(ActionRingSessionId::new(11), cx))
            .unwrap()
    );
    assert_eq!(live.observe(), Some(ActionRingSessionId::new(12)));
    assert_eq!(
        second.read_with(cx, |view, _| view.session_id()).unwrap(),
        Some(ActionRingSessionId::new(12))
    );

    assert!(
        second
            .update(cx, |view, _, cx| view
                .park_session(ActionRingSessionId::new(12), cx))
            .unwrap()
    );
    assert_eq!(live.observe(), None);
    assert_eq!(
        second.read_with(cx, |view, _| view.session_id()).unwrap(),
        None
    );
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);

    while sent.try_recv().is_ok() {}
    cx.update(|cx| session::dismiss_click_away(cx, ActionRingSessionId::new(12)));
    let _ = sent.try_recv().unwrap_err();

    rust_i18n::set_locale("en");
}

#[gpui::test]
fn a_slider_shows_its_value_only_while_the_pointer_is_on_it(cx: &mut TestAppContext) {
    let live = Arc::new(ClickAwaySession::new());
    let (commands, _sent) = mpsc::unbounded_channel();
    let pointer = cx.new(|_| RingPointer::default());
    let ring = cx.add_window(move |window, cx| {
        RingView::new(
            invocation(),
            commands,
            &live,
            Placement::Window,
            pointer,
            window,
            cx,
        )
    });
    let geometry = Geometry::of(&invocation());
    let centre = geometry.window / 2.0;
    let mut ring_cx = VisualTestContext::from_window(ring.into(), cx);
    let top = point(px(centre), px(centre - geometry.radius));
    ring_cx.simulate_mouse_move(top, None, Modifiers::default());

    let turned = ActionRingInvocation {
        value: Some(ActionRingValue {
            position: ActionRingSlot::Top.into(),
            text: "+0.35".to_string(),
            level: 53,
        }),
        ..invocation()
    };
    assert!(TestAppContext::update(&ring_cx, |cx| refresh(cx, &turned)));
    let shown = |cx: &VisualTestContext| {
        ring.read_with(cx, |view, _| match &view.state {
            RingState::Active(active) => active.value_at(ActionRingSlot::Top.into()).cloned(),
            _ => panic!("the ring stays open"),
        })
        .unwrap()
    };
    assert_eq!(shown(&ring_cx), turned.value);

    ring_cx.simulate_mouse_move(point(px(centre), px(centre)), None, Modifiers::default());
    assert_eq!(shown(&ring_cx), None);
}
