//! The ring itself: the GPUI view, and the window it is drawn in.
//!
//! Where a client can place its own windows, the window is the ring: a square
//! panel, sized by the ring's [`Geometry`], centred on the cursor and kept on
//! its display. Wayland allows neither half of that, so there each display gets
//! a window covering it and the same panel is drawn at the pointer, in the one
//! window that heard it last.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, AsyncApp, Bounds, ClickEvent, Context, Div, Entity, InteractiveElement,
    IntoElement, MouseMoveEvent, ParentElement, Pixels, Point, Render, SharedString, Size,
    StatefulInteractiveElement as _, Styled, Subscription, Task, Window, WindowHandle, WindowId,
    WindowOptions, div, point, prelude::FluentBuilder as _, px,
};
use openlogi_core::binding::{Action, ActionRingPosition, ActionRingSlot};
use openlogi_ipc::{
    ActionRingInvocation, ActionRingPresentation, ActionRingSessionId, ActionRingValue,
};
use tokio::sync::mpsc;

use crate::ipc::OverlayCommand;
use crate::session::{self, ClickAwaySession, ShowingRing};

mod layout;
mod motion;
mod paint;

pub(crate) use layout::Geometry;
#[cfg(any(not(target_os = "macos"), test))]
pub(crate) use motion::CLOSING;

use layout::{LabelPlace, Target};
use motion::Motion;
use paint::Bubble;

pub(crate) const RING_APP_ID: &str = "openlogi-action-ring";

/// A folder's items cannot be chosen sooner after it opens, so a fast flick
/// towards the folder does not run an item that was never seen.
const FAN_SETTLES: Duration = Duration::from_millis(120);
/// On the way from a folder to its outermost items the pointer crosses the slots
/// beside it. The folder stays open this long while the pointer moves outwards.
const CROSSING: Duration = Duration::from_millis(180);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    /// The window was opened at the cursor, so the panel fills it.
    Window,
    /// The window covers a display. The panel is drawn where the ring's
    /// [`RingPointer`] says, if it names this window.
    #[cfg_attr(
        all(windows, not(test)),
        expect(dead_code, reason = "only Wayland covers a display")
    )]
    AtPointer,
}

/// Wayland gives a ring one window per display, and the compositor decides
/// where each of them goes: GNOME stacks them all on one display (#1901). Each
/// window that heard the pointer would then draw a panel of its own, so the
/// ring's windows share this one record and only the last to hear the pointer
/// draws. That is the window on top, the only one a click can reach.
#[derive(Debug, Default)]
pub(crate) struct RingPointer {
    heard: Option<(WindowId, Point<Pixels>)>,
}

impl RingPointer {
    /// Returns whether the panel moved. A window's first report places the panel:
    /// it is the move synthesized from pointer-enter, which says where the ring was
    /// opened. Later reports while that window keeps the panel do not move it.
    pub(crate) fn hear(&mut self, window: WindowId, position: Point<Pixels>) -> bool {
        if self.heard.is_some_and(|(drawing, _)| drawing == window) {
            return false;
        }
        self.heard = Some((window, position));
        true
    }

    pub(crate) fn center_in(&self, window: WindowId) -> Option<Point<Pixels>> {
        self.heard
            .filter(|&(drawing, _)| drawing == window)
            .map(|(_, center)| center)
    }
}

struct ActiveRing {
    invocation: ActionRingInvocation,
    commands: mpsc::UnboundedSender<OverlayCommand>,
    motion: Motion,
    hovered: Option<Target>,
    /// Where the pointer was last, from the centre. `None` before it has moved.
    pointer: Option<(f32, f32)>,
    /// The folder that is fanned out, and since when.
    open: Option<(ActionRingSlot, Instant)>,
    /// Since when the pointer has been crossing other slots on its way from the open
    /// folder to its items.
    crossing: Option<Instant>,
    /// Publishes click-away identity for exactly this active session's lifetime:
    /// `None` once the ring fades.
    showing: Option<ShowingRing>,
}

