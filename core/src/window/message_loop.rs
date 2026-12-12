//! Message loop implementation
//!
//! Provides the standard Windows message loop with proper
/// error handling and cleanup.
use crate::window::AppWindow;
use std::io;
use windows::{
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, MSG, PostQuitMessage, TranslateMessage,
        },
    },
    core::Result,
};

/// Run the standard Windows message loop
///
/// Returns Ok(()) on normal exit, Err with failure message if the window
/// recorded a failure, or Err with Windows error if GetMessage fails.
pub fn run_message_loop(_hwnd: HWND, mut app_window: AppWindow) -> Result<()> {
    let mut message = MSG::default();

    loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        match result.0 {
            0 => {
                return if let Some(error) = app_window.failure.take() {
                    Err(io::Error::other(error).into())
                } else {
                    Ok(())
                };
            }
            -1 => return Err(windows::core::Error::from_win32().into()),
            _ => unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            },
        }
    }
}

/// Post a quit message to the message loop
pub fn post_quit_message(exit_code: i32) {
    unsafe {
        PostQuitMessage(exit_code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn post_quit_message_compiles() {
        // Just verify the function compiles
        post_quit_message(0);
    }
}
