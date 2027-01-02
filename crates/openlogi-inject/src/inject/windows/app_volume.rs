//! The volume of one program through Windows Core Audio, as in the system's
//! volume mixer.
//!
//! A program is looked for on every active output device, not only on the
//! default one: Windows lets a program play elsewhere, and a program that
//! followed a change of the default device keeps its volume this way.
#![expect(
    unsafe_code,
    reason = "Core Audio, windows and processes are Win32 APIs"
)]

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_OK};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{Interface as _, Result};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetForegroundWindow, GetWindowThreadProcessId,
};
use windows_sys::core::BOOL;

use super::super::AppVolume;
use super::super::app_volume::{Change, Program, Session, of_sessions};
use super::photoshop::process_executable;

/// Draws the frame around a Store app, which is a process of its own.
const STORE_APP_FRAME: &str = "applicationframehost.exe";

/// The program that was in front when the Actions Ring was last opened.
static RING_PROGRAM: Mutex<Option<Program>> = Mutex::new(None);

pub(in crate::inject) fn mark_ring_program() {
    *RING_PROGRAM.lock().unwrap_or_else(PoisonError::into_inner) = foreground_program();
}

/// `None` when the program makes no sound, or Windows does not let it be
/// changed.
pub(in crate::inject) fn step_ring_program(steps: i32) -> Option<AppVolume> {
    let program = RING_PROGRAM
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()?;
    change(&program, Change::Steps(steps))
}

/// The ring never comes to the front, so this is also its program.
pub(super) fn toggle_mute() {
    if let Some(program) = foreground_program() {
        change(&program, Change::ToggleMute);
    }
}

fn change(program: &Program, change: Change) -> Option<AppVolume> {
    let changed = in_apartment(|| change_program(program, change))
        .inspect_err(|error| tracing::warn!(%error, "could not reach the audio sessions"))
        .ok()
        .flatten();
    tracing::debug!(
        ?program,
        ?change,
        ?changed,
        "volume of the program in front"
    );
    changed
}

fn in_apartment<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    // SAFETY: a successful call is balanced below, on the same thread.
    let entered = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // A thread that is already in another kind of apartment can be used as it is.
    if entered.is_err() && entered != RPC_E_CHANGED_MODE {
        entered.ok()?;
    }
    let result = work();
    if entered.is_ok() {
        // SAFETY: balances the call above. `work` has dropped its interfaces,
        // since its result holds none.
        unsafe { CoUninitialize() };
    }
    result
}

fn change_program(program: &Program, change: Change) -> Result<Option<AppVolume>> {
    let sessions = sessions_of(program)?;
    let states: Vec<Session> = sessions.iter().map(|(_, state)| *state).collect();
    let Some(before) = of_sessions(&states) else {
        return Ok(None);
    };
    let after = before.after(change);
    if after == before {
        return Ok(Some(before));
    }
    let mut written = Ok(None);
    for (control, _) in &sessions {
        // One session may have just ended; the others still count.
        match write(control, after) {
            Ok(()) => written = Ok(Some(after)),
            Err(error) if matches!(written, Ok(None)) => written = Err(error),
            Err(_) => {}
        }
    }
    written
}

fn write(control: &ISimpleAudioVolume, volume: AppVolume) -> Result<()> {
    // SAFETY: the values are passed by value, and no event context is given.
    unsafe {
        control.SetMasterVolume(f32::from(volume.percent) / 100.0, std::ptr::null())?;
        control.SetMute(volume.muted, std::ptr::null())
    }
}

fn sessions_of(program: &Program) -> Result<Vec<(ISimpleAudioVolume, Session)>> {
    let parents = parents();
    let mut found = Vec::new();
    // SAFETY: the caller is in an apartment, and every interface is owned here.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for index in 0..devices.GetCount()? {
            // A device may be unplugged meanwhile, which leaves the others.
            let listed = devices
                .Item(index)
                .and_then(|device| device_sessions(&device));
            match listed {
                Ok(sessions) => found.extend(
                    sessions
                        .iter()
                        .filter_map(|session| read(session, program, &parents).ok().flatten()),
                ),
                Err(error) => tracing::debug!(%error, "an output device was skipped"),
            }
        }
    }
    Ok(found)
}

fn device_sessions(device: &IMMDevice) -> Result<Vec<IAudioSessionControl2>> {
    // SAFETY: every interface is owned here and used on the thread that got it.
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        (0..sessions.GetCount()?)
            .map(|index| sessions.GetSession(index)?.cast())
            .collect()
    }
}