impl ActiveRing {
    fn new(
        invocation: ActionRingInvocation,
        commands: mpsc::UnboundedSender<OverlayCommand>,
        showing: ShowingRing,
        now: Instant,
    ) -> Self {
        Self {
            invocation,
            commands,
            motion: Motion::opening(now),
            hovered: None,
            pointer: None,
            open: None,
            crossing: None,
            showing: Some(showing),
        }
    }

    fn geometry(&self) -> Geometry {
        Geometry::of(&self.invocation)
    }

    /// What is under `offset` now, without regard for how the pointer got there.
    fn aimed(&self, offset: (f32, f32), now: Instant) -> Option<Target> {
        let settled = self
            .open
            .filter(|(_, since)| now.saturating_duration_since(*since) >= FAN_SETTLES)
            .map(|(folder, _)| folder);
        layout::aimed(&self.invocation, self.geometry(), settled, offset)
    }

    /// Answers when to call this again with the pointer at rest, if what it chooses
    /// there depends on the time.
    fn point_at(&mut self, offset: (f32, f32), now: Instant) -> Option<Duration> {
        let before = self.pointer.replace(offset);
        let aimed = self.aimed(offset, now);
        let distance = |(x, y): (f32, f32)| x.hypot(y);
        let outwards = distance(offset) > self.geometry().radius
            && before.is_some_and(|before| distance(offset) > distance(before));
        let leaves_folder = self.open.is_some_and(|(folder, _)| {
            aimed.and_then(|target| target.open_folder(&self.invocation)) != Some(folder)
        });
        if leaves_folder && outwards {
            let since = *self.crossing.get_or_insert(now);
            let left = CROSSING.saturating_sub(now.saturating_duration_since(since));
            if !left.is_zero() {
                return Some(left);
            }
        }
        self.crossing = None;
        self.hover(aimed, now);
        self.open
            .map(|(_, since)| FAN_SETTLES.saturating_sub(now.saturating_duration_since(since)))
            .filter(|left| !left.is_zero())
    }

    fn hover(&mut self, target: Option<Target>, now: Instant) {
        if self.hovered == target {
            return;
        }
        self.hovered = target;
        self.motion.point_at(target, &self.invocation, now);
        let folder = target.and_then(|target| target.open_folder(&self.invocation));
        if self.open.map(|(open, _)| open) != folder {
            self.open = folder.map(|folder| (folder, now));
        }
        let _ = self.commands.send(OverlayCommand::Hover {
            session_id: self.invocation.session_id,
            position: target.map(Into::into),
        });
    }

    /// The pointer rests on the centre circle when the ring opens under it.
    fn aims_at_cancel(&self) -> bool {
        self.hovered.is_none()
            && self
                .pointer
                .is_none_or(|(x, y)| x.hypot(y) <= self.geometry().cancel / 2.0)
    }

    /// Whether the slot under the pointer runs an action when it is chosen.
    #[cfg(not(target_os = "macos"))]
    fn aims_at_action(&self) -> bool {
        self.hovered
            .and_then(|target| target.presentation(&self.invocation))
            .is_some_and(|shown| shown.folder.is_none())
    }

    /// The value of a slider shows while the pointer is on it. The agent hears later
    /// than this view that the pointer has left.
    fn value_at(&self, target: Target) -> Option<&ActionRingValue> {
        self.invocation.value.as_ref().filter(|value| {
            self.hovered == Some(target) && value.position == ActionRingPosition::from(target)
        })
    }

    fn slots(&self, now: Instant) -> Vec<Div> {
        let geometry = self.geometry();
        let presence = self.motion.presence(now).slots;
        // The slots move out from around the centre as they appear.
        let orbit = 0.3f32.mul_add(presence, 0.7);
        ActionRingSlot::ALL
            .into_iter()
            .map(|slot| {
                let target = Target::from(slot);
                let (x, y) = layout::centre_of(target, &self.invocation, geometry);
                let at = (x * orbit, y * orbit);
                let Some(shown) = self.invocation.slots.get(&slot) else {
                    return paint::empty_bubble(geometry, at, presence);
                };
                paint::bubble(
                    geometry,
                    Bubble {
                        at,
                        icon: shown.icon.asset_path().into(),
                        highlight: self.motion.highlight(target, now),
                        presence,
                        scale: 1.0,
                        value: self.value_at(target),
                    },
                )
            })
            .collect()
    }

