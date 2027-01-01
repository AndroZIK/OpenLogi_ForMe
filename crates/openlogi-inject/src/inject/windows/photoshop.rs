//! Photoshop's active tool, read through its COM automation interface.
//!
//! The running Photoshop is only looked up, never started, and never held
//! between two questions, which could keep it from closing.
#![expect(
    unsafe_code,
    reason = "COM automation and process queries are Win32 APIs"
)]

use std::sync::LazyLock;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use openlogi_core::binding::ValueStep;
use windows::Win32::System::Com::{
    CLSIDFromProgID, COINIT_MULTITHREADED, CoInitializeEx, DISPATCH_PROPERTYGET, DISPPARAMS,
    GetRunningObjectTable, IDispatch,
};
use windows::Win32::System::Ole::GetActiveObject;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, GUID, HSTRING, Interface as _, PCWSTR, w};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::super::photoshop::{Steps, ToolReader};
use super::press_combo;

/// A step that waited longer, behind a Photoshop that did not answer, would
/// arrive after the hand has stopped.
const STEP_LIFETIME: Duration = Duration::from_millis(400);

const LOCALE_USER_DEFAULT: u32 = 0x0400;

static STEPS: LazyLock<Option<Sender<(ValueStep, Instant)>>> = LazyLock::new(|| {
    start()
        .inspect_err(|error| tracing::warn!(%error, "could not start the Photoshop wheel thread"))
        .ok()
});

/// `false` when nothing will handle the step. Does not block the caller, which
/// delivers the mouse's other input too.
pub(super) fn queue(step: ValueStep) -> bool {
    STEPS
        .as_ref()
        .is_some_and(|steps| steps.send((step, Instant::now())).is_ok())
}

fn start() -> std::io::Result<Sender<(ValueStep, Instant)>> {
    let mut entered = false;
    let tools = ToolReader::spawn(move || {
        if !entered {
            // SAFETY: the thread belongs to the reader and lives as long as the
            // process, so its apartment is never left.
            let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if let Err(error) = result.ok() {
                tracing::warn!(%error, "no COM apartment to ask Photoshop from");
                return None;
            }
            entered = true;
        }
        let tool = active_tool();
        tracing::debug!(?tool, "Photoshop's active tool");
        tool
    })?;
    let (sender, queued) = channel();
    std::thread::Builder::new()
        .name("photoshop-wheel".into())
        .spawn(move || run(Steps::new(tools), &queued))?;
    Ok(sender)
}

fn run(mut steps: Steps, queued: &Receiver<(ValueStep, Instant)>) {
    while let Ok((step, at)) = queued.recv() {
        if at.elapsed() > STEP_LIFETIME {
            continue;
        }
        let chord = steps.chord(step);
        // Another app may have come to the front during the question.
        if let Some(chord) = chord.filter(|_| is_foreground()) {
            press_combo(&chord);
        }
    }
}

pub(super) fn is_foreground() -> bool {
    foreground_executable().is_some_and(|path| {
        path.rsplit('\\')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("photoshop.exe"))
    })
}

fn foreground_executable() -> Option<String> {
    let mut process_id = 0;
    // SAFETY: GetForegroundWindow takes no arguments, and a null or stale window
    // leaves `process_id` at 0.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &raw mut process_id) };
    if process_id == 0 {
        return None;
    }
    // SAFETY: opening a process by id touches no caller memory.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    if process.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let mut length = u32::try_from(path.len()).ok()?;
    // SAFETY: the buffer holds `length` characters, and the handle is open.
    let read =
        unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &raw mut length) };
    // SAFETY: closes the handle opened above, once.
    unsafe { CloseHandle(process) };
    if read == 0 {
        return None;
    }
    path.get(..usize::try_from(length).ok()?)
        .map(String::from_utf16_lossy)
}

fn active_tool() -> Option<String> {
    registered_instance()
        .and_then(|photoshop| text_property(&photoshop, "CurrentTool"))
        .or_else(|| {
            running_instance().and_then(|photoshop| text_property(&photoshop, "CurrentTool"))
        })
}

fn registered_instance() -> Option<IDispatch> {
    let mut object = None;
    // SAFETY: the class id outlives the call, and `object` is writable.
    unsafe {
        let class = CLSIDFromProgID(w!("Photoshop.Application")).ok()?;
        GetActiveObject(&raw const class, None, &raw mut object).ok()?;
    }
    object?.cast().ok()
}

/// Photoshop 28 was reported to run under another class than the registered one
/// (Adobe is investigating), so its object is searched for by name.
fn running_instance() -> Option<IDispatch> {
    // SAFETY: every interface is owned here and used on the thread that got it.
    unsafe {
        let table = GetRunningObjectTable(0).ok()?;
        let objects = table.EnumRunning().ok()?;
        loop {
            let mut moniker = [None];
            if objects.Next(&mut moniker, None).is_err() {
                return None;
            }
            let [Some(moniker)] = moniker else {
                return None;
            };
            let photoshop = table
                .GetObject(&moniker)
                .and_then(|object| object.cast::<IDispatch>())
                .ok()
                .filter(|object| {
                    text_property(object, "Name")
                        .is_some_and(|name| name.starts_with("Adobe Photoshop"))
                });
            if photoshop.is_some() {
                return photoshop;
            }
        }
    }
}

fn text_property(object: &IDispatch, name: &str) -> Option<String> {
    let name = HSTRING::from(name);
    let names = PCWSTR(name.as_ptr());
    let mut id = 0;
    let arguments = DISPPARAMS::default();
    let mut value = VARIANT::default();
    // SAFETY: the name, the empty argument list and the two results outlive the
    // calls that use them.
    unsafe {
        object
            .GetIDsOfNames(
                &GUID::zeroed(),
                &raw const names,
                1,
                LOCALE_USER_DEFAULT,
                &raw mut id,
            )
            .ok()?;
        object
            .Invoke(
                id,
                &GUID::zeroed(),
                LOCALE_USER_DEFAULT,
                DISPATCH_PROPERTYGET,
                &raw const arguments,
                Some(&raw mut value),
                None,
                None,
            )
            .ok()?;
    }
    BSTR::try_from(&value).ok().map(|text| text.to_string())
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoUninitialize};

    use super::*;

    /// Windows Script Host stands in for Photoshop: both answer to
    /// `IDispatch`, and it ships with Windows.
    #[test]
    fn a_text_property_is_read_by_name_and_no_photoshop_is_found_here() {
        // SAFETY: this test's thread enters and leaves its own apartment, and
        // every interface is dropped in between.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .expect("an apartment");
            {
                let class = CLSIDFromProgID(w!("WScript.Shell")).expect("the script host");
                let shell: IDispatch =
                    CoCreateInstance(&raw const class, None, CLSCTX_ALL).expect("a shell");
                let directory = text_property(&shell, "CurrentDirectory").expect("a directory");
                assert!(std::path::Path::new(&directory).is_dir(), "{directory}");
                assert_eq!(text_property(&shell, "CurrentTool"), None);
            }
            assert_eq!(active_tool(), None);
            CoUninitialize();
        }
    }
}
