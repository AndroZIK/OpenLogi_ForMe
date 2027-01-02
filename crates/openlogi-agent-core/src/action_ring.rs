//! Agent-owned Actions Ring invocation and selection state.
//!
//! The overlay receives an opaque session and a read-only presentation
//! snapshot. Executable actions remain in the agent, and IPC commands can
//! select only a position in that authoritative snapshot.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use openlogi_core::action_ring::DISPLAY_LIFETIME;
use openlogi_core::binding::{
    Action, ActionRingEntry, ActionRingIcon, ActionRingItem, ActionRingLayout, ActionRingPosition,
    ActionRingSize, ActionRingSlot, RingSlider,
};
use openlogi_core::config::ConfigKey;
use openlogi_hid::DeviceRoute;
use openlogi_ipc::{
    ActionRingCommandError, ActionRingInvocation, ActionRingPresentation, ActionRingSessionId,
    ActionRingValue, Generation, RingObservation,
};
use tokio::sync::watch;
use tokio::time::Instant;

mod slider;

use slider::{SliderInput, SliderReading, SliderTicket};

/// The two clocks do not start together: a session is stamped in `begin`,
/// while the overlay's timer starts only once the long poll has delivered the
/// invocation and the window is up. Giving them equal durations expired the
/// session *before* the ring the user could still click disappeared, and a
/// click landing in that tail returned `SessionNotFound` — the window closed
/// and the action silently did not run. This covers that gap plus the click's
/// round-trip back.
const SESSION_GRACE: Duration = Duration::from_secs(3);

/// No session outlives this, counted from when it opened or its slider was last
/// turned: hover, activation, and cancel all find an older one expired. Work that
/// must not outlast a session, but may never hear it close (the overlay can exit
/// without cancelling), ends this long after the session opened.
pub const SESSION_LIFETIME: Duration = DISPLAY_LIFETIME.saturating_add(SESSION_GRACE);

/// A shorter press is a click: the ring stays open for the pointer to pick a
/// slot, so a hand still moving the mouse as it clicks cannot run an action
/// it only passed over.
pub const HOLD_TO_CHOOSE: Duration = Duration::from_millis(250);

/// Immutable input used to open one ring session.
pub struct ActionRingSessionSpec {
    /// Config key of the device whose control opened the ring.
    pub device_key: ConfigKey,
    /// `None` when config or capabilities do not allow feedback.
    pub haptic_route: Option<DeviceRoute>,
    /// Exact layout the agent will execute for this session.
    pub layout: ActionRingLayout,
    /// `None` follows the overlay host's system locale.
    pub language: Option<String>,
    /// How large the overlay draws the ring.
    pub size: ActionRingSize,
}

/// A validated slot activation returned to the action dispatcher.
pub struct ActionRingActivation {
    /// Config key of the device whose control opened the ring.
    pub device_key: ConfigKey,
    /// Action snapshotted when the ring opened.
    pub action: Action,
    /// Route of the triggering device when activation feedback is available.
    pub haptic_route: Option<DeviceRoute>,
}

/// A validated hover transition that may play feedback.
#[derive(Debug, PartialEq, Eq)]
pub struct ActionRingHover {
    /// Route of the triggering device when hover feedback is available.
    pub haptic_route: Option<DeviceRoute>,
}

/// What releasing the trigger that opened the ring did to it.
pub enum ActionRingRelease {
    /// The press was a click or ended over a folder, which leaves the ring open for
    /// the pointer, or no ring was waiting on a held trigger.
    Kept,
    /// Held with no slot highlighted, so the ring closed without an action.
    Cancelled {
        /// The session that closed.
        session_id: ActionRingSessionId,
    },
    /// Held over a slot, so the ring closed and that slot's action runs.
    Activated {
        /// The session that closed.
        session_id: ActionRingSessionId,
        /// The action to run.
        activation: ActionRingActivation,
    },
}