    fn folder_marks(&self, now: Instant) -> Vec<impl IntoElement + use<>> {
        let geometry = self.geometry();
        let presence = self.motion.presence(now).slots;
        self.invocation
            .slots
            .iter()
            .filter(|(_, shown)| shown.folder.is_some())
            .map(|(slot, _)| {
                let at = layout::centre_of((*slot).into(), &self.invocation, geometry);
                let closed = 1.0 - self.motion.fan(*slot, now);
                // Once the slots have all but arrived, so the mark need not move.
                paint::folder_mark(geometry, at, ((presence - 0.8) * 5.0).max(0.0) * closed)
            })
            .collect()
    }

    fn folder_items(&self, now: Instant) -> Vec<Div> {
        let geometry = self.geometry();
        let presence = self.motion.presence(now).slots;
        self.invocation
            .slots
            .keys()
            .map(|folder| (*folder, self.motion.fan(*folder, now)))
            .filter(|(_, out)| *out > 0.0)
            .flat_map(|(folder, out)| {
                layout::fan(folder, &self.invocation)
                    .into_iter()
                    .map(move |(item, angle)| (folder, item, angle, out))
            })
            .filter_map(|(folder, item, angle, out)| {
                let shown = item.presentation(&self.invocation)?;
                Some(paint::bubble(
                    geometry,
                    Bubble {
                        at: layout::fanning_out(folder, angle, geometry, out),
                        icon: shown.icon.asset_path().into(),
                        highlight: self.motion.highlight(item, now),
                        presence: out * presence,
                        scale: 0.5f32.mul_add(out, 0.5),
                        value: self.value_at(item),
                    },
                ))
            })
            .collect()
    }

    /// `visible` is the part of the panel on the display, from the centre.
    fn label(&self, visible: Bounds<Pixels>) -> Option<Div> {
        let target = self.hovered?;
        let shown = target.presentation(&self.invocation)?;
        // Its items stand where the label of an open folder would.
        if shown.folder.as_ref().is_some_and(|items| !items.is_empty()) {
            return None;
        }
        let geometry = self.geometry();
        let at = layout::centre_of(target, &self.invocation, geometry);
        Some(paint::label(
            geometry,
            LabelPlace::of(at, geometry, visible),
            label_text(shown),
        ))
    }

    fn panel(&self, visible: Bounds<Pixels>, now: Instant) -> Div {
        let geometry = self.geometry();
        div()
            .relative()
            .size(px(geometry.window))
            .when(cfg!(target_os = "macos"), |panel| {
                panel.child(paint::footprint(geometry))
            })
            .children(self.folder_items(now))
            .children(self.folder_marks(now))
            .children(self.slots(now))
            .child(paint::cancel_bubble(
                geometry,
                self.aims_at_cancel(),
                self.motion.presence(now).cancel,
            ))
            .when(!self.motion.closing(), |panel| {
                panel.children(self.label(visible))
            })
    }
}

/// User-authored labels render verbatim: passing them through the localization
/// table would translate any label that happens to collide with a known key
/// ("Copy" → "Copier" under fr).
fn label_text(shown: &ActionRingPresentation) -> SharedString {
    if shown.literal {
        shown.label.clone()
    } else if shown.folder.is_some() {
        rust_i18n::t!("action_ring.folder").into_owned()
    } else if let Some(key) = Action::translation_key_for_label(&shown.label) {
        rust_i18n::t!(key).into_owned()
    } else {
        shown.label.clone()
    }
    .into()
}

enum RingState {
    /// No ring. On macOS the window waits here for the next one.
    Parked,
    /// Compiles Metal pipelines and uploads a glyph into the atlas before the first
    /// real invocation.
    #[cfg(target_os = "macos")]
    Warming,
    Active(ActiveRing),
    /// The session is over and the window goes once the ring has faded.
    #[cfg(not(target_os = "macos"))]
    Fading(ActiveRing),
}