/// `None` for a session that is not the program's or has ended.
fn read(
    session: &IAudioSessionControl2,
    program: &Program,
    parents: &HashMap<u32, u32>,
) -> Result<Option<(ISimpleAudioVolume, Session)>> {
    // SAFETY: the interfaces are live, and all results are returned by value.
    unsafe {
        let state = session.GetState()?;
        if state == AudioSessionStateExpired || session.IsSystemSoundsSession() == S_OK {
            return Ok(None);
        }
        let process = session.GetProcessId()?;
        let owner = Program {
            process,
            executable: process_executable(process),
        };
        if process == 0 || !program.plays_through(&owner, |process| parents.get(&process).copied())
        {
            return Ok(None);
        }
        let control: ISimpleAudioVolume = session.cast()?;
        let volume = AppVolume {
            percent: percent(control.GetMasterVolume()?),
            muted: control.GetMute()?.as_bool(),
        };
        let playing = state == AudioSessionStateActive;
        Ok(Some((control, Session { volume, playing })))
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=100 first"
)]
fn percent(level: f32) -> u8 {
    (level * 100.0).round().clamp(0.0, 100.0) as u8
}

fn foreground_program() -> Option<Program> {
    // SAFETY: takes no arguments.
    let window = unsafe { GetForegroundWindow() };
    let program = window_program(window)?;
    let is_frame = program
        .executable
        .as_ref()
        .is_some_and(|path| path.to_ascii_lowercase().ends_with(STORE_APP_FRAME));
    if is_frame {
        return Some(framed_program(window, program.process).unwrap_or(program));
    }
    Some(program)
}

fn window_program(window: HWND) -> Option<Program> {
    let process = window_process(window)?;
    Some(Program {
        process,
        executable: process_executable(process),
    })
}

fn window_process(window: HWND) -> Option<u32> {
    let mut process = 0;
    // SAFETY: a null or stale window leaves `process` at 0.
    unsafe { GetWindowThreadProcessId(window, &raw mut process) };
    (process != 0).then_some(process)
}

/// What [`find_framed`] looks for, and what it found.
struct Framed {
    frame: u32,
    window: HWND,
}

/// The Store app inside `frame`, whose window is a child of the frame's.
fn framed_program(window: HWND, frame: u32) -> Option<Program> {
    let mut framed = Framed {
        frame,
        window: std::ptr::null_mut(),
    };
    let search = (&raw mut framed).expose_provenance().cast_signed();
    // SAFETY: the call returns only after the last callback, so `framed`
    // outlives every use of the pointer.
    unsafe { EnumChildWindows(window, Some(find_framed), search) };
    window_program(framed.window)
}

/// Ends the enumeration at the first window of another process.
unsafe extern "system" fn find_framed(window: HWND, search: LPARAM) -> BOOL {
    let framed = std::ptr::with_exposed_provenance_mut::<Framed>(search.cast_unsigned());
    // SAFETY: `framed_program` passes a pointer to its own live value, which
    // nothing else uses during the enumeration.
    let framed = unsafe { &mut *framed };
    match window_process(window) {
        Some(process) if process != framed.frame => {
            framed.window = window;
            0
        }
        _ => 1,
    }
}

/// Every process and the one that started it. Empty when Windows does not tell,
/// which only leaves web views unmatched.
fn parents() -> HashMap<u32, u32> {
    let mut parents = HashMap::new();
    // SAFETY: takes no pointers.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return parents;
    }
    // SAFETY: the structure holds only integers, for which zero is valid.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or_default();
    // SAFETY: the snapshot is open, and `entry` is writable with its size set.
    let mut more = unsafe { Process32FirstW(snapshot, &raw mut entry) };
    while more != 0 {
        parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot, &raw mut entry) };
    }
    // SAFETY: closes the handle opened above, once.
    unsafe { CloseHandle(snapshot) };
    parents
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_without_sound_has_no_volume() {
        let program = Program {
            process: std::process::id(),
            executable: process_executable(std::process::id()),
        };
        assert!(program.executable.is_some());
        // A machine without an output device, as in CI, has no sessions either.
        let volume = in_apartment(|| change_program(&program, Change::Steps(0)));
        assert_eq!(volume.expect("the sessions can be listed"), None);
    }

    #[test]
    fn this_process_has_a_parent() {
        assert!(parents().contains_key(&std::process::id()));
    }

    #[test]
    fn a_level_is_shown_in_whole_percent() {
        assert_eq!(percent(0.0), 0);
        assert_eq!(percent(0.29), 29);
        assert_eq!(percent(1.0), 100);
    }
}
