//! Which device-wide haptic enables OpenLogi still owes back.
//!
//! Arming may turn a device's haptic engine on for a ring session or a game
//! ([`openlogi_hid::ensure_haptics_armed_on`]). That flag is device-wide, so
//! leaving it on would override a user who turned haptics off in another app.
//! This ledger decides when each enable is handed back; the worker in
//! [`super::HapticPlayer`] does the I/O.

use std::time::{Duration, Instant};

use openlogi_agent_core::action_ring::SESSION_LIFETIME;
use openlogi_hid::{DeviceRoute, HidppFeatureErrorKind, WriteError};
use openlogi_ipc::ActionRingSessionId;

/// A device that went away (asleep, switched to another host, out of range)
/// owes its restore until it answers again. An attempt with no channel to
/// the device sends nothing, and one through a receiver costs one short
/// exchange, so this pace stays cheap while the device is away and hands
/// the engine back soon after it returns.
pub(super) const RESTORE_RETRY: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Owed<R> {
    pub(super) route: DeviceRoute,
    /// What arming proved, for the restore to check the device against.
    pub(super) restore: R,
    /// The newest session that may still play on the engine.
    /// `None` when only a game has.
    session: Option<ActionRingSessionId>,
    /// When the restore is attempted without waiting any longer for a close.
    due: Instant,
}

/// At most one per device.
#[derive(Debug)]
pub(super) struct RestoreLedger<R> {
    owed: Vec<Owed<R>>,
    /// The device a game plays on. What it owes waits for the game to end.
    held: Option<DeviceRoute>,
}

impl<R> Default for RestoreLedger<R> {
    fn default() -> Self {
        Self {
            owed: Vec::new(),
            held: None,
        }
    }
}

impl<R> RestoreLedger<R> {
    /// `restore` is `Some` when arming the session turned the engine on.
    ///
    /// Only one session is open at a time, so every other device's session has
    /// ended, and its restore is due at `now`. This device's restore, if it already
    /// owes one, moves to the new session instead: the session plays on the engine
    /// that enable left on, and handing it back first would only turn it off and on
    /// again. A session that never reports its close is over [`SESSION_LIFETIME`]
    /// after `now`.
    pub(super) fn opened(
        &mut self,
        session: ActionRingSessionId,
        route: DeviceRoute,
        restore: Option<R>,
        now: Instant,
    ) {
        let ends = now + SESSION_LIFETIME;
        for owed in &mut self.owed {
            if owed.route != route {
                owed.due = owed.due.min(now);
            }
        }
        if let Some(owed) = self.owed.iter_mut().find(|owed| owed.route == route) {
            owed.session = Some(session);
            owed.due = ends;
            if let Some(restore) = restore {
                owed.restore = restore;
            }
        } else if let Some(restore) = restore {
            self.owed.push(Owed {
                route,
                restore,
                session: Some(session),
                due: ends,
            });
        }
    }

    /// A newer session's restore waits: a close that arrives late must not turn off
    /// the engine the next session plays on.
    pub(super) fn closed(&mut self, session: ActionRingSessionId, now: Instant) {
        for owed in &mut self.owed {
            if owed.session <= Some(session) {
                owed.due = owed.due.min(now);
            }
        }
    }

    /// A game plays on `route` until the next call; `None` ends it. `restore` is
    /// `Some` when arming that device turned the engine on.
    ///
    /// Ring sessions come and go meanwhile. One that is open when the game ends
    /// still keeps the engine until it closes.
    pub(super) fn hold(&mut self, route: Option<DeviceRoute>, restore: Option<R>, now: Instant) {
        if let Some(route) = &route
            && let Some(restore) = restore
        {
            if let Some(owed) = self.owed.iter_mut().find(|owed| owed.route == *route) {
                owed.restore = restore;
            } else {
                self.owed.push(Owed {
                    route: route.clone(),
                    restore,
                    session: None,
                    due: now,
                });
            }
        }
        self.held = route;
    }