pub(crate) struct RingView {
    state: RingState,
    placement: Placement,
    /// Shared by every window of this ring.
    pointer: Entity<RingPointer>,
    /// Aims again while the pointer rests, once time changes what it aims at.
    settling: Option<Task<()>>,
    /// Redraws this window when the panel moves, whichever window took it.
    _pointer_changes: Subscription,
}

fn observe_pointer(
    pointer: &Entity<RingPointer>,
    window: &mut Window,
    cx: &mut Context<RingView>,
) -> Subscription {
    cx.observe_in(pointer, window, |this, pointer, window, cx| {
        // A window that stopped drawing the panel has no slot under the pointer.
        if pointer
            .read(cx)
            .center_in(window.window_handle().window_id())
            .is_none()
        {
            this.forget_pointer(cx);
        }
        cx.notify();
    })
}

impl RingView {
    #[cfg(any(not(target_os = "macos"), test))]
    pub(crate) fn new(
        invocation: ActionRingInvocation,
        commands: mpsc::UnboundedSender<OverlayCommand>,
        live: &Arc<ClickAwaySession>,
        placement: Placement,
        pointer: Entity<RingPointer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let showing = live.showing(invocation.session_id);
        let pointer_changes = observe_pointer(&pointer, window, cx);
        Self {
            state: RingState::Active(ActiveRing::new(
                invocation,
                commands,
                showing,
                cx.background_executor().now(),
            )),
            placement,
            pointer,
            settling: None,
            _pointer_changes: pointer_changes,
        }
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn new_parked(
        placement: Placement,
        pointer: Entity<RingPointer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let pointer_changes = observe_pointer(&pointer, window, cx);
        Self {
            state: RingState::Parked,
            placement,
            pointer,
            settling: None,
            _pointer_changes: pointer_changes,
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn new_warming(
        pointer: Entity<RingPointer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let pointer_changes = observe_pointer(&pointer, window, cx);
        Self {
            state: RingState::Warming,
            placement: Placement::Window,
            pointer,
            settling: None,
            _pointer_changes: pointer_changes,
        }
    }

    /// Does nothing when a real invocation already activated the view.
    #[cfg(target_os = "macos")]
    pub(crate) fn finish_warm_up(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, RingState::Warming) {
            self.state = RingState::Parked;
            cx.notify();
        }
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn present(
        &mut self,
        invocation: ActionRingInvocation,
        commands: mpsc::UnboundedSender<OverlayCommand>,
        live: &Arc<ClickAwaySession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Publish the new session BEFORE dropping any previous `ShowingRing`
        // guard so an in-flight outside click cannot observe `None` or pair
        // the old session id with the new ring.
        let showing = live.showing(invocation.session_id);
        self.state = RingState::Active(ActiveRing::new(
            invocation,
            commands,
            showing,
            cx.background_executor().now(),
        ));
        window.set_window_title(&window_title());
        cx.notify();
    }

    /// Show a newer state of the ring this view already shows, where it stands.
    /// Answers whether it shows that ring.
    fn refresh(&mut self, invocation: &ActionRingInvocation, cx: &mut Context<Self>) -> bool {
        let RingState::Active(active) = &mut self.state else {
            return false;
        };
        if active.invocation.session_id != invocation.session_id {
            return false;
        }
        active.invocation = invocation.clone();
        cx.notify();
        true
    }

    /// Play the opening from its start. The window is created before it is put in
    /// its place, and must not open where nobody sees it.
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn restart_opening(&mut self, cx: &mut Context<Self>) {
        if let RingState::Active(active) = &mut self.state {
            active
                .motion
                .restart_opening(cx.background_executor().now());
            cx.notify();
        }
    }

    /// For a session the agent ended. A held trigger's release over an action runs
    /// it, and that action must not meet this window where it clicks or takes a
    /// screenshot, so then the window goes at once.
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn ended(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.state {
            RingState::Active(active) if active.aims_at_action() => window.remove_window(),
            _ => {
                self.fade_out(window, cx);
            }
        }
    }

    /// End the session and remove the window once the ring has faded. Reports whether
    /// a session was active.
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn fade_out(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !matches!(self.state, RingState::Active(_)) {
            return false;
        }
        self.settling = None;
        let RingState::Active(mut active) = std::mem::replace(&mut self.state, RingState::Parked)
        else {
            return false;
        };
        active.showing = None;
        active.motion.close(cx.background_executor().now());
        self.state = RingState::Fading(active);
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(CLOSING).await;
            let _ = cx.update(|window, _| window.remove_window());
        })
        .detach();
        cx.notify();
        true
    }

    /// Take the pointer at `position` in `window`.
    fn point_at(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let RingState::Active(active) = &mut self.state else {
            return;
        };
        let Some(offset) = offset_from_centre(
            self.placement,
            active.geometry(),
            self.pointer.read(cx),
            window,
            position,
        ) else {
            return;
        };
        if active.pointer != Some(offset) {
            cx.notify();
        }
        self.aim(offset, window, cx);
    }

    fn aim(&mut self, offset: (f32, f32), window: &mut Window, cx: &mut Context<Self>) {
        self.settling = None;
        let RingState::Active(active) = &mut self.state else {
            return;
        };
        let hovered = active.hovered;
        let wait = active.point_at(offset, cx.background_executor().now());
        if active.hovered != hovered {
            cx.notify();
        }
        // A pointer at rest sends nothing that would ask again.
        self.settling = wait.map(|wait| {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update_in(cx, |this, window, cx| this.aim(offset, window, cx));
            })
        });
    }

    fn forget_pointer(&mut self, cx: &mut Context<Self>) {
        self.settling = None;
        if let RingState::Active(active) = &mut self.state {
            active.pointer = None;
            active.crossing = None;
            active.hover(None, cx.background_executor().now());
        }
    }

    /// Reports whether a session was active.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn park(&mut self, cx: &mut Context<Self>) -> bool {
        if !matches!(self.state, RingState::Active(_)) {
            return false;
        }
        self.settling = None;
        self.state = RingState::Parked;
        cx.notify();
        true
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn park_session(
        &mut self,
        session_id: ActionRingSessionId,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.session_id() != Some(session_id) {
            return false;
        }
        self.park(cx)
    }

    pub(crate) const fn session_id(&self) -> Option<ActionRingSessionId> {
        match &self.state {
            RingState::Active(active) => Some(active.invocation.session_id),
            RingState::Parked => None,
            #[cfg(target_os = "macos")]
            RingState::Warming => None,
            #[cfg(not(target_os = "macos"))]
            RingState::Fading(_) => None,
        }
    }

    /// The window is dismissed by the caller, which is the only one holding the
    /// handle.
    pub(crate) fn cancel(&self) {
        if let RingState::Active(active) = &self.state {
            let _ = active.commands.send(OverlayCommand::Cancel {
                session_id: active.invocation.session_id,
            });
        }
    }

    #[cfg(test)]
    pub(crate) fn hovered(&self) -> Option<ActionRingPosition> {
        match &self.state {
            RingState::Active(active) => active.hovered.map(Into::into),
            _ => None,
        }
    }
}

