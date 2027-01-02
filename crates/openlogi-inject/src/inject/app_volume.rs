//! The volume of one program: which audio sessions are its own, and how the
//! wheel and a click change them.
//!
//! What the system calls a session is one stream of sound of one process, on
//! one output device. A program may have several, and a browser plays all its
//! sound from a process that has no window.

use std::cmp::Reverse;

use super::AppVolume;

/// How much one wheel step changes, as the volume keys of Windows do.
const STEP_PERCENT: i32 = 2;

/// Runs web content for other programs, from a folder that is not theirs.
const WEB_VIEW: &str = "msedgewebview2.exe";

/// More parents than any real process has. A reused process id can close a
/// circle.
const MAX_ANCESTORS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Program {
    pub(super) process: u32,
    /// `None` when Windows does not tell, as for some protected games.
    pub(super) executable: Option<String>,
}

impl Program {
    /// Whether the sound of `other` is this program's.
    ///
    /// Being a child process is not enough in general: a game is a child of its
    /// launcher, and nearly everything is one of the desktop.
    pub(super) fn plays_through(&self, other: &Self, parent: impl Fn(u32) -> Option<u32>) -> bool {
        if self.process == other.process {
            return true;
        }
        let Some(executable) = &other.executable else {
            return false;
        };
        if self
            .executable
            .as_ref()
            .is_some_and(|own| own.eq_ignore_ascii_case(executable))
        {
            return true;
        }
        file_name(executable).eq_ignore_ascii_case(WEB_VIEW)
            && std::iter::successors(parent(other.process), |process| parent(*process))
                .take(MAX_ANCESTORS)
                .any(|process| process == self.process)
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// One audio session as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Session {
    pub(super) volume: AppVolume,
    pub(super) playing: bool,
}

/// The volume of a program with these sessions: that of the loudest one that is
/// playing, or of the loudest one if all are silent. `None` without a session.
pub(super) fn of_sessions(sessions: &[Session]) -> Option<AppVolume> {
    sessions
        .iter()
        .max_by_key(|session| {
            (
                session.playing,
                Reverse(session.volume.muted),
                session.volume.percent,
            )
        })
        .map(|session| session.volume)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    /// Wheel steps, louder when positive.
    Steps(i32),
    ToggleMute,
}

impl AppVolume {
    pub(super) fn after(self, change: Change) -> Self {
        match change {
            Change::ToggleMute => Self {
                muted: !self.muted,
                ..self
            },
            // Turning down what is already silent would only show later, when
            // the sound comes back quieter than it was left.
            Change::Steps(steps) if self.muted && steps <= 0 => self,
            Change::Steps(steps) => {
                let percent = i32::from(self.percent)
                    .saturating_add(steps.saturating_mul(STEP_PERCENT))
                    .clamp(0, 100);
                Self {
                    percent: u8::try_from(percent).unwrap_or(self.percent),
                    muted: false,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BROWSER: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";

    fn program(process: u32, executable: &str) -> Program {
        Program {
            process,
            executable: Some(executable.to_owned()),
        }
    }

    fn volume(percent: u8) -> AppVolume {
        AppVolume {
            percent,
            muted: false,
        }
    }

    fn muted(percent: u8) -> AppVolume {
        AppVolume {
            percent,
            muted: true,
        }
    }

    #[test]
    fn a_browser_plays_through_its_windowless_process() {
        let browser = program(10, BROWSER);
        assert!(browser.plays_through(&program(11, &BROWSER.to_lowercase()), |_| None));
        assert!(!browser.plays_through(&program(12, r"D:\Games\cs2.exe"), |_| Some(10)));
    }

    #[test]
    fn a_game_is_not_its_launcher() {
        let launcher = program(20, r"C:\Steam\steam.exe");
        let game = program(21, r"C:\Steam\steamapps\common\cs2\cs2.exe");
        assert!(!launcher.plays_through(&game, |_| Some(20)));
        assert!(!game.plays_through(&launcher, |_| None));
    }

    #[test]
    fn a_web_view_plays_for_the_program_that_started_it() {
        let teams = program(30, r"C:\Apps\ms-teams.exe");
        let view = program(32, r"C:\Edge\msedgewebview2.exe");
        let parent = |process| match process {
            32 => Some(31),
            31 => Some(30),
            _ => None,
        };
        assert!(teams.plays_through(&view, parent));
        assert!(!program(40, r"C:\Apps\other.exe").plays_through(&view, parent));
        assert!(
            !teams.plays_through(&view, |process| Some(process ^ 1)),
            "parents that go in a circle end the search"
        );
    }

    #[test]
    fn a_program_that_hides_its_path_is_known_by_its_process() {
        let hidden = |process| Program {
            process,
            executable: None,
        };
        assert!(hidden(50).plays_through(&hidden(50), |_| None));
        assert!(!hidden(50).plays_through(&hidden(51), |_| None));
    }

    #[test]
    fn the_session_that_is_heard_gives_the_volume() {
        let session = |volume, playing| Session { volume, playing };
        assert_eq!(of_sessions(&[]), None);
        assert_eq!(
            of_sessions(&[session(volume(100), false), session(volume(40), true)]),
            Some(volume(40))
        );
        assert_eq!(
            of_sessions(&[session(muted(90), true), session(volume(30), true)]),
            Some(volume(30))
        );
        assert_eq!(
            of_sessions(&[session(volume(20), false), session(volume(60), false)]),
            Some(volume(60))
        );
    }

    #[test]
    fn steps_stay_within_the_scale() {
        assert_eq!(volume(50).after(Change::Steps(3)), volume(56));
        assert_eq!(volume(50).after(Change::Steps(-3)), volume(44));
        assert_eq!(volume(99).after(Change::Steps(i32::MAX)), volume(100));
        assert_eq!(volume(1).after(Change::Steps(i32::MIN)), volume(0));
    }

    #[test]
    fn turning_up_brings_a_muted_program_back() {
        assert_eq!(volume(50).after(Change::ToggleMute), muted(50));
        assert_eq!(muted(50).after(Change::ToggleMute), volume(50));
        assert_eq!(muted(50).after(Change::Steps(1)), volume(52));
        assert_eq!(muted(50).after(Change::Steps(-5)), muted(50));
    }
}
