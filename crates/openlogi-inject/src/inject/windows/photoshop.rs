//! Photoshop's active tool, read through its COM automation interface.
//!
//! The running Photoshop is only looked up, never started, and never held
//! between two questions, which could keep it from closing.
#![expect(
    unsafe_code,
    reason = "COM automation and process queries are Win32 APIs"
)]

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use openlogi_core::binding::ValueStep;
use windows::Win32::System::Com::{
    CLSIDFromProgID, COINIT_MULTITHREADED, CoInitializeEx, DISPATCH_FLAGS, DISPATCH_METHOD,
    DISPATCH_PROPERTYGET, DISPPARAMS, GetRunningObjectTable, IDispatch,
};
use windows::Win32::System::Ole::GetActiveObject;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Error, GUID, HSTRING, Interface as _, PCWSTR, Result};
use windows_sys::Win32::Foundation::{
    CloseHandle, RPC_E_CALL_REJECTED, RPC_E_SERVERCALL_REJECTED, RPC_E_SERVERCALL_RETRYLATER,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::super::photoshop::{BrushWatch, Steps, ToolAnswer, ToolReader};
use super::super::photoshop_slider::SliderMemo;
use super::super::question::Question;
use super::super::step_target::TargetReader;
use super::super::{SliderTurn, StepTarget};
use super::{async_key_down, press_combo};

/// A step that waited longer, behind a Photoshop that did not answer, would
/// arrive after the hand has stopped.
const STEP_LIFETIME: Duration = Duration::from_millis(400);

/// How often the tool is looked up while the wheel rests and Photoshop is in
/// front.
const WATCH_INTERVAL: Duration = Duration::from_millis(500);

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

pub(super) static BRUSH: LazyLock<BrushReader> =
    LazyLock::new(|| BrushReader::spawn("photoshop-brush", active_tool, BrushWatch::photoshop()));

/// Tells whether an app's active tool has a brush size.
pub(super) struct BrushReader(Option<Mutex<TargetReader>>);

impl BrushReader {
    /// `active_tool` is asked on a thread of its own, inside a COM apartment.
    pub(super) fn spawn(
        thread: &str,
        active_tool: fn() -> ToolAnswer,
        mut watch: BrushWatch,
    ) -> Self {
        Self(
            Question::spawn(thread, move || {
                let mut ask = tool_question(active_tool);
                move || watch.has_brush(&ask(), Instant::now())
            })
            .inspect_err(|error| tracing::warn!(%error, thread, "could not start a brush thread"))
            .ok()
            .map(|question| Mutex::new(TargetReader::new(question))),
        )
    }

    /// Does not block: the answer may still be on its way.
    pub(super) fn target(&self) -> StepTarget {
        self.read(TargetReader::read)
    }

    /// Waits a moment for the answer.
    pub(super) fn target_now(&self) -> StepTarget {
        self.read(TargetReader::read_now)
    }

    fn read(&self, read: impl FnOnce(&mut TargetReader) -> StepTarget) -> StepTarget {
        self.0.as_ref().map_or(StepTarget::Absent, |reader| {
            read(&mut reader.lock().unwrap_or_else(PoisonError::into_inner))
        })
    }
}

/// For a thread that does nothing but talk to an app for as long as the process
/// lives, and so never leaves the apartment.
pub(super) fn enter_apartment() -> Result<()> {
    // SAFETY: initializes COM for the calling thread only.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()
}

/// Runs the slider script in Photoshop.
pub(in super::super) struct SliderConnection {
    apartment: bool,
    memo: SliderMemo,
}

impl SliderConnection {
    pub(in super::super) fn new() -> Self {
        Self {
            apartment: enter_apartment()
                .inspect_err(
                    |error| tracing::warn!(%error, "no COM apartment to turn a slider from"),
                )
                .is_ok(),
            memo: SliderMemo::default(),
        }
    }

    pub(in super::super) fn turn(&mut self, turn: SliderTurn) -> Option<i32> {
        if !self.apartment {
            return None;
        }
        let photoshop = registered_instance("Photoshop.Application")
            .or_else(|_| named_instance().ok_or_else(Error::empty))
            .inspect_err(|error| tracing::warn!(%error, "no Photoshop to turn a slider of"))
            .ok()?;
        let answer = run_script(&photoshop, &self.memo.script(turn))
            .inspect_err(|error| tracing::warn!(%error, ?turn, "Photoshop did not run the script"))
            .ok()?;
        self.memo
            .answer(&answer)
            .inspect_err(|error| tracing::warn!(%error, ?turn, "the slider changed nothing"))
            .ok()
    }
}

/// Call it on the thread that asks, whose COM apartment it enters.
fn tool_question(active_tool: fn() -> ToolAnswer) -> impl FnMut() -> ToolAnswer {
    let apartment = enter_apartment()
        .inspect_err(|error| tracing::warn!(%error, "no COM apartment to ask for a tool from"))
        .is_ok();
    let mut last = None;
    move || {
        let tool = if apartment {
            active_tool()
        } else {
            ToolAnswer::Unavailable
        };
        if last.as_ref() != Some(&tool) {
            tracing::debug!(?tool, "the active tool of the app in front");
            last = Some(tool.clone());
        }
        tool
    }
}

fn start() -> std::io::Result<Sender<(ValueStep, Instant)>> {
    let question = Question::spawn("photoshop-tool", || tool_question(active_tool))?;
    let (sender, queued) = channel();
    std::thread::Builder::new()
        .name("photoshop-wheel".into())
        .spawn(move || run(Steps::new(ToolReader::new(question)), &queued))?;
    Ok(sender)
}

fn run(mut steps: Steps, queued: &Receiver<(ValueStep, Instant)>) {
    loop {
        let (step, at) = match queued.recv_timeout(WATCH_INTERVAL) {
            Ok(step) => step,
            Err(RecvTimeoutError::Timeout) => {
                // Not in the middle of a brush stroke or a drag.
                if is_foreground() && !async_key_down(VK_LBUTTON) {
                    steps.watch();
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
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
    foreground_is("photoshop.exe")
}

/// Whether the app in front runs the executable `file`.
pub(super) fn foreground_is(file: &str) -> bool {
    foreground_executable().is_some_and(|path| {
        path.rsplit('\\')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(file))
    })
}

fn foreground_executable() -> Option<String> {
    let mut process_id = 0;
    // SAFETY: GetForegroundWindow takes no arguments, and a null or stale window
    // leaves `process_id` at 0.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &raw mut process_id) };
    process_executable(process_id)
}

/// `None` for a process that is gone or does not let itself be asked.
pub(super) fn process_executable(process_id: u32) -> Option<String> {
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

fn active_tool() -> ToolAnswer {
    match registered_instance("Photoshop.Application")
        .and_then(|photoshop| current_tool(&photoshop))
    {
        Ok(tool) => ToolAnswer::Tool(tool),
        Err(error) if is_refusal(&error) => ToolAnswer::Refused,
        Err(_) => running_instance_tool(),
    }
}

fn current_tool(photoshop: &IDispatch) -> Result<String> {
    text_property(photoshop, "CurrentTool")
}

/// Photoshop answers this way to every question while text is being edited.
pub(super) fn is_refusal(error: &Error) -> bool {
    [
        RPC_E_CALL_REJECTED,
        RPC_E_SERVERCALL_REJECTED,
        RPC_E_SERVERCALL_RETRYLATER,
    ]
    .contains(&error.code().0)
}

/// The running instance of the program registered under `class`.
pub(super) fn registered_instance(class: &str) -> Result<IDispatch> {
    let mut object = None;
    let class = HSTRING::from(class);
    // SAFETY: the class name and id outlive the calls, and `object` is writable.
    unsafe {
        let class = CLSIDFromProgID(PCWSTR(class.as_ptr()))?;
        GetActiveObject(&raw const class, None, &raw mut object)?;
    }
    object.ok_or_else(Error::empty)?.cast()
}

/// Photoshop 28 was reported to run under another class than the registered one
/// (Adobe is investigating), so its object is searched for by name.
fn running_instance_tool() -> ToolAnswer {
    // One that refuses cannot give its name either. Photoshop is in front when
    // this is asked, so if it is not among the others, it is taken for it.
    let mut refused = false;
    for object in running_objects().unwrap_or_default() {
        let tool = text_property(&object, "Name").and_then(|name| {
            name.starts_with("Adobe Photoshop")
                .then(|| current_tool(&object))
                .transpose()
        });
        match tool {
            Ok(Some(tool)) => return ToolAnswer::Tool(tool),
            Ok(None) => {}
            Err(error) => refused |= is_refusal(&error),
        }
    }
    if refused {
        ToolAnswer::Refused
    } else {
        ToolAnswer::Unavailable
    }
}

/// The running Photoshop among all registered objects, by its name.
fn named_instance() -> Option<IDispatch> {
    running_objects()
        .unwrap_or_default()
        .into_iter()
        .find(|object| {
            text_property(object, "Name").is_ok_and(|name| name.starts_with("Adobe Photoshop"))
        })
}

fn running_objects() -> Result<Vec<IDispatch>> {
    let mut running = Vec::new();
    // SAFETY: every interface is owned here and used on the thread that got it.
    unsafe {
        let table = GetRunningObjectTable(0)?;
        let monikers = table.EnumRunning()?;
        loop {
            let mut moniker = [None];
            if monikers.Next(&mut moniker, None).is_err() {
                break;
            }
            let [Some(moniker)] = moniker else {
                break;
            };
            running.extend(
                table
                    .GetObject(&moniker)
                    .and_then(|object| object.cast::<IDispatch>()),
            );
        }
    }
    Ok(running)
}

fn text_property(object: &IDispatch, name: &str) -> Result<String> {
    invoke_for_text(object, name, DISPATCH_PROPERTYGET, &mut [])
}

/// Calls the method `name` with one text argument.
pub(super) fn text_method(object: &IDispatch, name: &str, argument: &str) -> Result<String> {
    let mut arguments = [VARIANT::from(BSTR::from(argument))];
    invoke_for_text(object, name, DISPATCH_METHOD, &mut arguments)
}

/// Photoshop has to be told that this is a method: it answers a request that
/// leaves it open, or reads the name as a property, without running the script.
fn run_script(photoshop: &IDispatch, script: &str) -> Result<String> {
    text_method(photoshop, "DoJavaScript", script)
}

fn invoke_for_text(
    object: &IDispatch,
    name: &str,
    kind: DISPATCH_FLAGS,
    arguments: &mut [VARIANT],
) -> Result<String> {
    let name = HSTRING::from(name);
    let names = PCWSTR(name.as_ptr());
    let mut id = 0;
    let arguments = DISPPARAMS {
        rgvarg: arguments.as_mut_ptr(),
        cArgs: u32::try_from(arguments.len())?,
        ..DISPPARAMS::default()
    };
    let mut value = VARIANT::default();
    // SAFETY: the name, the arguments, of which there are `cArgs`, and the two
    // results outlive the calls that use them.
    unsafe {
        object.GetIDsOfNames(
            &GUID::zeroed(),
            &raw const names,
            1,
            LOCALE_USER_DEFAULT,
            &raw mut id,
        )?;
        object.Invoke(
            id,
            &GUID::zeroed(),
            LOCALE_USER_DEFAULT,
            kind,
            &raw const arguments,
            Some(&raw mut value),
            None,
            None,
        )?;
    }
    BSTR::try_from(&value).map(|text| text.to_string())
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoUninitialize};
    use windows::core::w;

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
                let system =
                    text_method(&shell, "ExpandEnvironmentStrings", "%OS%").expect("expands");
                assert_eq!(system, "Windows_NT");
                let missing = text_property(&shell, "CurrentTool").expect_err("no such property");
                assert!(!is_refusal(&missing), "{missing}");
            }
            assert_eq!(active_tool(), ToolAnswer::Unavailable);
            assert!(named_instance().is_none(), "no Photoshop runs here");
            CoUninitialize();
        }
    }

    /// Windows Script Host's JScript is an ECMAScript 3 engine too, so it refuses
    /// syntax that Photoshop's would refuse.
    #[test]
    fn the_slider_script_is_valid_where_only_ecmascript_3_is() {
        let turn = SliderTurn {
            adjustment: openlogi_core::binding::PhotoshopAdjustment::Exposure,
            steps: 1,
            continues: false,
        };
        let script = SliderMemo::default().script(turn);
        let expression = script.trim_end().trim_end_matches(';');
        let path = std::env::temp_dir().join(format!("openlogi-slider-{}.js", std::process::id()));
        std::fs::write(&path, format!("WScript.Echo(\n{expression}\n);")).expect("a file");
        let output = std::process::Command::new("cscript")
            .args(["//nologo", "//E:JScript"])
            .arg(&path)
            .output()
            .expect("the script host");
        std::fs::remove_file(&path).expect("the file goes");
        let answer = String::from_utf8_lossy(&output.stdout);
        // It ran up to the first thing only Photoshop has.
        assert!(answer.starts_with('!'), "{output:?}");
    }
}
