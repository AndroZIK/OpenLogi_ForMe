//! Listens to the sound one program plays and reports its sudden loud moments,
//! such as shots and explosions, so a mouse can play them as vibration.
//!
//! | Platform | Implementation |
//! |----------|----------------|
//! | Windows  | WASAPI process loopback: the audio service copies what the program plays |
//! | macOS, Linux, others | none yet: [`SUPPORTED`] is `false` and [`listen`] fails |
//!
//! Nothing here opens, reads or changes the program itself, and no sound is
//! kept: each block is measured and dropped.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::Duration;

use openlogi_core::app::ProcessId;
use openlogi_core::config::GameHaptics;
use tracing::{debug, warn};

mod impact;
pub use impact::Impact;
use impact::ImpactDetector;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;

#[cfg(not(target_os = "windows"))]
mod unsupported;
#[cfg(not(target_os = "windows"))]
use unsupported as platform;

/// Whether this platform can listen to one program.
pub const SUPPORTED: bool = platform::SUPPORTED;

/// The audio service can restart, or refuse while a device is being changed.
const RETRY: Duration = Duration::from_secs(5);

/// Why a program could not be listened to.
#[derive(Debug, thiserror::Error)]
pub enum GameSoundError {
    /// This platform has no implementation.
    #[error("listening to a program is not supported on this platform")]
    Unsupported,
    /// The worker thread could not start.
    #[error("could not start the listening thread: {0}")]
    Thread(#[from] std::io::Error),
    /// The audio service did not answer.
    #[cfg(target_os = "windows")]
    #[error("the Windows audio service did not answer")]
    NoAnswer,
    /// The audio service refused a call.
    #[cfg(target_os = "windows")]
    #[error("the Windows audio service failed: {0}")]
    Windows(#[from] ::windows::core::Error),
}

/// Listening goes on until this value is dropped.
#[derive(Debug)]
pub struct Listener {
    /// Dropping it is the signal to stop.
    _stop: mpsc::Sender<()>,
}

/// Seen by the worker thread as a closed channel.
struct Stop(Receiver<()>);

impl Stop {
    fn requested(&self) -> bool {
        matches!(self.0.try_recv(), Err(TryRecvError::Disconnected))
    }

    /// Whether listening should stop rather than go on after `pause`.
    fn requested_within(&self, pause: Duration) -> bool {
        matches!(
            self.0.recv_timeout(pause),
            Err(RecvTimeoutError::Disconnected)
        )
    }
}

/// Report the impacts in what `process` and the processes it started play.
///
/// `on_impact` runs on the listening thread and must return quickly. A failure
/// of the audio service is logged, and listening starts again on its own.
pub fn listen(
    process: ProcessId,
    sensitivity: GameHaptics,
    mut on_impact: impl FnMut(Impact) + Send + 'static,
) -> Result<Listener, GameSoundError> {
    if !SUPPORTED {
        return Err(GameSoundError::Unsupported);
    }
    let (stop, stopped) = mpsc::channel();
    let stopped = Stop(stopped);
    thread::Builder::new()
        .name("openlogi-game-sound".into())
        .spawn(move || {
            let mut warned = false;
            loop {
                let mut detector = ImpactDetector::new(sensitivity);
                let ended = platform::capture(process, &stopped, |samples| {
                    detector.push(samples, &mut on_impact);
                });
                match ended {
                    Ok(()) => break,
                    Err(error) if warned => debug!(%error, %process, "still cannot listen"),
                    Err(error) => {
                        warn!(%error, %process, "cannot listen to the game; trying again");
                        warned = true;
                    }
                }
                if stopped.requested_within(RETRY) {
                    break;
                }
            }
            debug!(%process, "stopped listening to the game");
        })?;
    Ok(Listener { _stop: stop })
}
