//! Puts an effect of DaVinci Resolve's library on the node under the pointer.
//!
//! What takes the place of a command, and why, is in
//! [`super::super::node_effect`]. Every step checks that Resolve is still what
//! it acts on, and gives up where something is not as expected: a click or a
//! typed letter in the wrong place would change the user's work.
#![expect(
    unsafe_code,
    reason = "UI Automation and pointer positions are Win32 APIs"
)]

use std::sync::{Mutex, PoisonError, TryLockError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use openlogi_core::binding::NodeEffect;
use windows::Win32::Foundation::{POINT as UiaPoint, RECT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement,
    IUIAutomationTogglePattern, IUIAutomationValuePattern, ToggleState_On, TreeScope_Descendants,
    UIA_CONTROLTYPE_ID, UIA_CheckBoxControlTypeId, UIA_ControlTypePropertyId,
    UIA_EditControlTypeId, UIA_NamePropertyId, UIA_TogglePatternId, UIA_ValuePatternId,
};
use windows::core::Interface as _;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK,
    MOUSEINPUT, VK_LBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetSystemMetrics, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetCursorPos, WindowFromPoint,
};

use super::super::node_effect::{
    Point, Rect, drag_path, follow, found_effect, search_field, search_toggle,
};
use super::{MouseButton, async_key_down, photoshop, press_combo};

/// Resolve builds its tree anew for a question, and is slow to while it plays.
const QUESTION_TIMEOUT_MS: u32 = 3000;

/// How long a change of the interface may take to show.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(2);

const POLL: Duration = Duration::from_millis(30);

/// Resolve starts a drag only from a button that was down for a moment, and
/// accepts a drop only where the pointer has been seen.
const DRAG_PAUSE: Duration = Duration::from_millis(80);

const DRAG_MOVE_INTERVAL: Duration = Duration::from_millis(15);

/// Where the Actions Ring was last opened.
static RING_ORIGIN: Mutex<Option<Point>> = Mutex::new(None);

static RUNNING: Mutex<()> = Mutex::new(());

type Step<T> = Result<T, &'static str>;

pub(in crate::inject) fn mark_ring_origin() {
    *RING_ORIGIN.lock().unwrap_or_else(PoisonError::into_inner) = pointer();
}

pub(in crate::inject) fn return_to_ring_origin() {
    let origin = *RING_ORIGIN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(Point { x, y }) = origin {
        physically(|| {
            // SAFETY: the position is passed by value.
            unsafe { SetCursorPos(x, y) }
        });
    }
}

/// Returns at once: the drag takes about a second.
pub(super) fn apply(effect: NodeEffect) {
    let Some(target) = pointer() else {
        return;
    };
    let started = std::thread::Builder::new()
        .name("node-effect".into())
        .spawn(move || {
            let _running = match RUNNING.try_lock() {
                Ok(running) => running,
                Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                Err(TryLockError::WouldBlock) => return,
            };
            if let Err(reason) = physically(|| drag_to_node(effect, target)) {
                tracing::warn!(reason, ?effect, "the effect was not put on a node");
            }
        });
    if let Err(error) = started {
        tracing::warn!(%error, "could not start the node effect thread");
    }
}

/// Runs `work` with every position in physical pixels, as UI Automation
/// reports them.
fn physically<T>(work: impl FnOnce() -> T) -> T {
    // SAFETY: the context is a constant, and the previous one is put back on
    // the same thread.
    let previous =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let result = work();
    if !previous.is_null() {
        // SAFETY: as above.
        unsafe { SetThreadDpiAwarenessContext(previous) };
    }
    result
}

fn pointer() -> Option<Point> {
    physically(|| {
        let mut point = POINT { x: 0, y: 0 };
        // SAFETY: `point` is writable for the call.
        (unsafe { GetCursorPos(&raw mut point) } != 0).then_some(Point {
            x: point.x,
            y: point.y,
        })
    })
}

fn drag_to_node(effect: NodeEffect, target: Point) -> Step<()> {
    // The click that chose the effect, and the ring it was chosen on, have to be
    // gone first.
    wait_for(|| {
        (!async_key_down(VK_LBUTTON) && !async_key_down(VK_RBUTTON) && shows_resolve(target))
            .then_some(())
    })
    .ok_or("the pointer is not over DaVinci Resolve")?;

    // SAFETY: takes no arguments.
    let window = unsafe { GetForegroundWindow() };
    let panel = Interface::connect(window).map_err(|error| {
        tracing::debug!(%error, "UI Automation failed");
        "DaVinci Resolve cannot be asked about its interface"
    })?;
    let color = panel.tab("Color").ok_or("there is no Color page")?;
    if !is_on(&color) {
        return Err("the Color page is not open");
    }

    let editor = panel
        .element_at(target)
        .ok_or("there is nothing under the pointer")?;
    let before = bounds(&editor).ok_or("what is under the pointer has no place")?;

    let library = panel.open_library()?;
    let field = panel.search_for(library, effect.library_name())?;
    let after = bounds(&editor).ok_or("the node editor is gone")?;
    let target = follow(target, before, after).ok_or("the node is no longer in view")?;

    // SAFETY: reads no caller memory; a stale window gives 0.
    let dpi = unsafe { GetDpiForWindow(window) };
    let from = found_effect(field, if dpi == 0 { 96 } else { dpi });
    drag(from, target)
}