struct Session {
    invocation: ActionRingInvocation,
    device_key: ConfigKey,
    haptic_route: Option<DeviceRoute>,
    layout: ActionRingLayout,
    hovered: Option<ActionRingPosition>,
    /// The slider under the pointer.
    slider: Option<HoveredSlider>,
    trigger_held: bool,
    /// When the trigger that opened the ring went down.
    pressed_at: Instant,
    /// When the ring opened, or its slider was last turned.
    opened_at: Instant,
}

/// One stay of the pointer on a slider. A later stay, also on the same slot, has
/// a ticket of its own, so a late answer about this one is told from it.
#[derive(Clone, Copy)]
struct HoveredSlider {
    ticket: SliderTicket,
    position: ActionRingPosition,
}

impl Session {
    fn slider_at(&self, position: ActionRingPosition) -> Option<RingSlider> {
        self.layout.entry(position)?.action().slider()
    }

    fn holds_folder(&self, position: ActionRingPosition) -> bool {
        position.folder.is_none() && self.layout.folder(position.slot).is_some()
    }

    fn holds_anything(&self, position: ActionRingPosition) -> bool {
        self.holds_folder(position) || self.layout.entry(position).is_some()
    }

    fn activate(self, position: ActionRingPosition) -> Option<ActionRingActivation> {
        Some(ActionRingActivation {
            action: self.layout.entry(position)?.action().clone(),
            device_key: self.device_key,
            haptic_route: self.haptic_route,
        })
    }
}

fn present(layout: &ActionRingLayout) -> BTreeMap<ActionRingSlot, ActionRingPresentation> {
    layout
        .slots
        .iter()
        .map(|(slot, item)| {
            let presentation = match item {
                ActionRingItem::Action(entry) => present_action(entry),
                ActionRingItem::Folder(folder) => ActionRingPresentation {
                    label: folder.custom_label().unwrap_or_default().to_owned(),
                    literal: folder.custom_label().is_some(),
                    icon: folder.icon(),
                    folder: Some(
                        folder
                            .slots
                            .iter()
                            .map(|(slot, entry)| (*slot, present_action(entry)))
                            .collect(),
                    ),
                },
            };
            (*slot, presentation)
        })
        .collect()
}

fn present_action(entry: &ActionRingEntry) -> ActionRingPresentation {
    let action = entry.action();
    ActionRingPresentation {
        label: entry
            .custom_label()
            .map_or_else(|| action.label(), str::to_owned),
        literal: entry.custom_label().is_some(),
        icon: entry
            .custom_icon()
            .unwrap_or_else(|| ActionRingIcon::for_action(action)),
        folder: None,
    }
}

#[derive(Default)]
struct State {
    active: Option<Session>,
}

impl State {
    fn expire(&mut self) {
        if self
            .active
            .as_ref()
            .is_some_and(|session| session.opened_at.elapsed() > SESSION_LIFETIME)
        {
            self.active = None;
        }
    }

    fn showing(&self) -> bool {
        matches!(&self.active, Some(session) if !session.layout.slots.is_empty())
    }

    fn session_of_slider(&mut self, ticket: SliderTicket) -> Option<&mut Session> {
        self.active
            .as_mut()
            .filter(|session| session.slider.is_some_and(|slider| slider.ticket == ticket))
    }

    fn active_session(
        &mut self,
        session_id: ActionRingSessionId,
    ) -> Result<&mut Session, ActionRingCommandError> {
        match self.active.as_mut() {
            Some(session) if session.invocation.session_id == session_id => Ok(session),
            _ => Err(ActionRingCommandError::SessionNotFound),
        }
    }
}

/// Shared ring state used by input dispatch and IPC handlers.
pub struct ActionRingManager {
    next_session: AtomicU64,
    state: Mutex<State>,
    /// Derived from [`Self::state`] after every change, so "no ring" is simply the
    /// absence of one — there is no closed message to invent, and an overlay that
    /// restarts mid-ring reads the live one instead of having missed its
    /// invocation.
    published: watch::Sender<RingObservation>,
    /// The ticket of the hovered slider, or 0. Derived from [`Self::state`] like
    /// [`Self::published`], for the input hook, which may not wait for a lock.
    hovered_slider: AtomicU64,
    next_slider: AtomicU64,
    /// Turns the sliders. `None` leaves the wheel its own meaning.
    sliders: Option<Sliders>,
}

