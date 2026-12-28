//! Everything that waits: the motherboard's controller, the elevated helper, other lighting programs. Called off the window's thread.

use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use glow_core::ene::RamError;
use glow_core::board::Boards;
use glow_core::hid::HidError;
use glow_core::job::{self, Request, Status};
use glow_core::lights::{LightId, Lights};
use glow_core::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};
use glow_core::{store, sys};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, w};

#[derive(Clone, Default)]
pub struct Hardware(Arc<Mutex<Option<Boards>>>);

impl Hardware {
    fn with<T>(&self, f: impl Fn(&mut Boards) -> Result<T, HidError>) -> Result<T, HidError> {
        let mut slot = self.0.lock().unwrap_or_else(|p| p.into_inner());
        // a controller that was away (sleep, a USB reset) is opened again once
        for again in [true, false] {
            if slot.is_none() {
                *slot = Some(Boards::open()?);
            }
            match f(slot.as_mut().expect("opened above")) {
                Err(HidError::Failed) if again => *slot = None,
                r => return r,
            }
        }
        Err(HidError::Failed)
    }

    pub fn read(&self) -> Result<Lights, HidError> {
        self.with(|b| b.read())
    }

    pub fn write(&self, lights: &Lights, save: bool) -> Result<(), HidError> {
        self.with(|b| b.write(lights, save))
    }

    /// Draws one picture of a live effect. `Ok(false)`: it was told to stop, and nothing was drawn.
    pub fn draw(&self, lights: &Lights, picture: &[(LightId, Vec<Rgb>)], stop: impl Fn() -> bool) -> Result<bool, HidError> {
        self.with(|b| if stop() { Ok(false) } else { b.draw(lights, picture).map(|()| true) })
    }

    /// Blinks one light white, so it can be found in the case. Nothing is saved. A light whose look the controller cannot
    /// tell stays white: there is nothing known to put back.
    pub fn blink(&self, lights: &Lights, id: LightId) -> Result<(), HidError> {
        let look = |effect| {
            let mut l = lights.clone();
            l.set(id, &Setting { effect, colors: vec![Rgb::new(255, 255, 255)], brightness: MAX_BRIGHTNESS, speed: 1, rainbow: false });
            l
        };
        self.with(|b| {
            for _ in 0..3 {
                b.write(&look(Effect::Static), false)?;
                std::thread::sleep(Duration::from_millis(280));
                b.write(&look(Effect::Off), false)?;
                std::thread::sleep(Duration::from_millis(220));
            }
            if lights.get(id).is_some_and(|l| !l.known) {
                return b.write(&look(Effect::Static), false);
            }
            b.write(lights, false)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RamSetup {
    Missing,
    /// An earlier version's helper is installed.
    Outdated,
    Ready,
}

fn helper() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(sys::HELPER)).filter(|p| p.is_file())
}

pub fn ram_setup() -> RamSetup {
    if !sys::helper_dir().is_some_and(|d| d.join(sys::HELPER).is_file()) {
        return RamSetup::Missing;
    }
    // it leaves a status when it is installed
    let good = ram_status().is_some_and(|s| s.helper >= job::HELPER_REVISION);
    if good { RamSetup::Ready } else { RamSetup::Outdated }
}

/// What the helper's exit code says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// The user said no to Windows' prompt.
    Declined,
    NeedsRestart,
    Driver,
    Failed,
}

/// Runs the helper as administrator, with Windows' prompt, and waits for it.
pub fn elevated(command: &str) -> Outcome {
    let Some(exe) = helper() else { return Outcome::Failed };
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let args = HSTRING::from(command);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        hwnd: HWND::default(),
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info).is_err() || info.hProcess.is_invalid() {
            return Outcome::Declined;
        }
        let mut code = 1;
        WaitForSingleObject(info.hProcess, INFINITE);
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        match code {
            0 => Outcome::Done,
            10 => Outcome::NeedsRestart,
            11 => Outcome::Driver,
            _ => Outcome::Failed,
        }
    }
}

pub fn ram_status() -> Option<Status> {
    serde_json::from_slice(&std::fs::read(job::status_path()?).ok()?).ok()
}

/// One request at a time: there is one file for it, and an overwritten one would never be answered.
static RAM: Mutex<()> = Mutex::new(());

/// Hands the look to the helper through its scheduled task, without a prompt and without waiting for the answer.
pub fn ram_send(setting: &Setting, save: bool) -> Result<(), RamError> {
    let _turn = RAM.lock().unwrap_or_else(|p| p.into_inner());
    request(setting, save).map(drop)
}

fn request(setting: &Setting, save: bool) -> Result<u64, RamError> {
    let id = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_micros() as u64);
    let json = serde_json::to_vec(&Request { id, setting: setting.clone(), save }).map_err(|_| RamError::BadRequest)?;
    let path = job::request_path().ok_or(RamError::BadRequest)?;
    store::write_whole(&path, &json).map_err(|_| RamError::BadRequest)?;
    let ran = Command::new(sys::system32("schtasks.exe"))
        .args(["/Run", "/TN", job::TASK])
        .creation_flags(0x0800_0000) // no console window
        .status()
        .is_ok_and(|s| s.success());
    if ran { Ok(id) } else { Err(RamError::DriverMissing) }
}

pub fn ram_apply(setting: &Setting, save: bool) -> Status {
    let failed = |error| Status { error: Some(error), ..Status::default() };
    let _turn = RAM.lock().unwrap_or_else(|p| p.into_inner());
    let id = match request(setting, save) {
        Ok(id) => id,
        Err(e) => return failed(e),
    };
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
        if let Some(s) = ram_status().filter(|s| s.id == id) {
            return s;
        }
    }
    failed(RamError::Busy)
}

/// `--restore`: at sign-in, for hardware that forgot its look without power. Nothing is written to flash.
pub fn restore(state_path: &Path) {
    let state = store::State::load(state_path);
    if !state.restore {
        return;
    }
    if let Some(lights) = state.lights {
        let hw = Hardware::default();
        // USB may still be waking up
        for _ in 0..20 {
            match hw.write(&lights, false) {
                Err(HidError::NotFound | HidError::Failed) => std::thread::sleep(Duration::from_millis(500)),
                _ => break,
            }
        }
    }
    if let Some(ram) = state.ram.filter(|_| state.ram_on) {
        let _ = ram_send(&state.ram_match.look(&ram), false);
    }
    if state.keep_playing {
        crate::player::run(state_path);
    }
}