/// What a click on the ring does, held by the click handlers, which must not borrow
/// the view while the dismissal reaches every ring window.
#[derive(Clone)]
struct Choice {
    session_id: ActionRingSessionId,
    commands: mpsc::UnboundedSender<OverlayCommand>,
    view: Entity<RingView>,
}

impl Choice {
    /// Runs the action under `position`, or closes the ring where there is none. A
    /// folder is open already, and stays open.
    fn choose(&self, position: Point<Pixels>, window: &mut Window, cx: &mut App) {
        // Aimed afresh: the pointer may still be crossing from a folder.
        let now = cx.background_executor().now();
        let view = self.view.read(cx);
        let RingState::Active(active) = &view.state else {
            return;
        };
        let target = offset_from_centre(
            view.placement,
            active.geometry(),
            view.pointer.read(cx),
            window,
            position,
        )
        .and_then(|offset| active.aimed(offset, now));
        let Some(target) = target else {
            self.cancel(window, cx);
            return;
        };
        let runs = target
            .presentation(&active.invocation)
            .is_some_and(|shown| shown.folder.is_none());
        if runs {
            let _ = self.commands.send(OverlayCommand::Activate {
                session_id: self.session_id,
                position: target.into(),
            });
            session::dismiss_from_window(cx, window, &self.view, self.session_id);
        }
    }