struct Sliders {
    inputs: Sender<SliderInput>,
    /// Whether this system lets that value be turned.
    available: fn(RingSlider) -> bool,
}

impl Default for ActionRingManager {
    fn default() -> Self {
        // Generation 1: 0 is the observer's "seen nothing" sentinel.
        let (published, _) = watch::channel(RingObservation {
            generation: 1,
            invocation: None,
        });
        Self {
            next_session: AtomicU64::new(1),
            state: Mutex::new(State::default()),
            published,
            hovered_slider: AtomicU64::new(0),
            next_slider: AtomicU64::new(1),
            sliders: None,
        }
    }
}

impl ActionRingManager {
    /// A manager whose sliders can be turned.
    pub fn with_sliders() -> std::io::Result<Arc<Self>> {
        let (sender, inputs) = std::sync::mpsc::channel();
        let manager = Arc::new(Self {
            sliders: Some(Sliders {
                inputs: sender,
                available: slider::available,
            }),
            ..Self::default()
        });
        slider::spawn(Arc::downgrade(&manager), inputs)?;
        Ok(manager)
    }

    /// Open or replace the current session and wake the overlay long-poll.
    pub fn begin(&self, spec: ActionRingSessionSpec) -> ActionRingInvocation {
        let session_id = self.next_session_id();
        let invocation = ActionRingInvocation {
            session_id,
            slots: present(&spec.layout),
            language: spec.language,
            size: spec.size,
            value: None,
        };
        let now = Instant::now();
        let mut state = self.state();
        state.active = Some(Session {
            invocation: invocation.clone(),
            device_key: spec.device_key,
            haptic_route: spec.haptic_route,
            layout: spec.layout,
            hovered: None,
            slider: None,
            trigger_held: true,
            pressed_at: now,
            opened_at: now,
        });
        self.publish(&state);
        invocation
    }

    fn next_session_id(&self) -> ActionRingSessionId {
        ActionRingSessionId::new(self.next_session.fetch_add(1, Ordering::Relaxed))
    }

    /// The returned session id tells the caller which session a second press of the
    /// ring trigger ended.
    ///
    /// Dismissing simply removes the session, so a trigger press racing the
    /// close finds none and opens a fresh ring.
    pub fn dismiss_active(&self) -> Option<ActionRingSessionId> {
        let mut state = self.state();
        self.expire_and_publish(&mut state);
        let dismissed = if state.showing() {
            state
                .active
                .take()
                .map(|session| session.invocation.session_id)
        } else {
            None
        };
        self.publish(&state);
        dismissed
    }

    /// Whether a ring is showing that a trigger press would dismiss — the
    /// same test [`Self::dismiss_active`] makes, without dismissing.
    pub fn is_showing(&self) -> bool {
        let mut state = self.state();
        self.expire_and_publish(&mut state);
        state.showing()
    }

    /// Every close path republishes the state. Rapid updates may replace
    /// intermediate states before a subscriber reads them.
    pub fn subscribe(&self) -> watch::Receiver<RingObservation> {
        self.published.subscribe()
    }

    /// Serve one [`Agent::observe_action_ring`](openlogi_ipc::Agent::observe_action_ring).
    pub async fn observe(&self, since: Generation) -> RingObservation {
        crate::observable::observe_change(&self.published, since).await
    }

    /// Give the wheel to the hovered slider: `steps` of it, positive for more.
    /// `false` when no slider is hovered and the wheel keeps its own meaning.
    ///
    /// Never blocks, so the input hook may call it.
    pub fn turn_slider(&self, steps: f64) -> bool {
        let Some(sliders) = &self.sliders else {
            return false;
        };
        let Some(ticket) = SliderTicket::new(self.hovered_slider.load(Ordering::Acquire)) else {
            return false;
        };
        sliders
            .inputs
            .send(SliderInput::Turned {
                ticket,
                steps,
                at: std::time::Instant::now(),
            })
            .is_ok()
    }

