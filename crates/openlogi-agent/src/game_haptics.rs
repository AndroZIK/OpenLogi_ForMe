//! Vibration in games: while a game is in front and a mouse should vibrate with
//! it, listens to the game's sound and plays its impacts on the mouse.

use std::sync::Arc;
use std::time::Duration;

use openlogi_agent_core::orchestrator::GameHapticsTarget;
use openlogi_core::app::ProcessId;
use openlogi_game_sound::Listener;
use tokio::sync::watch;
use tracing::{debug, info, warn};

use crate::server::HapticPlayer;

/// The window in front can already be another one when a target arrives, and the
/// target that follows it has not arrived yet.
const RETRY: Duration = Duration::from_millis(500);

/// Runs until the orchestrator is gone.
pub(crate) async fn run(
    mut targets: watch::Receiver<Arc<Option<GameHapticsTarget>>>,
    haptics: HapticPlayer,
) {
    let mut listening: Option<(GameHapticsTarget, Listener)> = None;
    loop {
        let wanted = targets.borrow_and_update().as_ref().clone();
        if listening.as_ref().map(|(target, _)| target) != wanted.as_ref() {
            // Dropped before the next one starts, so two never play together.
            drop(listening.take());
            haptics.set_game(wanted.as_ref().map(|target| target.route.clone()));
            listening = wanted
                .clone()
                .and_then(|target| listen(&target, &haptics).map(|listener| (target, listener)));
        }
        let waiting_for_window = wanted.is_some() && listening.is_none();
        tokio::select! {
            changed = targets.changed() => if changed.is_err() {
                haptics.set_game(None);
                return;
            },
            () = tokio::time::sleep(RETRY), if waiting_for_window => {}
        }
    }
}

fn listen(target: &GameHapticsTarget, haptics: &HapticPlayer) -> Option<Listener> {
    let process = game_process(target)?;
    let haptics = haptics.clone();
    match openlogi_game_sound::listen(process, target.sensitivity, move |impact| {
        haptics.play_impact(impact);
    }) {
        Ok(listener) => {
            info!(app = %target.app, %process, "vibrating with the sound of the game");
            Some(listener)
        }
        Err(error) => {
            warn!(%error, "cannot listen to the game");
            None
        }
    }
}

fn game_process(target: &GameHapticsTarget) -> Option<ProcessId> {
    let (app, process) = openlogi_hook::frontmost_application_process()?;
    if app.id != target.app {
        debug!(front = %app.id, wanted = %target.app, "the game is not in front yet");
        return None;
    }
    Some(process)
}