    fn cancel(&self, window: &mut Window, cx: &mut App) {
        let _ = self.commands.send(OverlayCommand::Cancel {
            session_id: self.session_id,
        });
        session::fade_from_window(cx, window, &self.view, self.session_id);
    }
}

impl Render for RingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().id("ring-root").relative().size_full();
        let (ring, answers) = match &self.state {
            RingState::Active(active) => (active, true),
            #[cfg(not(target_os = "macos"))]
            RingState::Fading(ring) => (ring, false),
            RingState::Parked => return root,
            #[cfg(target_os = "macos")]
            RingState::Warming => {
                return root.child(
                    gpui::svg()
                        .path(openlogi_ui::action_icons::RING_CANCEL_ICON)
                        .size(px(14.0)),
                );
            }
        };
        let now = cx.background_executor().now();
        if ring.motion.moving(now) {
            window.request_animation_frame();
        }
        let center = self
            .pointer
            .read(cx)
            .center_in(window.window_handle().window_id());
        let geometry = ring.geometry();
        let panel =
            panel_origin(self.placement, geometry, center, window.viewport_size()).map(|origin| {
                let centre = origin + half_window(geometry);
                let shown = visible_in(self.placement, window, cx);
                let visible = Bounds::new(shown.origin - centre, shown.size);
                div()
                    .absolute()
                    .left(origin.x)
                    .top(origin.y)
                    .child(ring.panel(visible, now))
            });
        let root = root.children(panel);
        if !answers {
            return root;
        }
        let chosen = Choice {
            session_id: ring.invocation.session_id,
            commands: ring.commands.clone(),
            view: cx.entity(),
        };
        let cancelled = chosen.clone();
        root.on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
            let heard_in = window.window_handle().window_id();
            if matches!(this.placement, Placement::AtPointer) {
                this.pointer.update(cx, |pointer, cx| {
                    if pointer.hear(heard_in, event.position) {
                        cx.notify();
                    }
                });
            }
            this.point_at(event.position, window, cx);
        }))
        .on_click(move |event: &ClickEvent, window, cx| {
            chosen.choose(event.position(), window, cx);
        })
        // A right click anywhere on the ring closes it without an action, whichever
        // slot it is aimed at: the way out a hand on the mouse reaches without moving
        // to the centre.
        .on_aux_click(move |event: &ClickEvent, window, cx| {
            if event.is_right_click() {
                cancelled.cancel(window, cx);
            }
        })
    }
}

fn half_window(geometry: Geometry) -> Point<Pixels> {
    point(px(geometry.window / 2.0), px(geometry.window / 2.0))
}

/// The part of `window` that is on its display, in the window's own space. A ring
/// near an edge hangs over it.
fn visible_in(placement: Placement, window: &Window, cx: &App) -> Bounds<Pixels> {
    let whole = Bounds::new(Point::default(), window.viewport_size());
    if matches!(placement, Placement::AtPointer) {
        return whole;
    }
    let Some(display) = window.display(cx) else {
        return whole;
    };
    let display = display.bounds();
    let on_display = Bounds::new(display.origin - window.bounds().origin, display.size);
    // The ring's centre is always on its display. Where the two disagree, they are
    // not in one space, and the display says nothing about the window.
    if on_display.contains(&whole.center()) {
        whole.intersect(&on_display)
    } else {
        whole
    }
}

/// `None` while this window does not draw the panel.
fn offset_from_centre(
    placement: Placement,
    geometry: Geometry,
    pointer: &RingPointer,
    window: &Window,
    position: Point<Pixels>,
) -> Option<(f32, f32)> {
    let center = pointer.center_in(window.window_handle().window_id());
    let origin = panel_origin(placement, geometry, center, window.viewport_size())?;
    let offset = position - origin - half_window(geometry);
    Some((offset.x.as_f32(), offset.y.as_f32()))
}

