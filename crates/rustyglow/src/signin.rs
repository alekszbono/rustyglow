//! Starting with Windows (only to put the look back, and only when the user turned it on), and one window per user.

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow};
use windows::core::{HSTRING, PCWSTR, w};

use crate::NAME;

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

/// The entry names this copy's path, so it is written again at every start: an update moves the add-on.
pub fn set(on: bool) -> bool {
    let name = HSTRING::from(NAME);
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name);
            return true;
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let command = HSTRING::from(format!("\"{}\" --restore", exe.display()));
        let bytes = (command.len() + 1) * 2;
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, &name, REG_SZ.0, Some(command.as_ptr().cast()), bytes as u32).is_ok()
    }
}

/// True when another rustyglow has a window: it comes forward, and this start ends.
pub fn show_running() -> bool {
    unsafe {
        // kept until the process ends
        let made = CreateMutexW(None, false, w!(r"Local\rustyglow-window"));
        if made.is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let Ok(hwnd) = FindWindowW(None, &HSTRING::from(NAME)) else { return false };
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
        true
    }
}