/// DaVinci Resolve's main window, as UI Automation describes it.
struct Interface {
    automation: IUIAutomation,
    window: IUIAutomationElement,
}

impl Interface {
    fn connect(window: HWND) -> windows::core::Result<Self> {
        // SAFETY: the thread is this drag's own, and ends after the objects
        // made here have been dropped. The window may be stale, which makes the
        // call fail.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let class = CUIAutomation8;
            let automation: IUIAutomation2 =
                CoCreateInstance(&raw const class, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(QUESTION_TIMEOUT_MS)?;
            automation.SetTransactionTimeout(QUESTION_TIMEOUT_MS)?;
            let automation: IUIAutomation = automation.cast()?;
            let window =
                automation.ElementFromHandle(windows::Win32::Foundation::HWND(window.cast()))?;
            Ok(Self { automation, window })
        }
    }

    /// Resolve's pages, panels and tabs are all check boxes.
    fn tab(&self, name: &str) -> Option<IUIAutomationElement> {
        // SAFETY: every interface is owned here and used on its own thread.
        unsafe {
            let named = self
                .automation
                .CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(name))
                .ok()?;
            let condition = self
                .automation
                .CreateAndCondition(&named, &self.is_a(UIA_CheckBoxControlTypeId)?)
                .ok()?;
            self.window
                .FindFirst(TreeScope_Descendants, &condition)
                .ok()
        }
    }

    fn is_a(
        &self,
        kind: UIA_CONTROLTYPE_ID,
    ) -> Option<windows::Win32::UI::Accessibility::IUIAutomationCondition> {
        // SAFETY: as in `tab`.
        unsafe {
            self.automation
                .CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))
                .ok()
        }
    }

    fn all(&self, kind: UIA_CONTROLTYPE_ID) -> Vec<(IUIAutomationElement, Rect)> {
        // SAFETY: as in `tab`.
        let found = self
            .is_a(kind)
            .and_then(|kind| unsafe { self.window.FindAll(TreeScope_Descendants, &kind) }.ok());
        let Some(found) = found else {
            return Vec::new();
        };
        // SAFETY: as in `tab`.
        let length = unsafe { found.Length() }.unwrap_or(0);
        (0..length)
            // SAFETY: as in `tab`.
            .filter_map(|index| unsafe { found.GetElement(index) }.ok())
            .filter_map(|element| bounds(&element).map(|bounds| (element, bounds)))
            .collect()
    }

    fn element_at(&self, point: Point) -> Option<IUIAutomationElement> {
        // SAFETY: as in `tab`; the point is passed by value.
        unsafe {
            self.automation
                .ElementFromPoint(UiaPoint {
                    x: point.x,
                    y: point.y,
                })
                .ok()
        }
    }

    /// Where the Library tab is, once it shows.
    fn open_library(&self) -> Step<Rect> {
        let effects = self
            .tab("Effects")
            .ok_or("there is no Effects button; DaVinci Resolve has to be in English")?;
        if !is_on(&effects) {
            click(bounds(&effects).ok_or("the Effects button has no place")?)?;
        }
        let library = wait_for(|| self.tab("Library").filter(|tab| bounds(tab).is_some()))
            .ok_or("the effects panel did not open")?;
        let place = bounds(&library).ok_or("the Library tab has no place")?;
        if !is_on(&library) {
            click(place)?;
            wait_for(|| is_on(&library).then_some(())).ok_or("the Library tab did not open")?;
        }
        Ok(place)
    }

    /// Where the search field is, once it holds `text`.
    fn search_for(&self, library: Rect, text: &str) -> Step<Rect> {
        let find = || {
            let mut fields = self.all(UIA_EditControlTypeId);
            let places: Vec<_> = fields.iter().map(|(_, place)| *place).collect();
            search_field(library, &places).map(|index| fields.swap_remove(index))
        };
        let (field, place) = if let Some(field) = find() {
            field
        } else {
            let settings = self
                .tab("Settings")
                .and_then(|tab| bounds(&tab))
                .ok_or("there is no Settings tab")?;
            let places: Vec<_> = self
                .all(UIA_CheckBoxControlTypeId)
                .into_iter()
                .map(|(_, place)| place)
                .collect();
            let toggle = search_toggle(settings, &places)
                .and_then(|index| places.get(index).copied())
                .ok_or("there is no search button")?;
            click(toggle)?;
            wait_for(find).ok_or("the search field did not open")?
        };
        if value(&field).as_deref() == Some(text) {
            return Ok(place);
        }

        click(place)?;
        wait_for(|| self.has_focus(place).then_some(()))
            .ok_or("the search field did not take the focus")?;
        press_combo(&super::super::parse_shortcut("Ctrl+A"));
        super::text::type_text(text);
        wait_for(|| (value(&field).as_deref() == Some(text)).then_some(()))
            .ok_or("the search field did not take the text")?;
        // The list follows its field a moment later.
        sleep(Duration::from_millis(250));
        Ok(place)
    }

    /// Anything typed elsewhere would be a shortcut.
    fn has_focus(&self, place: Rect) -> bool {
        // SAFETY: as in `tab`.
        unsafe { self.automation.GetFocusedElement() }
            .ok()
            .filter(|element| {
                // SAFETY: as in `tab`.
                let kind = unsafe { element.CurrentControlType() };
                kind == Ok(UIA_EditControlTypeId)
            })
            .and_then(|element| bounds(&element))
            .is_some_and(|focused| place.contains(focused.center()))
    }
}