/// Show `invocation` in the windows that already show an earlier state of the same
/// session. Answers whether there were any.
pub(crate) fn refresh(cx: &mut App, invocation: &ActionRingInvocation) -> bool {
    let mut shown = false;
    for handle in cx.windows() {
        if let Some(ring) = handle.downcast::<RingView>() {
            shown |= ring
                .update(cx, |view, _, cx| view.refresh(invocation, cx))
                .unwrap_or(false);
        }
    }
    shown
}

pub(crate) fn ring_window_options() -> WindowOptions {
    crate::platform::window_options(RING_APP_ID)
}

pub(crate) fn window_title() -> String {
    rust_i18n::t!("overlay.actions_ring_window_title").into_owned()
}

/// Each window is named inside `open_window` so multi-display Wayland openings
/// never leave secondary windows untitled.
#[cfg(any(not(target_os = "macos"), test))]
pub(crate) async fn open_windows(
    cx: &mut AsyncApp,
    openings: Vec<Vec<(WindowOptions, Placement)>>,
    invocation: &ActionRingInvocation,
    commands: &mpsc::UnboundedSender<OverlayCommand>,
    live_session: &Arc<ClickAwaySession>,
) -> Option<WindowHandle<RingView>> {
    let pointer = cx.new(|_| RingPointer::default());
    let title = window_title();
    crate::platform::open_first(openings, async |(options, panel)| {
        let invocation = invocation.clone();
        let commands = commands.clone();
        let pointer = pointer.clone();
        let live_session = Arc::clone(live_session);
        let title = title.clone();
        cx.open_window(options, move |window, cx| {
            window.set_window_title(&title);
            cx.new(|cx| {
                RingView::new(
                    invocation,
                    commands,
                    &live_session,
                    panel,
                    pointer,
                    window,
                    cx,
                )
            })
        })
        .await
    })
    .await
}

#[cfg(any(target_os = "macos", test))]
pub(crate) async fn present_reusable(
    cx: &mut AsyncApp,
    hidden_options: WindowOptions,
    invocation: &ActionRingInvocation,
    commands: &mpsc::UnboundedSender<OverlayCommand>,
    live_session: &Arc<ClickAwaySession>,
) -> anyhow::Result<WindowHandle<RingView>> {
    let existing = cx.update(|cx| {
        cx.windows()
            .into_iter()
            .find_map(|handle| handle.downcast::<RingView>())
    });
    if let Some(handle) = existing {
        handle.update(cx, |view, window, cx| {
            view.present(
                invocation.clone(),
                commands.clone(),
                live_session,
                window,
                cx,
            );
        })?;
        return Ok(handle);
    }
    let pointer = cx.new(|_| RingPointer::default());
    let invocation = invocation.clone();
    let commands = commands.clone();
    let live_session = Arc::clone(live_session);
    cx.open_window(hidden_options, move |window, cx| {
        cx.new(|cx| {
            let mut view = RingView::new_parked(Placement::Window, pointer, window, cx);
            view.present(invocation, commands, &live_session, window, cx);
            view
        })
    })
    .await
}

/// `center` is where this window heard the pointer, if it draws the panel.
/// `viewport` is the pointer's space. Display bounds are logical pixels and
/// disagree with it under fractional scaling, so the clamp cannot use them.
fn panel_origin(
    placement: Placement,
    geometry: Geometry,
    center: Option<Point<Pixels>>,
    viewport: Size<Pixels>,
) -> Option<Point<Pixels>> {
    let center = match placement {
        Placement::Window => return Some(Point::default()),
        Placement::AtPointer => center?,
    };
    let size = Size::new(px(geometry.window), px(geometry.window));
    Some(clamp_window_origin(
        center - half_window(geometry),
        size,
        Bounds::new(Point::default(), viewport).dilate(px(geometry.overhang)),
    ))
}

pub(crate) fn clamp_window_origin(
    desired: Point<Pixels>,
    window_size: Size<Pixels>,
    display: Bounds<Pixels>,
) -> Point<Pixels> {
    let max = point(
        display.right() - window_size.width,
        display.bottom() - window_size.height,
    );
    desired.clamp(&display.origin, &max)
}

#[cfg(test)]
mod tests;
