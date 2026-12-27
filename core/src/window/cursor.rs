//! Cursor management
//!
//! Provides utilities for loading and managing standard cursors.

use windows::{
    Win32::UI::WindowsAndMessaging::{IDC_ARROW, IDC_HAND, LoadCursorW, SetCursor},
    core::Result,
};

/// Standard cursor handles
pub struct StandardCursors {
    pub arrow: windows::Win32::UI::WindowsAndMessaging::HCURSOR,
    pub hand: windows::Win32::UI::WindowsAndMessaging::HCURSOR,
}

impl StandardCursors {
    /// Load standard arrow and hand cursors
    pub fn load() -> Result<Self> {
        let arrow = unsafe { LoadCursorW(None, IDC_ARROW)? };
        let hand = unsafe { LoadCursorW(None, IDC_HAND)? };
        Ok(Self { arrow, hand })
    }

    /// Set the cursor for the current thread
    pub fn set_arrow(&self) {
        unsafe {
            SetCursor(self.arrow);
        }
    }

    /// Set the hand cursor for the current thread
    pub fn set_hand(&self) {
        unsafe {
            SetCursor(self.hand);
        }
    }
}

/// Load standard cursors (arrow and hand)
pub fn load_standard_cursors() -> Result<StandardCursors> {
    StandardCursors::load()
}

/// Set cursor based on hit test result
pub fn set_cursor_for_hit_test(hit_test: u32, cursors: &StandardCursors) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    match hit_test {
        HTCLIENT => cursors.set_arrow(),
        _ => cursors.set_arrow(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::HTCLIENT;

    #[test]
    fn standard_cursors_can_be_loaded() {
        // This test just verifies the API compiles
        // Actual cursor loading requires a Windows environment
        let _ = StandardCursors::load();
    }

    #[test]
    fn standard_cursors_can_be_selected() {
        let Ok(cursors) = StandardCursors::load() else {
            return;
        };

        cursors.set_arrow();
        cursors.set_hand();
        set_cursor_for_hit_test(HTCLIENT, &cursors);
        set_cursor_for_hit_test(0, &cursors);
    }
}