    /// Whether the pointer is still on that slider. Turning it keeps the ring
    /// open, as it does in the overlay.
    fn keep_slider_open(&self, ticket: SliderTicket) -> bool {
        let mut state = self.state();
        self.expire_and_publish(&mut state);
        let Some(session) = state.session_of_slider(ticket) else {
            return false;
        };
        session.opened_at = Instant::now();
        true
    }

    /// Show what a slider stands at, unless the pointer has left it. `None`
    /// means that there is nothing it could change.
    fn show_slider_value(&self, ticket: SliderTicket, reading: Option<SliderReading>) {
        let mut state = self.state();
        if let Some(session) = state.session_of_slider(ticket)
            && let Some(slider) = session.slider
        {
            let reading = reading.unwrap_or_else(|| SliderReading {
                text: "–".to_owned(),
                level: 0,
            });
            session.invocation.value = Some(ActionRingValue {
                position: slider.position,
                text: reading.text,
                level: reading.level,
            });
            // The overlay starts the ring's time over when it shows a value.
            session.opened_at = Instant::now();
            self.publish(&state);
        }
    }

    /// The slider now under the pointer, or none.
    fn hover_slider(&self, session: &mut Session) {
        let slider = self
            .sliders
            .as_ref()
            .zip(session.hovered)
            .and_then(|(sliders, position)| {
                let slider = session
                    .slider_at(position)
                    .filter(|slider| (sliders.available)(*slider))?;
                let ticket = SliderTicket::new(self.next_slider.fetch_add(1, Ordering::Relaxed))?;
                // Before the ticket is published, so the worker knows the slider when
                // its first rotation arrives.
                sliders
                    .inputs
                    .send(SliderInput::Hovered { ticket, slider })
                    .ok()?;
                Some(HoveredSlider { ticket, position })
            });
        session.slider = slider;
        session.invocation.value = None;
    }

    fn publish(&self, state: &State) {
        let slider = state.active.as_ref().and_then(|session| session.slider);
        self.hovered_slider.store(
            slider.map_or(0, |slider| slider.ticket.get()),
            Ordering::Release,
        );
        let invocation = state
            .active
            .as_ref()
            .map(|session| session.invocation.clone());
        self.published.send_if_modified(|observed| {
            if observed.invocation == invocation {
                return false;
            }
            observed.invocation = invocation;
            observed.generation += 1;
            #[cfg(target_os = "macos")]
            crate::watchers::pointer::ring_changed();
            true
        });
    }

    /// Repeated hover reports are ignored so one stationary pointer cannot flood
    /// the HID++ haptic queue.
    pub fn hover(
        &self,
        session_id: ActionRingSessionId,
        position: impl Into<ActionRingPosition>,
    ) -> Result<Option<ActionRingHover>, ActionRingCommandError> {
        let position = position.into();
        let mut state = self.state();
        self.expire_and_publish(&mut state);
        let session = state.active_session(session_id)?;
        if !session.holds_anything(position) {
            return Err(ActionRingCommandError::SlotEmpty);
        }
        if session.hovered == Some(position) {
            return Ok(None);
        }
        session.hovered = Some(position);
        let haptic_route = session.haptic_route.clone();
        self.hover_slider(session);
        self.publish(&state);
        Ok(Some(ActionRingHover { haptic_route }))
    }

    /// Releasing the held trigger now cancels rather than choosing the slot the
    /// pointer last passed over.
    pub fn unhover(&self, session_id: ActionRingSessionId) -> Result<(), ActionRingCommandError> {
        let mut state = self.state();
        self.expire_and_publish(&mut state);
        let session = state.active_session(session_id)?;
        session.hovered = None;
        self.hover_slider(session);
        self.publish(&state);
        Ok(())
    }

