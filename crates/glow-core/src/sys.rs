//! Folders and processes, asked from Windows itself: the elevated helper must not trust environment variables.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt as _;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, FOLDERID_RoamingAppData, FOLDERID_System, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{GUID, HSTRING, w};

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = OsString::from_wide(p.as_wide());
        CoTaskMemFree(Some(p.0 as *const _));
        Some(s.into())
    }
}

pub fn program_files() -> Option<PathBuf> {
    known(&FOLDERID_ProgramFiles)
}

pub fn system32(exe: &str) -> PathBuf {
    known(&FOLDERID_System).unwrap_or_else(|| Path::new(r"C:\Windows\System32").into()).join(exe)
}

/// The user's settings folder of this program.
pub fn config_dir() -> Option<PathBuf> {
    Some(known(&FOLDERID_RoamingAppData)?.join("rustyglow"))
}

/// Where the elevated helper lives: only administrators can write there.
pub fn helper_dir() -> Option<PathBuf> {
    Some(program_files()?.join("rustyglow"))
}

pub const HELPER: &str = "rustyglow-ram.exe";

/// Programs that keep writing colours, with or without their window, and what people know them as.
const OTHERS: [(&str, &str); 4] = [
    (MYSTIC, "Mystic Light"),
    ("LightingService.exe", "ASUS Aura"),
    ("RGBFusion.exe", "RGB Fusion"),
    ("OpenRGB.exe", "OpenRGB"),
];
const MYSTIC: &str = "LEDKeeper2.exe";

/// The first other lighting program that is running.
pub fn other_program() -> Option<&'static str> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more && found.is_none() {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]);
            found = OTHERS.iter().find(|(exe, _)| exe.eq_ignore_ascii_case(&name)).map(|(_, known)| *known);
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

pub fn mystic_running() -> bool {
    other_program() == Some(OTHERS[0].1)
}

/// The motherboard's maker and model, as its firmware names them.
pub fn board_name() -> (String, String) {
    let ask = |value: &str| unsafe {
        let mut buf = [0u16; 128];
        let mut len = size_of_val(&buf) as u32;
        let key = w!(r"HARDWARE\DESCRIPTION\System\BIOS");
        let r = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        );
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        if r.is_ok() { String::from_utf16_lossy(&buf[..n]).trim().to_owned() } else { String::new() }
    };
    (ask("BaseBoardManufacturer"), ask("BaseBoardProduct"))
}
