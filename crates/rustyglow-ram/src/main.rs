//! The elevated half of rustyglow. It runs for a second or two and exits: once to set memory lighting up (this is the
//! one UAC prompt), then on demand from a scheduled task that only this user can start.
//!
//! It takes no hardware address or register from outside: the request holds an effect, colours, brightness and speed,
//! and everything else is decided in `glow_core::ene`.
#![windows_subsystem = "windows"]

mod install;

use glow_core::ene::{self, RamError};
use glow_core::job::{self, Status, StickInfo};
use glow_core::{pawnio, store, sys};

/// Exit codes the window turns into a sentence.
#[derive(Clone, Copy)]
#[repr(i32)]
enum Exit {
    Ok = 0,
    Failed = 1,
    NotElevated = 2,
    NeedsRestart = 10,
    Driver = 11,
    Files = 12,
    Task = 13,
}

fn main() {
    let command = std::env::args().nth(1).unwrap_or_default();
    if !unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool() {
        std::process::exit(Exit::NotElevated as i32);
    }
    let exit = match command.as_str() {
        "install" => match install::install() {
            Ok(restart) => {
                // a first look at the memory: names and LED counts, no colours
                report(0, look());
                if restart { Exit::NeedsRestart } else { Exit::Ok }
            }
            Err(e) => e,
        },
        "run" => {
            let (id, result) = run();
            let ok = result.is_ok();
            report(id, result);
            if ok { Exit::Ok } else { Exit::Failed }
        }
        "uninstall" => install::uninstall(),
        "stop-mystic" => install::stop_mystic(),
        _ => Exit::Failed,
    };
    std::process::exit(exit as i32);
}

fn look() -> Result<Vec<ene::Stick>, RamError> {
    if sys::other_program().is_some() {
        return Err(RamError::OtherProgram);
    }
    ene::discover(&pawnio::Bus::open()?)
}

fn run() -> (u64, Result<Vec<ene::Stick>, RamError>) {
    let request = job::request_path()
        .and_then(|p| std::fs::File::open(p).ok())
        .and_then(|f| {
            use std::io::Read as _;
            let mut v = Vec::new();
            f.take(4097).read_to_end(&mut v).ok()?;
            Some(v)
        })
        .ok_or(RamError::BadRequest)
        .and_then(|b| job::parse_request(&b));
    let request = match request {
        Ok(r) => r,
        Err(e) => return (0, Err(e)),
    };
    let write = || {
        if sys::other_program().is_some() {
            return Err(RamError::OtherProgram);
        }
        let bus = pawnio::Bus::open()?;
        let sticks = ene::discover(&bus)?;
        ene::apply(&bus, &sticks, &request.setting, request.save)?;
        Ok(sticks)
    };
    (request.id, write())
}

fn report(id: u64, result: Result<Vec<ene::Stick>, RamError>) {
    let (sticks, error) = match result {
        Ok(s) => (s, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    let sticks = sticks.into_iter().map(|s| StickInfo { address: s.addr.get(), firmware: s.name, leds: s.leds }).collect();
    if let (Some(path), Ok(json)) = (job::status_path(), serde_json::to_vec(&Status { id, helper: job::HELPER_REVISION, error, sticks })) {
        let _ = store::write_whole(&path, &json);
    }
}