    /// Consume a session and return the snapshotted action at `position`, or `None`
    /// for a folder, which leaves the ring open to choose from it.
    pub fn activate(
        &self,
        session_id: ActionRingSessionId,
        position: impl Into<ActionRingPosition>,
    ) -> Result<Option<ActionRingActivation>, ActionRingCommandError> {
        let position = position.into();
        let mut state = self.state();
        self.expire_and_publish(&mut state);
        let session = state.active_session(session_id)?;
        if session.holds_folder(position) {
            return Ok(None);
        }
        if !session.holds_anything(position) {
            return Err(ActionRingCommandError::SlotEmpty);
        }
        let activation = state
            .active
            .take()
            .and_then(|session| session.activate(position));
        self.publish(&state);
        Ok(activation)
    }

    /// Only the first release after a ring opens counts.
    pub fn release(&self) -> ActionRingRelease {
        let mut state = self.state();
        self.expire_and_publish(&mut state);
        let Some(session) = state.active.as_mut().filter(|session| session.trigger_held) else {
            return ActionRingRelease::Kept;
        };
        session.trigger_held = false;
        let over_folder = session
            .hovered
            .is_some_and(|position| session.holds_folder(position));
        if over_folder || session.pressed_at.elapsed() < HOLD_TO_CHOOSE {
            return ActionRingRelease::Kept;
        }
        let Some(session) = state.active.take() else {
            return ActionRingRelease::Kept;
        };
        self.publish(&state);
        let session_id = session.invocation.session_id;
        match session
            .hovered
            .and_then(|position| session.activate(position))
        {
            Some(activation) => ActionRingRelease::Activated {
                session_id,
                activation,
            },
            None => ActionRingRelease::Cancelled { session_id },
        }
    }

    /// Cancel `session_id` if it is still active.
    pub fn cancel(&self, session_id: ActionRingSessionId) {
        let mut state = self.state();
        if state
            .active
            .as_ref()
            .is_some_and(|session| session.invocation.session_id == session_id)
        {
            state.active = None;
        }
        self.publish(&state);
    }