/// `None` for an element that is not shown, which has no size.
fn bounds(element: &IUIAutomationElement) -> Option<Rect> {
    // SAFETY: the interface is used on the thread that got it.
    let RECT {
        left,
        top,
        right,
        bottom,
    } = unsafe { element.CurrentBoundingRectangle() }.ok()?;
    (right > left && bottom > top).then_some(Rect {
        left,
        top,
        right,
        bottom,
    })
}

fn is_on(element: &IUIAutomationElement) -> bool {
    // SAFETY: as in `bounds`.
    let state = unsafe {
        element
            .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
            .and_then(|toggle| toggle.CurrentToggleState())
    };
    state == Ok(ToggleState_On)
}

fn value(element: &IUIAutomationElement) -> Option<String> {
    // SAFETY: as in `bounds`.
    unsafe {
        element
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|value| value.CurrentValue())
    }
    .ok()
    .map(|value| value.to_string())
}

fn wait_for<T>(mut look: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + CHANGE_TIMEOUT;
    loop {
        if let Some(found) = look() {
            return Some(found);
        }
        if Instant::now() >= deadline {
            return None;
        }
        sleep(POLL);
    }
}

/// Whether a click at `point` reaches the window the user works in, and that
/// window is DaVinci Resolve's.
fn shows_resolve(point: Point) -> bool {
    // SAFETY: all take their arguments by value and accept stale windows.
    let (over, front) = unsafe {
        let over = WindowFromPoint(POINT {
            x: point.x,
            y: point.y,
        });
        (GetAncestor(over, GA_ROOT), GetForegroundWindow())
    };
    !front.is_null() && over == front && photoshop::foreground_is("resolve.exe")
}

fn click(place: Rect) -> Step<()> {
    let point = place.center();
    press(point)?;
    sleep(DRAG_MOVE_INTERVAL);
    super::post_mouse_edge(MouseButton::Left, super::KeyPhase::Up);
    Ok(())
}

/// Leaves the left button down at `point`, unless the user's own hand or
/// another window got in the way.
fn press(point: Point) -> Step<()> {
    move_to(point);
    sleep(DRAG_MOVE_INTERVAL);
    if pointer() != Some(point) {
        return Err("the mouse was moved meanwhile");
    }
    if !shows_resolve(point) {
        return Err("DaVinci Resolve is no longer in front");
    }
    super::post_mouse_edge(MouseButton::Left, super::KeyPhase::Down);
    Ok(())
}

fn drag(from: Point, to: Point) -> Step<()> {
    press(from)?;
    sleep(DRAG_PAUSE);
    for point in drag_path(from, to) {
        move_to(point);
        sleep(DRAG_MOVE_INTERVAL);
    }
    sleep(DRAG_PAUSE);
    // A hand on the mouse may have moved it since.
    move_to(to);
    super::post_mouse_edge(MouseButton::Left, super::KeyPhase::Up);
    Ok(())
}

/// Posted as input, which a drag in progress sees, unlike a new cursor
/// position alone.
fn move_to(point: Point) {
    // SAFETY: reads no caller memory.
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    super::send_inputs(&[INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: super::super::node_effect::normalized(point.x - left, width),
                dy: super::super::node_effect::normalized(point.y - top, height),
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }]);
}
