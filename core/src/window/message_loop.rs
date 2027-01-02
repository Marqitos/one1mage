//! Message loop implementation
//!
//! Provides the standard Windows message loop with proper
/// error handling and cleanup.
use crate::window::AppWindow;
use log::debug;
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
pub fn run_message_loop(_hwnd: HWND, app_window: &mut AppWindow) -> Result<()> {
    let mut message = MSG::default();

    loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        match result.0 {
            0 => {
                debug!(
                    "Bucle de mensajes: WM_QUIT recibido (código de salida: {})",
                    message.wParam.0
                );
                return if let Some(error) = app_window.failure.take() {
                    Err(io::Error::other(error).into())
                } else {
                    Ok(())
                };
            }
            -1 => return Err(windows::core::Error::from_win32()),
            _ => unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            },
        }
    }
}

/// Post a quit message to the message loop
pub fn post_quit_message(exit_code: i32) {
    debug!("Bucle de mensajes: enviando WM_QUIT (código de salida: {exit_code})");
    unsafe {
        PostQuitMessage(exit_code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use windows::Win32::UI::WindowsAndMessaging::HCURSOR;

    #[test]
    fn post_quit_message_compiles() {
        // Just verify the function compiles
        post_quit_message(0);
    }

    #[test]
    fn run_message_loop_returns_after_a_quit_message() {
        post_quit_message(0);
        let mut app_window = AppWindow {
            renderer: None,
            arrow_cursor: HCURSOR::default(),
            hand_cursor: HCURSOR::default(),
            dpi: 96,
            visible: true,
            close_button_hovered: false,
            tracking_mouse_leave: false,
            last_reported_size: None,
            failure: None,
            config: crate::window::WindowConfig::default(),
            image_receiver: None,
            navigate_sender: None,
            navigate_receiver: None,
            navigate_callback: None,
            navigate_direction_callback: None,
            gallery_thumbnails: HashMap::new(),
            previews: HashMap::new(),
            center_image_path: None,
            pending_complete: None,
            complete_cache: HashMap::new(),
            gallery_current: None,
            gallery_order: Vec::new(),
            gallery_height_px: crate::window::WindowConfig::default().gallery_height_px,
        };

        assert!(run_message_loop(HWND::default(), &mut app_window).is_ok());
    }
}