    /// Leaving, or handing over to a replacement, ends every session and game.
    pub(super) fn leaving(&mut self, now: Instant) {
        self.held = None;
        for owed in &mut self.owed {
            owed.due = owed.due.min(now);
        }
    }

    pub(super) fn next_due(&self) -> Option<Instant> {
        self.owed
            .iter()
            .filter(|owed| self.held.as_ref() != Some(&owed.route))
            .map(|owed| owed.due)
            .min()
    }

    /// The restore is no longer owed unless the caller hands it back through
    /// [`Self::retry`].
    pub(super) fn take_due(&mut self, now: Instant) -> Option<Owed<R>> {
        let held = self.held.as_ref();
        let index = self
            .owed
            .iter()
            .position(|owed| owed.due <= now && held != Some(&owed.route))?;
        Some(self.owed.swap_remove(index))
    }

    /// The worker calls this right after the attempt, with no session opened in
    /// between, so the device owes nothing else. Should a session ever open in
    /// between, its own entry is the newer proof and this one is dropped.
    pub(super) fn retry(&mut self, mut owed: Owed<R>, now: Instant) {
        if self.owed.iter().any(|newer| newer.route == owed.route) {
            return;
        }
        owed.due = now + RESTORE_RETRY;
        self.owed.push(owed);
    }
}

/// A missing channel, a device that does not answer, a lost or late reply,
/// and a busy device all clear up on their own. Every other failure is the
/// device's answer — no haptic feature at that route any more, or a reply
/// that refuses the restore — and asking again would get the same answer.
pub(super) fn is_unreached(error: &WriteError) -> bool {
    matches!(
        error,
        WriteError::DeviceNotFound
            | WriteError::DeviceUnreachable { .. }
            | WriteError::RequestTimedOut { .. }
            | WriteError::Hid(_)
            | WriteError::Hidpp(_)
            | WriteError::HidppFeature {
                kind: HidppFeatureErrorKind::Busy,
                ..
            }
    )
}

#[cfg(test)]
mod tests {
    use openlogi_hid::HidppOperation;

    use super::*;

    fn mouse() -> DeviceRoute {
        DeviceRoute::Direct {
            vendor_id: 0x046d,
            product_id: 0xb042,
        }
    }

    fn other_mouse() -> DeviceRoute {
        DeviceRoute::Direct {
            vendor_id: 0x046d,
            product_id: 0xb034,
        }
    }

    fn due(ledger: &mut RestoreLedger<u8>, now: Instant) -> Vec<(DeviceRoute, u8)> {
        std::iter::from_fn(|| ledger.take_due(now))
            .map(|owed| (owed.route, owed.restore))
            .collect()
    }

