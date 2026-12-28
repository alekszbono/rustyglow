//! Setting memory lighting up and taking it away again.

use std::os::windows::process::CommandExt as _;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use glow_core::{job, sys};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{PWSTR, w};

use crate::Exit;

/// github.com/namazso/PawnIO.Setup 2.2.0, unmodified and signed by its author (GPL-2.0-or-later with an exception).
const PAWNIO_SETUP: &[u8] = include_bytes!("../../../vendor/pawnio/PawnIO_setup.exe");
/// Beside the helper when it was rustyglow that installed the driver, so that only then it is removed again.
const OURS: &str = "installed-pawnio";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const ERROR_SUCCESS_REBOOT_REQUIRED: i32 = 3010;

fn quiet(exe: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> Option<i32> {
    Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).status().ok()?.code()
}

fn pawnio_version() -> Option<[u32; 3]> {
    let mut buf = [0u16; 64];
    let mut len = size_of_val(&buf) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO"),
            w!("DisplayVersion"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    }
    .ok()
    .ok()?;
    let text = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]);
    let mut n = text.split('.').map(|p| p.trim().parse().unwrap_or(0));
    Some([n.next()?, n.next().unwrap_or(0), n.next().unwrap_or(0)])
}

/// Runs PawnIO's own installer from a folder only administrators can write to.
fn pawnio_setup(dir: &Path, action: &str) -> Option<i32> {
    let exe = dir.join("PawnIO_setup.exe");
    std::fs::write(&exe, PAWNIO_SETUP).ok()?;
    let code = quiet(&exe, &[action, "-silent"]);
    let _ = std::fs::remove_file(&exe);
    code
}

/// `Ok(true)`: done, but Windows has to restart first.
pub fn install() -> Result<bool, Exit> {
    let dir = sys::helper_dir().ok_or(Exit::Files)?;
    std::fs::create_dir_all(&dir).map_err(|_| Exit::Files)?;

    let mut restart = false;
    let before = pawnio_version();
    if before.is_none_or(|v| v < job::PAWNIO_VERSION) {
        match pawnio_setup(&dir, "-install") {
            Some(0) => {}
            Some(ERROR_SUCCESS_REBOOT_REQUIRED) => restart = true,
            _ => return Err(Exit::Driver),
        }
        if before.is_none() {
            let _ = std::fs::write(dir.join(OURS), b"");
        }
    }

    let exe = dir.join(sys::HELPER);
    let me = std::env::current_exe().map_err(|_| Exit::Files)?;
    if me != exe {
        std::fs::copy(&me, &exe).map_err(|_| Exit::Files)?;
    }
    create_task(&dir, &exe).ok_or(Exit::Task)?;
    Ok(restart)
}

fn user_sid() -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut buf = [0u64; 32];
        let mut len = 0;
        let got = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), size_of_val(&buf) as u32, &mut len);
        let _ = CloseHandle(token);
        got.ok()?;
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let sid = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        sid
    }
}

/// A task without a trigger: it runs when the window asks for it, and never on its own.
fn create_task(dir: &Path, exe: &Path) -> Option<()> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Writes the memory lighting chosen in rustyglow.</Description></RegistrationInfo>
  <Principals><Principal id="user"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Queue</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT1M</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="user"><Exec><Command>"{exe}"</Command><Arguments>run</Arguments></Exec></Actions>
</Task>"#,
        sid = user_sid()?,
        exe = exe.display(),
    );
    let file = dir.join("task.xml");
    let bytes: Vec<u8> = [0xFEFF].into_iter().chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    std::fs::write(&file, bytes).ok()?;
    let code = quiet(sys::system32("schtasks.exe"), &["/Create", "/F", "/TN", job::TASK, "/XML", file.to_str()?]);
    let _ = std::fs::remove_file(&file);
    (code == Some(0)).then_some(())
}

pub fn uninstall() -> Exit {
    quiet(sys::system32("schtasks.exe"), &["/Delete", "/F", "/TN", job::TASK]);
    let Some(dir) = sys::helper_dir().filter(|d| d.is_dir()) else { return Exit::Ok };
    if dir.join(OURS).exists() && !matches!(pawnio_setup(&dir, "-uninstall"), Some(0 | ERROR_SUCCESS_REBOOT_REQUIRED)) {
        return Exit::Driver;
    }
    // named one by one: nothing that is not rustyglow's is taken along
    for f in [OURS, "ram-status.json", sys::HELPER] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    if std::fs::remove_dir(&dir).is_ok() { Exit::Ok } else { Exit::Files }
}

/// Ends Mystic Light until Windows starts it again. Nothing of it is changed or removed.
pub fn stop_mystic() -> Exit {
    quiet(sys::system32("sc.exe"), &["stop", "Mystic_Light_Service"]);
    quiet(sys::system32("schtasks.exe"), &["/End", "/TN", "MSI Task Host - LEDKeeper2_Host"]);
    let end = Instant::now() + Duration::from_secs(6);
    while sys::mystic_running() {
        if Instant::now() > end {
            return Exit::Failed;
        }
        quiet(sys::system32("taskkill.exe"), &["/F", "/IM", "LEDKeeper2.exe"]);
        std::thread::sleep(Duration::from_millis(300));
    }
    Exit::Ok
}
