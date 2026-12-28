//! Plays a live effect: a thread that draws one picture after another until it is told to stop. The window owns one; with
//! "keep playing" on, a copy of the program without a window goes on after it (`--play`).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use glow_core::hid::HidError;
use glow_core::lights::{Lights, Maker};
use glow_core::live::{self, Motion, Place};
use glow_core::model::{Effect, Setting};
use glow_core::sound::{Ear, Listener, Sound};
use glow_core::store::State;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent, WaitForSingleObject,
};
use windows::core::{PCWSTR, w};

use crate::hardware::Hardware;

/// What is played. The window changes it while it plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    pub look: Setting,
    pub motion: Motion,
    pub places: Vec<Place>,
    /// The looks underneath, for the lights the effect does not use.
    pub lights: Lights,
}

struct Shared {
    stop: AtomicBool,
    score: Mutex<Score>,
    sound: Mutex<Sound>,
    failed: Mutex<Option<HidError>>,
    /// The sound cannot be heard: no output device.
    deaf: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub struct Player(Arc<Shared>);

impl Player {
    pub fn start(hw: Hardware, score: Score) -> Player {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            score: Mutex::new(score),
            sound: Mutex::new(Sound::default()),
            failed: Mutex::new(None),
            deaf: AtomicBool::new(false),
        });
        let mine = shared.clone();
        std::thread::spawn(move || play(&hw, &mine, || false));
        Player(shared)
    }

    pub fn change(&self, score: Score) {
        *lock(&self.0.score) = score;
    }

    pub fn sound(&self) -> Sound {
        *lock(&self.0.sound)
    }

    pub fn failed(&self) -> Option<HidError> {
        *lock(&self.0.failed)
    }

    pub fn deaf(&self) -> bool {
        self.0.deaf.load(Ordering::Relaxed)
    }
}

impl Drop for Player {
    /// The thread looks at this with the hardware in its hands, so nothing is drawn over what is written after this.
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::SeqCst);
    }
}

/// How long one picture stays. Controllers that show one colour a light get fewer: they are sent a whole look each time.
fn pace(lights: &Lights) -> Duration {
    let single = lights.parts.iter().all(|p| matches!(p.maker, Maker::Msi | Maker::Asus));
    Duration::from_millis(if single { 33 } else { 100 })
}

fn play(hw: &Hardware, shared: &Shared, stop: impl Fn() -> bool) {
    let begun = Instant::now();
    let mut last = begun;
    let mut ears: Option<(Listener, Ear)> = None;
    let mut looked: Option<Instant> = None;
    let mut heard = Vec::new();
    loop {
        let score = lock(&shared.score).clone();
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(1.);
        last = now;

        if score.motion.show.listens() {
            // another output device, or none yet
            if looked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
                looked = Some(now);
                if !ears.as_ref().is_some_and(|(l, _)| l.is_current()) {
                    ears = Listener::open().ok().map(|l| (Ear::new(l.rate), l)).map(|(e, l)| (l, e));
                }
                shared.deaf.store(ears.is_none(), Ordering::Relaxed);
            }
            let sound = match &mut ears {
                Some((l, ear)) => match l.take(&mut heard) {
                    Ok(()) => ear.hear(&heard, dt),
                    Err(_) => {
                        ears = None;
                        Sound::default()
                    }
                },
                None => Sound::default(),
            };
            *lock(&shared.sound) = sound;
        } else {
            ears = None;
            looked = None;
        }

        let sound = *lock(&shared.sound);
        let strips = live::strips(&score.lights, &score.places);
        let picture = live::frame(&score.look, &score.motion, &strips, (now - begun).as_secs_f32(), &sound);
        let ended = || shared.stop.load(Ordering::SeqCst) || stop();
        match hw.draw(&score.lights, &picture, ended) {
            Ok(true) => *lock(&shared.failed) = None,
            Ok(false) => return,
            Err(e) => {
                // asleep, unplugged, or on its way back
                *lock(&shared.failed) = Some(e);
                for _ in 0..10 {
                    if ended() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        std::thread::sleep(pace(&score.lights).saturating_sub(now.elapsed()));
    }
}

/// The lights as they should be when nothing plays: as they are known, and a steady first colour where nobody knows.
pub fn at_rest(score: &Score) -> Lights {
    let mut lights = score.lights.clone();
    let steady = Setting { effect: Effect::Static, rainbow: false, ..score.look.clone() };
    for s in live::strips(&score.lights, &score.places) {
        if lights.get(s.id).is_some_and(|l| !l.known) {
            lights.set(s.id, &steady);
        }
    }
    lights
}

const PLAYING: PCWSTR = w!(r"Local\rustyglow-playing");
const STOP: PCWSTR = w!(r"Local\rustyglow-stop-playing");

/// `--play`: the saved live effect, without a window, until the window or the removal asks it to stop.
pub fn run(state_path: &Path) {
    let state = State::load(state_path);
    let Some(preset) = state.playing.and_then(|id| state.panel.get(id)) else { return };
    let Some(motion) = preset.motion.clone() else { return };
    unsafe {
        let alone = CreateMutexW(None, false, PLAYING);
        if alone.is_err() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let Ok(stop) = CreateEventW(None, true, false, STOP) else { return };
        let hw = Hardware::default();
        let asked = |ms| WaitForSingleObject(stop, ms) == WAIT_OBJECT_0;
        // USB may still be waking up after sign-in
        let lights = loop {
            match hw.read() {
                Ok(l) => break l,
                Err(HidError::OtherFamily) => return,
                Err(_) if asked(1000) => return,
                Err(_) => {}
            }
        };
        let mut lights = lights;
        if let Some(last) = &state.lights {
            lights.remember(last);
        }
        let score = Score { look: preset.look.clone(), motion, places: state.panel.places.clone(), lights };
        let rest = at_rest(&score);
        let shared = Shared {
            stop: AtomicBool::new(false),
            score: Mutex::new(score),
            sound: Mutex::new(Sound::default()),
            failed: Mutex::new(None),
            deaf: AtomicBool::new(false),
        };
        // a look that was never set here is not known, so memory could not go back to it
        let ram = state.ram.as_ref().filter(|_| state.ram_on);
        if ram.is_some() {
            let _ = crate::hardware::ram_send(&state.ram_match.look(&live::closest(&preset.look, preset.motion.as_ref().expect("checked above"))), false);
        }
        play(&hw, &shared, || asked(0));
        if let Some(ram) = ram {
            crate::hardware::ram_apply(&state.ram_match.look(ram), false);
        }
        let _ = hw.write(&rest, false);
    }
}

/// Ends a player without a window and waits until it has put the lights back.
pub fn stop_other() {
    unsafe {
        let Ok(stop) = OpenEventW(EVENT_MODIFY_STATE, false, STOP) else { return };
        let _ = SetEvent(stop);
        let _ = CloseHandle(stop);
        // its name is gone when it is
        for _ in 0..60 {
            match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PLAYING) {
                Ok(h) => {
                    let _ = CloseHandle(h);
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return,
            }
        }
    }
}

/// Starts the player without a window.
pub fn leave_one_behind() {
    use std::os::windows::process::CommandExt as _;
    if let Ok(exe) = std::env::current_exe() {
        // DETACHED_PROCESS: it does not go with the window
        let _ = std::process::Command::new(exe).arg("--play").creation_flags(0x0000_0008).spawn();
    }
}