    fn expire_and_publish(&self, state: &mut State) {
        state.expire();
        // Publish expiration before an interaction can return an error.
        self.publish(state);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openlogi_core::binding::{ActionRingConfig, RingAction};

    fn spec() -> ActionRingSessionSpec {
        ActionRingSessionSpec {
            device_key: ConfigKey::legacy_model("mouse-a"),
            haptic_route: None,
            layout: ActionRingConfig::default().default,
            language: None,
            size: ActionRingSize::default(),
        }
    }

    /// The default ring with a folder on the right that holds New Tab at the top.
    fn folder_spec() -> ActionRingSessionSpec {
        let mut spec = spec();
        spec.layout.set_action(ActionRingSlot::Right, None);
        spec.layout.make_folder(ActionRingSlot::Right);
        spec.layout.set_action(
            ActionRingPosition {
                folder: Some(ActionRingSlot::Right),
                slot: ActionRingSlot::Top,
            },
            Some(RingAction::new(Action::NewTab).expect("a valid ring action")),
        );
        spec
    }

    const IN_FOLDER: ActionRingPosition = ActionRingPosition {
        folder: Some(ActionRingSlot::Right),
        slot: ActionRingSlot::Top,
    };

    fn run(
        manager: &ActionRingManager,
        session_id: ActionRingSessionId,
        position: impl Into<ActionRingPosition>,
    ) -> ActionRingActivation {
        manager
            .activate(session_id, position)
            .expect("the position must run its action")
            .expect("the position must not hold a folder")
    }

    #[test]
    fn a_folder_is_presented_with_its_contents_and_choosing_it_keeps_the_ring() {
        let manager = ActionRingManager::default();
        let ring = manager.begin(folder_spec());
        assert_eq!(ring.slots[&ActionRingSlot::Top].folder, None);
        let contents = ring.slots[&ActionRingSlot::Right]
            .folder
            .as_ref()
            .expect("the slot holds a folder");
        assert_eq!(contents.len(), 1);
        assert_eq!(contents[&ActionRingSlot::Top].label, "New Tab");

        assert!(
            manager
                .activate(ring.session_id, ActionRingSlot::Right)
                .is_ok_and(|activation| activation.is_none())
        );
        assert!(manager.is_showing());
        // The ring's own top slot cuts.
        let activation = run(&manager, ring.session_id, IN_FOLDER);
        assert_eq!(activation.action, Action::NewTab);
        assert!(!manager.is_showing());
    }

    #[test]
    fn a_position_outside_the_layout_keeps_the_ring() {
        let manager = ActionRingManager::default();
        let ring = manager.begin(folder_spec());
        for position in [
            ActionRingPosition {
                slot: ActionRingSlot::Left,
                ..IN_FOLDER
            },
            ActionRingPosition {
                folder: Some(ActionRingSlot::Top),
                ..IN_FOLDER
            },
        ] {
            assert_eq!(
                manager.hover(ring.session_id, position),
                Err(ActionRingCommandError::SlotEmpty)
            );
            assert!(matches!(
                manager.activate(ring.session_id, position),
                Err(ActionRingCommandError::SlotEmpty)
            ));
        }
        assert!(manager.is_showing());
    }

    #[tokio::test(start_paused = true)]
    async fn releasing_a_held_trigger_over_a_folder_waits_for_a_click() {
        let manager = ActionRingManager::default();
        let ring = manager.begin(folder_spec());
        manager
            .hover(ring.session_id, ActionRingSlot::Right)
            .expect("the open session must take a hover");
        tokio::time::advance(HOLD_TO_CHOOSE).await;
        assert!(matches!(manager.release(), ActionRingRelease::Kept));

        manager
            .hover(ring.session_id, IN_FOLDER)
            .expect("the folder must take a hover");
        assert!(matches!(manager.release(), ActionRingRelease::Kept));
        assert_eq!(
            run(&manager, ring.session_id, IN_FOLDER).action,
            Action::NewTab
        );
    }

    #[tokio::test(start_paused = true)]
    async fn releasing_a_held_trigger_over_an_item_of_a_folder_runs_it() {
        let manager = ActionRingManager::default();
        let ring = manager.begin(folder_spec());
        manager
            .hover(ring.session_id, IN_FOLDER)
            .expect("the folder must take a hover");
        tokio::time::advance(HOLD_TO_CHOOSE).await;
        let ActionRingRelease::Activated { activation, .. } = manager.release() else {
            panic!("the release must run the folder's action");
        };
        assert_eq!(activation.action, Action::NewTab);
    }

    #[tokio::test]
    async fn an_overlay_that_has_seen_nothing_gets_the_showing_ring() {
        let manager = ActionRingManager::default();
        let expected = manager.begin(spec());
        // Generation 0 is "seen nothing", so this answers at once — which is
        // also how an overlay restarted mid-ring picks up the live one.
        let observed = manager.observe(0).await;
        assert_eq!(observed.invocation, Some(expected));
    }

    #[test]
    fn invocation_contains_presentation_but_not_execution_payloads() {
        let manager = ActionRingManager::default();
        let mut spec = spec();
        spec.layout
            .set_icon(ActionRingSlot::Top, Some(ActionRingIcon::Keyboard));
        spec.language = Some("fr".to_string());
        spec.size = ActionRingSize::Large;
        let invocation = manager.begin(spec);
        assert_eq!(
            invocation.slots[&ActionRingSlot::Top],
            ActionRingPresentation {
                label: "Cut".to_string(),
                literal: false,
                icon: ActionRingIcon::Keyboard,
                folder: None,
            }
        );
        assert_eq!(invocation.language.as_deref(), Some("fr"));
        assert_eq!(invocation.size, ActionRingSize::Large);
    }

    #[tokio::test]
    async fn second_trigger_press_dismisses_and_third_reopens() {
        let manager = ActionRingManager::default();

        assert_eq!(manager.dismiss_active(), None);
        let opened = manager.begin(spec());
        let showing = manager.observe(0).await;
        assert_eq!(showing.invocation, Some(opened.clone()));

        assert_eq!(manager.dismiss_active(), Some(opened.session_id));
        let dismissed = manager.observe(showing.generation).await;
        assert_eq!(dismissed.invocation, None);

        assert_eq!(manager.dismiss_active(), None);
        let reopened = manager.begin(spec());
        assert!(!reopened.slots.is_empty());

        // A stale Cancel for the dismissed session must not kill the new one.
        manager.cancel(opened.session_id);
        assert_eq!(manager.dismiss_active(), Some(reopened.session_id));
    }

    #[test]
    fn custom_slot_labels_override_the_action_label() {
        let manager = ActionRingManager::default();
        let mut spec = spec();
        spec.layout
            .set_label(ActionRingSlot::Top, Some("Copy Invoice".to_string()));
        let invocation = manager.begin(spec);
        assert_eq!(invocation.slots[&ActionRingSlot::Top].label, "Copy Invoice");
        // Custom labels are literal so the overlay renders them verbatim even
        // when they collide with a localization key.
        assert!(invocation.slots[&ActionRingSlot::Top].literal);
    }

    #[test]
    fn activation_consumes_the_session() {
        let manager = ActionRingManager::default();
        let invocation = manager.begin(spec());
        let activation = run(&manager, invocation.session_id, ActionRingSlot::Top);
        assert_eq!(activation.device_key, ConfigKey::legacy_model("mouse-a"));
        assert_eq!(activation.action, Action::Cut);
        assert!(matches!(
            manager.activate(invocation.session_id, ActionRingSlot::Top),
            Err(ActionRingCommandError::SessionNotFound)
        ));
    }

    #[test]
    fn repeated_hover_is_deduplicated() {
        let manager = ActionRingManager::default();
        let invocation = manager.begin(spec());
        assert!(
            manager
                .hover(invocation.session_id, ActionRingSlot::Top)
                .is_ok_and(|hover| hover.is_some())
        );
        assert_eq!(
            manager.hover(invocation.session_id, ActionRingSlot::Top),
            Ok(None)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_click_on_the_trigger_leaves_the_ring_open() {
        let manager = ActionRingManager::default();
        let invocation = manager.begin(spec());
        manager
            .hover(invocation.session_id, ActionRingSlot::Right)
            .expect("the open session must take a hover");
        tokio::time::advance(HOLD_TO_CHOOSE.saturating_sub(Duration::from_millis(1))).await;

        assert!(matches!(manager.release(), ActionRingRelease::Kept));
        tokio::time::advance(HOLD_TO_CHOOSE).await;
        assert!(
            matches!(manager.release(), ActionRingRelease::Kept),
            "only the release of the press that opened the ring chooses"
        );
        assert!(manager.is_showing());
    }

    #[tokio::test(start_paused = true)]
    async fn releasing_a_held_trigger_runs_the_highlighted_slot() {
        let manager = ActionRingManager::default();
        let mut ring = manager.subscribe();
        let invocation = manager.begin(spec());
        ring.borrow_and_update();
        manager
            .hover(invocation.session_id, ActionRingSlot::Top)
            .expect("the open session must take a hover");
        manager
            .hover(invocation.session_id, ActionRingSlot::Right)
            .expect("the open session must take a hover");
        tokio::time::advance(HOLD_TO_CHOOSE).await;

        let ActionRingRelease::Activated {
            session_id,
            activation,
        } = manager.release()
        else {
            panic!("a held release over a slot must run it");
        };
        assert_eq!(session_id, invocation.session_id);
        assert_eq!(activation.action, Action::Paste, "the last slot hovered");
        assert_eq!(ring.borrow_and_update().invocation, None);
    }

    #[tokio::test(start_paused = true)]
    async fn releasing_a_held_trigger_over_no_slot_cancels() {
        let manager = ActionRingManager::default();
        let invocation = manager.begin(spec());
        manager
            .hover(invocation.session_id, ActionRingSlot::Top)
            .expect("the open session must take a hover");
        manager
            .unhover(invocation.session_id)
            .expect("the open session must take an unhover");
        tokio::time::advance(HOLD_TO_CHOOSE).await;

        assert!(matches!(
            manager.release(),
            ActionRingRelease::Cancelled { session_id } if session_id == invocation.session_id
        ));
        assert!(!manager.is_showing());
    }

    #[tokio::test]
    async fn cancellation_stops_the_ring_being_shown() {
        let manager = ActionRingManager::default();
        let invocation = manager.begin(spec());
        manager.cancel(invocation.session_id);
        assert_eq!(manager.observe(0).await.invocation, None);
    }

    #[test]
    fn is_showing_tracks_the_session_without_dismissing_it() {
        let manager = ActionRingManager::default();
        assert!(!manager.is_showing());
        let invocation = manager.begin(spec());
        assert!(manager.is_showing());
        assert!(manager.is_showing(), "asking must not dismiss the ring");
        manager.cancel(invocation.session_id);
        assert!(!manager.is_showing());
    }

    #[test]
    fn a_subscriber_hears_every_way_a_ring_closes() {
        let manager = ActionRingManager::default();
        let mut ring = manager.subscribe();
        let closes: [fn(&ActionRingManager, ActionRingSessionId); 3] = [
            |manager, session| assert_eq!(manager.dismiss_active(), Some(session)),
            |manager, session| {
                manager
                    .activate(session, ActionRingSlot::Top)
                    .expect("the open session must be activatable");
            },
            |manager, session| manager.cancel(session),
        ];
        for close in closes {
            let invocation = manager.begin(spec());
            assert!(ring.has_changed().unwrap(), "opening must notify");
            ring.borrow_and_update();
            close(&manager, invocation.session_id);
            assert!(ring.has_changed().unwrap(), "closing must notify");
            assert_eq!(ring.borrow_and_update().invocation, None);
        }
    }

    #[test]
    fn replacement_invalidates_the_previous_session() {
        let manager = ActionRingManager::default();
        let first = manager.begin(spec());
        let second = manager.begin(spec());
        assert!(matches!(
            manager.activate(first.session_id, ActionRingSlot::Top),
            Err(ActionRingCommandError::SessionNotFound)
        ));
        manager
            .activate(second.session_id, ActionRingSlot::Top)
            .expect("the replacement session must still be activatable");
    }

    #[test]
    fn a_session_outlives_the_window_it_serves() {
        assert!(
            SESSION_LIFETIME > DISPLAY_LIFETIME,
            "a click on a still-visible ring must still find its session"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn expired_hover_publishes_the_closed_session() {
        let manager = ActionRingManager::default();
        let mut ring = manager.subscribe();
        let invocation = manager.begin(spec());
        ring.borrow_and_update();
        tokio::time::advance(SESSION_LIFETIME + Duration::from_secs(1)).await;

        assert_eq!(
            manager.hover(invocation.session_id, ActionRingSlot::Top),
            Err(ActionRingCommandError::SessionNotFound)
        );
        assert!(ring.has_changed().unwrap(), "expiration must notify");
        assert_eq!(ring.borrow_and_update().invocation, None);
    }

    #[tokio::test(start_paused = true)]
    async fn expired_activation_publishes_the_closed_session() {
        let manager = ActionRingManager::default();
        let mut ring = manager.subscribe();
        let invocation = manager.begin(spec());
        ring.borrow_and_update();
        tokio::time::advance(SESSION_LIFETIME + Duration::from_secs(1)).await;

        assert!(matches!(
            manager.activate(invocation.session_id, ActionRingSlot::Top),
            Err(ActionRingCommandError::SessionNotFound)
        ));
        assert!(ring.has_changed().unwrap(), "expiration must notify");
        assert_eq!(ring.borrow_and_update().invocation, None);
    }
}
