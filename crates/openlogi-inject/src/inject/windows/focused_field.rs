//! What the focused window tells about itself without being asked.
//!
//! The focused window's class is the only thing every app tells another
//! process about its fields. An app that draws its fields itself has no window
//! for them, so they read as no field, and the caller falls back.
use std::ptr::null_mut;

use windows_sys::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetClassNameW, GetGUIThreadInfo};

/// `GetGUIThreadInfo` reads it as the thread of the foreground window.
const FOREGROUND_THREAD: u32 = 0;

pub(super) fn is_focused() -> bool {
    let class = focused_class(FOREGROUND_THREAD);
    let field = class.as_deref().is_some_and(is_field_class);
    tracing::debug!(?class, field, "keyboard focus before a value step");
    field
}

/// Whether the focused window shows the system's text cursor. An app that draws
/// its own, as browsers do, has none.
pub(super) fn has_caret() -> bool {
    focus_info(FOREGROUND_THREAD).is_some_and(|info| !info.hwndCaret.is_null())
}

/// Covers the system's `Edit`, the `RichEdit` family, and the names toolkits
/// derive from them, such as `WindowsForms10.EDIT.app.0.1`.
fn is_field_class(class: &str) -> bool {
    class.to_ascii_lowercase().contains("edit")
}

fn focus_info(thread: u32) -> Option<GUITHREADINFO> {
    let mut info = GUITHREADINFO {
        cbSize: u32::try_from(size_of::<GUITHREADINFO>()).ok()?,
        flags: 0,
        hwndActive: null_mut(),
        hwndFocus: null_mut(),
        hwndCapture: null_mut(),
        hwndMenuOwner: null_mut(),
        hwndMoveSize: null_mut(),
        hwndCaret: null_mut(),
        rcCaret: windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
    };
    // SAFETY: `info` is a live, writable GUITHREADINFO whose `cbSize` is set.
    let read = unsafe { GetGUIThreadInfo(thread, &raw mut info) };
    (read != 0).then_some(info)
}

/// `None` when the thread has no focused window.
fn focused_class(thread: u32) -> Option<String> {
    let info = focus_info(thread).filter(|info| !info.hwndFocus.is_null())?;
    // The longest class name Windows registers is 256 characters.
    let mut name = [0u16; 257];
    let capacity = i32::try_from(name.len()).ok()?;
    // SAFETY: the buffer holds `capacity` characters, and a window that has
    // closed since makes the call return 0.
    let length = unsafe { GetClassNameW(info.hwndFocus, name.as_mut_ptr(), capacity) };
    let name = name.get(..usize::try_from(length).ok()?)?;
    (!name.is_empty()).then(|| String::from_utf16_lossy(name))
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_OVERLAPPEDWINDOW,
    };

    use super::*;

    fn focused_class_of_a_window(class: &str) -> Option<String> {
        let class: Vec<u16> = class.encode_utf16().chain([0]).collect();
        // SAFETY: the class name is NUL-terminated and outlives the call, a null
        // title is allowed, and the window belongs to this thread, which alone
        // focuses and destroys it.
        unsafe {
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                100,
                100,
                null_mut(),
                null_mut(),
                null_mut(),
                std::ptr::null(),
            );
            assert!(!window.is_null(), "the window must be created");
            SetFocus(window);
            let focused = focused_class(GetCurrentThreadId());
            DestroyWindow(window);
            focused
        }
    }

    #[test]
    fn a_focused_text_box_is_a_field_and_a_button_is_not() {
        let edit = focused_class_of_a_window("EDIT").expect("the text box has the focus");
        assert!(is_field_class(&edit), "{edit}");
        let button = focused_class_of_a_window("BUTTON").expect("the button has the focus");
        assert!(!is_field_class(&button), "{button}");
    }

    #[test]
    fn classes_derived_from_the_text_box_are_fields() {
        for class in ["Edit", "RICHEDIT50W", "WindowsForms10.EDIT.app.0.1"] {
            assert!(is_field_class(class), "{class}");
        }
        for class in ["Photoshop", "PSDocument", "Static", ""] {
            assert!(!is_field_class(class), "{class}");
        }
    }
}
