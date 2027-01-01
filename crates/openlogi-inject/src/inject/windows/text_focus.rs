//! Asks the app that has the keyboard focus whether it is editing text.

use std::sync::{LazyLock, Mutex, PoisonError};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationValuePattern, UIA_EditControlTypeId, UIA_IsReadOnlyAttributeId, UIA_TextPatternId,
    UIA_ValuePatternId,
};
use windows::core::Interface as _;

use super::super::TextFocus;
use super::super::question::Question;
use super::super::text_focus::TextFocusReader;
use super::focused_field;

/// The system's own limits are seconds long, and an answer is of no use after
/// a fraction of one.
const QUESTION_TIMEOUT_MS: u32 = 500;

static READER: LazyLock<Option<Mutex<TextFocusReader>>> = LazyLock::new(|| {
    Question::spawn("text-focus", || {
        let automation = connect()
            .inspect_err(|error| tracing::warn!(%error, "no UI Automation to find text with"))
            .ok();
        move || {
            let caret = focused_field::has_caret();
            let editing = caret || automation.as_ref().is_some_and(is_editing);
            tracing::debug!(caret, editing, "keyboard focus before a text cursor step");
            editing
        }
    })
    .inspect_err(|error| tracing::warn!(%error, "could not start the text focus thread"))
    .ok()
    .map(|question| Mutex::new(TextFocusReader::new(question)))
});

/// Does not block: the answer may still be on its way.
pub(in crate::inject) fn text_focus() -> TextFocus {
    read(TextFocusReader::read)
}

/// Waits a moment for the answer.
pub(super) fn text_focus_now() -> TextFocus {
    read(TextFocusReader::read_now)
}

fn read(read: impl FnOnce(&mut TextFocusReader) -> TextFocus) -> TextFocus {
    READER.as_ref().map_or(TextFocus::Elsewhere, |reader| {
        read(&mut reader.lock().unwrap_or_else(PoisonError::into_inner))
    })
}

fn connect() -> windows::core::Result<IUIAutomation> {
    // SAFETY: the calling thread belongs to the question and lives as long as
    // the process, so its apartment is never left while the object is in use.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let class = CUIAutomation8;
        let automation: IUIAutomation2 =
            CoCreateInstance(&raw const class, None, CLSCTX_INPROC_SERVER)?;
        automation.SetConnectionTimeout(QUESTION_TIMEOUT_MS)?;
        automation.SetTransactionTimeout(QUESTION_TIMEOUT_MS)?;
        automation.cast()
    }
}

fn is_editing(automation: &IUIAutomation) -> bool {
    // SAFETY: the interface is live and used on the thread that created it.
    unsafe { automation.GetFocusedElement() }.is_ok_and(|element| is_editable(&element))
}

/// A web page that is only read holds text too, and has the focus, so the text
/// must also be one that can be changed.
fn is_editable(element: &IUIAutomationElement) -> bool {
    text_is_read_only(element).map_or_else(|| is_writable_edit(element), |read_only| !read_only)
}

/// `None` when the element does not say, as opposed to saying no.
fn text_is_read_only(element: &IUIAutomationElement) -> Option<bool> {
    // SAFETY: every interface is owned here and used on the thread that got it.
    unsafe {
        let text: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        // The caret is an empty selection. The whole document could mix
        // writable and fixed parts, and could be long.
        let range = text.GetSelection().ok()?.GetElement(0).ok()?;
        let value = range.GetAttributeValue(UIA_IsReadOnlyAttributeId).ok()?;
        bool::try_from(&value).ok()
    }
}

fn is_writable_edit(element: &IUIAutomationElement) -> bool {
    // SAFETY: every interface is owned here and used on the thread that got it.
    unsafe {
        element.CurrentControlType() == Ok(UIA_EditControlTypeId)
            && element
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|value| value.CurrentIsReadOnly())
                .is_ok_and(|read_only| !read_only.as_bool())
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;
    use std::sync::mpsc::channel;

    use windows::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, ES_READONLY, GetMessageW, MSG,
        PostThreadMessageW, WM_QUIT, WS_OVERLAPPEDWINDOW,
    };

    use super::*;

    /// Runs `check` on a window of `class` that another thread owns and serves,
    /// as another app's window is.
    fn with_window<T>(class: &str, style: u32, check: impl FnOnce(HWND) -> T) -> T {
        let class: Vec<u16> = class.encode_utf16().chain([0]).collect();
        let (created, window) = channel();
        let owner = std::thread::spawn(move || {
            // SAFETY: the class name is NUL-terminated and outlives the call, a
            // null title is allowed, `message` is writable, and the window is
            // created, served and destroyed by this thread alone.
            unsafe {
                let window = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_OVERLAPPEDWINDOW | style,
                    0,
                    0,
                    100,
                    100,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    std::ptr::null(),
                );
                created
                    .send((window as usize, GetCurrentThreadId()))
                    .expect("the test waits for the window");
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&raw mut message, null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&raw const message);
                }
                DestroyWindow(window);
            }
        });
        let (window, thread) = window.recv().expect("the window thread");
        assert_ne!(window, 0, "the window must be created");
        let result = check(HWND(window as *mut _));
        // SAFETY: posting to a thread by id touches no caller memory.
        unsafe { PostThreadMessageW(thread, WM_QUIT, 0, 0) };
        owner.join().expect("the window thread");
        result
    }

    #[test]
    fn only_text_that_can_be_changed_is_editable() {
        // The apartment belongs to this test's thread.
        let automation = connect().expect("UI Automation");
        let editable = |class, style| {
            with_window(class, style, |window| {
                // SAFETY: the window lives until the closure returns.
                let element =
                    unsafe { automation.ElementFromHandle(window) }.expect("the window's element");
                is_editable(&element)
            })
        };
        assert!(editable("EDIT", 0), "a text box");
        assert!(
            !editable("EDIT", u32::try_from(ES_READONLY).expect("a style bit")),
            "a text box that cannot be changed"
        );
        assert!(!editable("BUTTON", 0), "a button");
    }
}
