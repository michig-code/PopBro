//! Keep the acrylic glass backdrop while the window is inactive.
//!
//! Windows 11 switches a window's system backdrop (Acrylic / Mica) to a solid
//! colour as soon as the window loses activation. DWM decides that from the
//! non-client activation state, so we subclass the top-level window and always
//! hand WM_NCACTIVATE to the default proc as "active". Focus, input and the
//! taskbar are unaffected (WM_ACTIVATE still arrives normally), and PopBro
//! draws no system title bar (decorations: false), so nothing else changes.

use tauri::{Runtime, Window};

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{WM_NCACTIVATE, WM_NCDESTROY};

    const SUBCLASS_ID: usize = 0x506F_4267; // "PoBg"

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        match msg {
            WM_NCACTIVATE => return DefSubclassProc(hwnd, msg, WPARAM(1), lparam),
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    /// Must run on the thread that owns the window (the main thread).
    pub fn install(raw: isize) {
        unsafe {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            if !hwnd.is_invalid() {
                let _ = SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, 0);
            }
        }
    }
}

/// Keep the glass backdrop of `window` when it is not focused.
pub fn keep_glass<R: Runtime>(window: &Window<R>) {
    #[cfg(windows)]
    {
        let Ok(h) = window.hwnd() else { return };
        let raw = h.0 as isize;
        let _ = window.run_on_main_thread(move || win::install(raw));
    }
    #[cfg(not(windows))]
    let _ = window;
}
