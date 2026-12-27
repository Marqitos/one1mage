//! Launch-origin detection: console vs Explorer, by walking the
//! parent-process chain (spec 001 RF-37).

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchOrigin {
    Explorer,
    Console,
}

const EXPLORER: &str = "explorer.exe";
const CONSOLES: [&str; 6] = [
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "windowsterminal.exe",
    "wt.exe",
    "openconsole.exe",
];

/// Classify an ancestor chain (closest ancestor first) by executable
/// basename. The first recognizable ancestor wins; anything else
/// (including an empty or unresolvable chain) defaults to Explorer so
/// that errors stay visible instead of failing silently.
pub fn classify_ancestors(ancestors: &[String]) -> LaunchOrigin {
    for ancestor in ancestors {
        let Some(name) = ancestor.rsplit(['\\', '/']).next() else {
            continue;
        };
        let name = name.to_ascii_lowercase();
        if name == EXPLORER {
            return LaunchOrigin::Explorer;
        }
        if CONSOLES.contains(&name.as_str()) {
            return LaunchOrigin::Console;
        }
    }
    LaunchOrigin::Explorer
}

/// Show a simple error message box (used for failures that happen
/// before a window exists, only when launched from Explorer).
pub fn show_message_box(text: &str) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let mut title: Vec<u16> = "One1mage".encode_utf16().collect();
    title.push(0);
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            None,
            windows::core::PCWSTR(wide.as_ptr()),
            windows::core::PCWSTR(title.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::MB_OK
                | windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
        );
    }
}

/// Collect ancestor executable names (closest first) by walking the
/// parent chain from the current process. Best effort: any failure
/// yields a shorter chain, and an empty chain classifies as Explorer.
pub fn detect() -> LaunchOrigin {
    classify_ancestors(&ancestor_executables())
}

fn ancestor_executables() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    let snapshot = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
        Ok(handle) if !handle.is_invalid() => handle,
        _ => return Vec::new(),
    };

    let mut by_pid: HashMap<u32, (u32, String)> = HashMap::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..unsafe { std::mem::zeroed() }
    };
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        let name_end = entry
            .szExeFile
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..name_end]);
        by_pid.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    unsafe {
        let _ = CloseHandle(snapshot);
    }

    let mut ancestors = Vec::new();
    let mut current_pid = std::process::id();
    for _ in 0..16 {
        let Some((parent_pid, _)) = by_pid.get(&current_pid) else {
            break;
        };
        if *parent_pid == 0 {
            break;
        }
        match by_pid.get(parent_pid) {
            Some((_, name)) => ancestors.push(name.clone()),
            None => break,
        }
        current_pid = *parent_pid;
    }
    ancestors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_ancestor_means_explorer() {
        assert_eq!(
            classify_ancestors(&["explorer.exe".to_string()]),
            LaunchOrigin::Explorer
        );
    }

    #[test]
    fn console_shell_ancestor_means_console() {
        for shell in ["cmd.exe", "powershell.exe", "pwsh.exe", "wt.exe"] {
            assert_eq!(
                classify_ancestors(&[shell.to_string()]),
                LaunchOrigin::Console,
                "{shell}"
            );
        }
    }

    #[test]
    fn closest_recognizable_ancestor_wins() {
        // Launched from powershell running inside explorer session: the
        // closest recognizable ancestor is the shell, not explorer.
        let chain = vec![
            "powershell.exe".to_string(),
            "conhost.exe".to_string(),
            "explorer.exe".to_string(),
        ];
        assert_eq!(classify_ancestors(&chain), LaunchOrigin::Console);

        let chain = vec!["some-launcher.exe".to_string(), "explorer.exe".to_string()];
        assert_eq!(classify_ancestors(&chain), LaunchOrigin::Explorer);
    }

    #[test]
    fn unknown_or_empty_chain_defaults_to_explorer() {
        assert_eq!(classify_ancestors(&[]), LaunchOrigin::Explorer);
        assert_eq!(
            classify_ancestors(&["unknown.exe".to_string()]),
            LaunchOrigin::Explorer
        );
    }

    #[test]
    fn matching_ignores_case_and_path() {
        let chain = vec![r"C:\Windows\System32\CMD.EXE".to_string()];
        assert_eq!(classify_ancestors(&chain), LaunchOrigin::Console);
    }
}