    #[test]
    fn a_session_that_turned_the_engine_on_hands_it_back_when_it_closes() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        let closed = start + Duration::from_secs(2);
        assert_eq!(due(&mut ledger, closed), vec![], "still open");
        ledger.closed(ActionRingSessionId::new(1), closed);
        assert_eq!(due(&mut ledger, closed), vec![(mouse(), 7)]);
        assert_eq!(ledger.next_due(), None, "handed back once");
    }

    #[test]
    fn a_session_that_found_the_engine_on_owes_nothing() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::<u8>::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), None, start);
        assert_eq!(ledger.next_due(), None);
        ledger.closed(ActionRingSessionId::new(1), start);
        assert_eq!(due(&mut ledger, start + SESSION_LIFETIME), vec![]);
    }

    #[test]
    fn a_session_whose_close_never_arrives_is_handed_back_once_it_must_have_expired() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        assert_eq!(ledger.next_due(), Some(start + SESSION_LIFETIME));
        let just_before = start + SESSION_LIFETIME.saturating_sub(Duration::from_millis(1));
        assert_eq!(due(&mut ledger, just_before), vec![]);
        assert_eq!(
            due(&mut ledger, start + SESSION_LIFETIME),
            vec![(mouse(), 7)]
        );
    }

    #[test]
    fn a_late_close_does_not_turn_off_the_engine_a_newer_session_plays_on() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        // The next session on the same mouse finds the engine on: the enable
        // it plays on is still session 1's, so it carries the restore.
        let reopened = start + Duration::from_secs(1);
        ledger.opened(ActionRingSessionId::new(2), mouse(), None, reopened);
        ledger.closed(ActionRingSessionId::new(1), reopened);
        assert_eq!(due(&mut ledger, reopened), vec![]);
        assert_eq!(ledger.next_due(), Some(reopened + SESSION_LIFETIME));
        ledger.closed(ActionRingSessionId::new(2), reopened);
        assert_eq!(due(&mut ledger, reopened), vec![(mouse(), 7)]);
    }

    #[test]
    fn a_newer_arming_replaces_the_proof_it_supersedes() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        // Something cleared the flag between sessions; arming set it again.
        ledger.opened(ActionRingSessionId::new(2), mouse(), Some(8), start);
        ledger.closed(ActionRingSessionId::new(2), start);
        assert_eq!(due(&mut ledger, start), vec![(mouse(), 8)]);
    }

    #[test]
    fn a_session_on_another_device_ends_the_previous_one() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        let switched = start + Duration::from_secs(1);
        ledger.opened(
            ActionRingSessionId::new(2),
            other_mouse(),
            Some(9),
            switched,
        );
        assert_eq!(due(&mut ledger, switched), vec![(mouse(), 7)]);
        ledger.closed(ActionRingSessionId::new(2), switched);
        assert_eq!(due(&mut ledger, switched), vec![(other_mouse(), 9)]);
    }

    #[test]
    fn a_game_keeps_the_engine_on_over_ring_sessions_and_hands_it_back_once() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.hold(Some(mouse()), Some(7), start);
        assert_eq!(ledger.next_due(), None, "nothing wakes the worker");
        ledger.opened(ActionRingSessionId::new(1), mouse(), None, start);
        ledger.closed(ActionRingSessionId::new(1), start);
        let later = start + SESSION_LIFETIME;
        assert_eq!(due(&mut ledger, later), vec![]);
        ledger.hold(None, None, later);
        assert_eq!(due(&mut ledger, later), vec![(mouse(), 7)]);
        assert_eq!(ledger.next_due(), None);
    }

    #[test]
    fn a_game_that_began_under_an_open_ring_outlasts_it() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        ledger.hold(Some(mouse()), None, start);
        ledger.closed(ActionRingSessionId::new(1), start);
        assert_eq!(due(&mut ledger, start), vec![]);
        ledger.hold(None, None, start);
        assert_eq!(due(&mut ledger, start), vec![(mouse(), 7)]);
    }

    #[test]
    fn a_ring_still_open_when_the_game_ends_keeps_the_engine_until_it_closes() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.hold(Some(mouse()), Some(7), start);
        ledger.opened(ActionRingSessionId::new(1), mouse(), None, start);
        ledger.hold(None, None, start);
        assert_eq!(due(&mut ledger, start), vec![]);
        ledger.closed(ActionRingSessionId::new(1), start);
        assert_eq!(due(&mut ledger, start), vec![(mouse(), 7)]);
    }

    #[test]
    fn leaving_or_another_mouse_ends_a_game() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.hold(Some(mouse()), Some(7), start);
        ledger.hold(Some(other_mouse()), Some(9), start);
        assert_eq!(due(&mut ledger, start), vec![(mouse(), 7)]);
        ledger.leaving(start);
        assert_eq!(due(&mut ledger, start), vec![(other_mouse(), 9)]);
    }

    #[test]
    fn leaving_hands_back_an_open_session_and_a_pending_retry_at_once() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        assert_eq!(due(&mut ledger, start), vec![]);
        ledger.leaving(start);
        assert_eq!(due(&mut ledger, start), vec![(mouse(), 7)]);
        ledger.opened(ActionRingSessionId::new(2), mouse(), Some(8), start);
        ledger.closed(ActionRingSessionId::new(2), start);
        let owed = ledger.take_due(start).expect("due at the close");
        ledger.retry(owed, start);
        assert_eq!(due(&mut ledger, start), vec![]);
        ledger.leaving(start);
        assert_eq!(due(&mut ledger, start), vec![(mouse(), 8)]);
    }

    #[test]
    fn an_unreached_device_is_tried_again_later() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        ledger.closed(ActionRingSessionId::new(1), start);
        let owed = ledger.take_due(start).expect("due at the close");
        ledger.retry(owed, start);
        assert_eq!(ledger.next_due(), Some(start + RESTORE_RETRY));
        assert_eq!(
            due(
                &mut ledger,
                start + RESTORE_RETRY.saturating_sub(Duration::from_millis(1))
            ),
            vec![]
        );
        // A ring opened on another device is a fresh chance to try, so the
        // restore does not wait for the pace.
        let switched = start + Duration::from_secs(1);
        ledger.opened(ActionRingSessionId::new(2), other_mouse(), None, switched);
        assert_eq!(due(&mut ledger, switched), vec![(mouse(), 7)]);
    }

    #[test]
    fn an_unreached_device_that_opens_a_session_waits_for_that_session() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        ledger.closed(ActionRingSessionId::new(1), start);
        let owed = ledger.take_due(start).expect("due at the close");
        ledger.retry(owed, start);
        // The mouse is back and opens a ring: the engine stays on for it.
        let back = start + Duration::from_secs(30);
        ledger.opened(ActionRingSessionId::new(2), mouse(), None, back);
        assert_eq!(due(&mut ledger, back), vec![]);
        ledger.closed(ActionRingSessionId::new(2), back);
        assert_eq!(due(&mut ledger, back), vec![(mouse(), 7)]);
    }

    #[test]
    fn a_retry_never_duplicates_a_device_that_owes_a_newer_restore() {
        let start = Instant::now();
        let mut ledger = RestoreLedger::default();
        ledger.opened(ActionRingSessionId::new(1), mouse(), Some(7), start);
        ledger.closed(ActionRingSessionId::new(1), start);
        let stale = ledger.take_due(start).expect("due at the close");
        ledger.opened(ActionRingSessionId::new(2), mouse(), Some(8), start);
        ledger.retry(stale, start);
        ledger.closed(ActionRingSessionId::new(2), start);
        assert_eq!(due(&mut ledger, start), vec![(mouse(), 8)]);
        assert_eq!(ledger.next_due(), None);
    }

    #[test]
    fn only_failures_that_never_reached_the_device_are_tried_again() {
        let operation = HidppOperation::PlayHaptic;
        let feature_hex = 0x19b0;
        for unreached in [
            WriteError::DeviceNotFound,
            WriteError::DeviceUnreachable { index: 1 },
            WriteError::RequestTimedOut { operation },
            WriteError::Hid("closed".to_owned()),
            WriteError::Hidpp("channel".to_owned()),
            WriteError::HidppFeature {
                operation,
                feature_hex,
                kind: HidppFeatureErrorKind::Busy,
            },
        ] {
            assert!(is_unreached(&unreached), "{unreached:?} is retried");
        }
        for answered in [
            WriteError::FeatureUnsupported { feature_hex },
            WriteError::UnsupportedResponse {
                operation,
                feature_hex,
            },
            WriteError::HidppFeature {
                operation,
                feature_hex,
                kind: HidppFeatureErrorKind::InvalidArgument,
            },
        ] {
            assert!(
                !is_unreached(&answered),
                "{answered:?} is the device's answer"
            );
        }
    }
}
