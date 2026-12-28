//! The window's state and what its controls do. How it looks is `view.rs`.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use glow_core::hid::{self, HidError};
use glow_core::job::Status;
use glow_core::lights::{Kind, LightId, Lights, Maker, Part};
use glow_core::model::{Effect, Rgb, Setting};
use glow_core::store::State;
use glow_core::{board, sys};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::glass::{Glass, Poll};
use crate::hardware::{self, Hardware, Outcome, RamSetup};
use crate::look::{self, Look, Material};
use crate::text::Lang;
use crate::{preview, signin, winlight};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    All,
    Light(LightId),
    Ram,
    /// Whatever Windows' Dynamic Lighting drives.
    Windows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    Hue,
    Saturation,
}

pub struct Notice {
    pub bad: bool,
    pub text: String,
}

pub struct App {
    /// As rustyfiles gave it, and as drawn over the glass or the material.
    base: Look,
    pub look: Look,
    look_path: Option<PathBuf>,
    look_stamp: Option<SystemTime>,
    theme_arg: Option<String>,
    glass: Glass,
    glass_wanted: Option<bool>,

    lang_arg: Option<String>,
    pub lang: Lang,

    hw: Hardware,
    pub lights: Option<Lights>,
    saved: Option<Lights>,
    /// The motherboard's model, as people know it.
    pub model: String,
    pub board_error: Option<HidError>,
    writing: bool,
    write_again: bool,

    state_path: PathBuf,
    pub state: State,
    pub ram: Setting,
    pub ram_info: Status,
    pub ram_setup: RamSetup,
    ram_saved: Option<Setting>,
    /// The user changed the memory's look here. Without it, closing the window never writes to memory.
    ram_edited: bool,

    pub lamps: Vec<String>,
    windows: Setting,

    /// Another lighting program that is running.
    pub other: Option<&'static str>,
    /// The first start asks whether the memory driver may be installed.
    pub asking: bool,
    /// Something is running that the buttons should wait for.
    pub busy: bool,
    pub notice: Option<Notice>,

    pub target: Target,
    /// Settings as the user made them: the controller keeps only the colours an effect uses.
    drafts: HashMap<Target, Setting>,
    pub slot: usize,
    pub hsv: (f32, f32, f32),
    pub hex: Entity<InputState>,
    pub drag: Option<Knob>,
    pub tracks: [Rc<Cell<Bounds<Pixels>>>; 2],
    pub born: Instant,
    _subs: Vec<Subscription>,
}

impl App {
    pub fn new(
        state_path: PathBuf,
        lang_arg: Option<String>,
        theme_arg: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> App {
        let hex = cx.new(|cx| InputState::new(window, cx));
        let subs = vec![
            cx.subscribe_in(&hex, window, |this, hex, e: &InputEvent, window, cx| match e {
                InputEvent::Change if hex.focus_handle(cx).is_focused(window) => {
                    if let Some(c) = Rgb::parse(&hex.read(cx).value()) {
                        // the field keeps the text as typed; the sliders and the lights follow
                        this.hsv = preview::to_hsv(c);
                        let i = this.slot;
                        this.edit(window, cx, |s| s.colors[i] = c);
                    }
                }
                InputEvent::Blur | InputEvent::PressEnter { .. } => this.show_color(window, cx),
                _ => {}
            }),
            cx.observe_window_appearance(window, |this, window, cx| this.read_look(window, cx)),
        ];
        let state = State::load(&state_path);
        if state.restore {
            signin::set(true);
        }
        let mut app = App {
            base: Look::plain(true),
            look: Look::plain(true),
            look_path: look::path(),
            look_stamp: None,
            theme_arg,
            glass: Glass::default(),
            glass_wanted: None,
            lang_arg,
            lang: Lang { hu: false },
            hw: Hardware::default(),
            lights: None,
            saved: None,
            model: sys::board_name().1.split('(').next().unwrap_or_default().trim().to_owned(),
            board_error: None,
            writing: false,
            write_again: false,
            state_path,
            ram: state.ram.clone().unwrap_or_default(),
            ram_saved: state.ram.clone(),
            ram_edited: false,
            asking: !state.asked && !state.ram_on && hardware::ram_setup() == RamSetup::Missing,
            state,
            ram_info: hardware::ram_status().unwrap_or_default(),
            ram_setup: hardware::ram_setup(),
            lamps: Vec::new(),
            windows: winlight::read(),
            other: sys::other_program(),
            busy: true,
            notice: None,
            target: Target::All,
            drafts: HashMap::new(),
            slot: 0,
            hsv: (0., 1., 1.),
            hex,
            drag: None,
            tracks: Default::default(),
            born: Instant::now(),
            _subs: subs,
        };
        app.read_look(window, cx);
        app.load(window, cx);
        app.watch(window, cx);
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = weak.update(cx, |this, _| this.keep_on_close());
            true
        });
        app
    }

    /// Runs something slow off the window's thread, then `done` on it.
    fn slowly<T: Send + 'static>(
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let task = cx.background_executor().spawn(async move { work() });
        cx.spawn_in(window, async move |this, cx| {
            let out = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                done(this, out, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    // ---- the look ----

    fn read_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let system = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        self.look_stamp = look::stamp(&self.look_path);
        let read = self.look_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
        self.base = read.and_then(|raw| Look::parse(&raw, system)).unwrap_or_else(|| {
            Look::plain(match self.theme_arg.as_deref() {
                Some("light") => false,
                Some("dark" | "black") => true,
                _ => system,
            })
        });
        let code = self.state.lang.clone().or_else(|| self.lang_arg.clone()).or_else(|| self.base.language.clone());
        self.lang = Lang::of(code.as_deref().unwrap_or("en"));

        let want = self.base.material == Material::Glass;
        if want {
            Glass::set_look(self.base.glass, false);
        }
        if self.glass_wanted != Some(want) {
            self.glass_wanted = Some(want);
            self.glass.stop();
            self.glass.clear_failure();
            if want && self.glass.start(hwnd_of(window), self.base.dark) {
                self.follow_glass(window, cx);
            }
        }
        self.glass.set_dark(self.base.dark);
        self.draw_look(window, cx);
    }

    fn draw_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.glass.shown();
        self.look = self.base.drawn(shown);
        self.look.apply(shown, window, cx);
        cx.notify();
    }

    /// The engine starts on a thread of its own: the window turns transparent once it has drawn.
    fn follow_glass(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let generation = self.glass.generation();
        cx.spawn_in(window, async move |this, cx| {
            let mut wait = 50;
            loop {
                cx.background_executor().timer(Duration::from_millis(wait)).await;
                let next = this.update_in(cx, |this, window, cx| match this.glass.poll(generation) {
                    Poll::Stop => None,
                    Poll::Starting => Some(50),
                    Poll::Running { first } => {
                        if first {
                            this.draw_look(window, cx);
                        }
                        Some(500)
                    }
                    Poll::Failed => {
                        // a transparent window's accent stays on until it was opaque once
                        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                        this.draw_look(window, cx);
                        None
                    }
                });
                match next {
                    Ok(Some(ms)) => wait = ms,
                    _ => break,
                }
            }
        })
        .detach();
    }

    /// One timer: the preview's frames while something moves, and once a second a look at what may have changed outside.
    fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut last = Instant::now();
            loop {
                let Ok(moving) = this.update_in(cx, |this, window, cx| {
                    let moving = window.is_window_active() && this.setting().effect.moves();
                    if moving {
                        cx.notify();
                    }
                    if last.elapsed() > Duration::from_secs(1) {
                        last = Instant::now();
                        this.look_path = this.look_path.take().or_else(look::path);
                        if look::stamp(&this.look_path) != this.look_stamp {
                            this.read_look(window, cx);
                        }
                    }
                    moving
                }) else {
                    break;
                };
                cx.background_executor().timer(Duration::from_millis(if moving { 40 } else { 300 })).await;
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let running = cx.background_executor().spawn(async { sys::other_program() }).await;
                if this.update(cx, |this, _| this.other = running).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    // ---- what the controls change ----

    pub fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        let hw = self.hw.clone();
        Self::slowly(window, cx, move || (hw.read(), hid::dynamic_lighting()), |this, (read, lamps), window, cx| {
            this.busy = false;
            this.lamps = lamps;
            match read {
                Ok(mut lights) => {
                    if let Some(last) = &this.state.lights {
                        lights.remember(last);
                    }
                    this.board_error = None;
                    this.saved = Some(lights.clone());
                    this.lights = Some(lights);
                }
                Err(e) => {
                    this.board_error = Some(e);
                    this.lights = None;
                    if matches!(this.target, Target::All | Target::Light(_)) {
                        this.target = if this.lamps.is_empty() { Target::Ram } else { Target::Windows };
                    }
                }
            }
            this.drafts.clear();
            this.show_color(window, cx);
        });
    }

    pub fn setting(&self) -> Setting {
        self.setting_of(self.target)
    }

    pub fn setting_of(&self, t: Target) -> Setting {
        if let Some(s) = self.drafts.get(&t) {
            return s.clone();
        }
        match (t, &self.lights) {
            (Target::Ram, _) => self.ram.clone(),
            (Target::Windows, _) => self.windows.clone(),
            (Target::All, Some(l)) => l.main().and_then(|id| l.get(id)).map(|l| l.setting.clone()).unwrap_or_default(),
            (Target::Light(id), Some(l)) => l.get(id).map(|l| l.setting.clone()).unwrap_or_default(),
            _ => Setting::default(),
        }
    }

    /// The light the controls speak of, and the controller it is on.
    fn chosen(&self) -> Option<(&Part, LightId)> {
        let l = self.lights.as_ref()?;
        let id = match self.target {
            Target::All => l.main()?,
            Target::Light(id) => id,
            _ => return None,
        };
        Some((l.part(id)?, id))
    }

    pub fn effects(&self) -> Vec<Effect> {
        match (self.target, self.chosen()) {
            (Target::Windows, _) => winlight::EFFECTS.to_vec(),
            (Target::Light(_), Some((p, id))) => {
                let l = &p.lights[id.light];
                // one colour for the whole strip: nothing can run along it, though this controller does not say so
                let plain = p.maker == Maker::Msi && l.kind == Kind::Rgb;
                l.effects.iter().copied().filter(|e| !plain || matches!(e, Effect::Static | Effect::Breathing | Effect::Off)).collect()
            }
            (_, Some((p, id))) => p.lights[id.light].effects.clone(),
            _ => Effect::ALL.to_vec(),
        }
    }

    /// How many colours this effect takes here.
    pub fn colors(&self, e: Effect) -> usize {
        let most = match self.target {
            Target::Windows => 1,
            _ => self.chosen().map_or(usize::MAX, |(p, _)| p.colors.into()),
        };
        e.max_colors().min(most)
    }

    /// The effect only comes in the controller's own colours here.
    pub fn own_colors(&self, e: Effect) -> bool {
        self.chosen().is_some_and(|(p, _)| p.rainbow_only.contains(&e))
    }

    pub fn has_speed(&self) -> bool {
        self.chosen().is_none_or(|(p, _)| p.speeds)
    }

    /// A controller of a family rustyglow was not tried on yet.
    pub fn untried(&self) -> Option<&'static str> {
        self.lights.as_ref()?.parts.iter().map(|p| p.maker).find(|m| !m.tried()).map(Maker::name)
    }

    pub fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut Setting)) {
        let mut s = self.setting();
        change(&mut s);
        self.notice = None;
        match self.target {
            Target::All => {
                self.drafts.clear();
                if let Some(l) = &mut self.lights {
                    l.set_all(&s);
                }
                if self.state.ram_on {
                    self.ram = s.clone();
                    self.ram_edited = true;
                }
            }
            Target::Light(id) => {
                self.drafts.remove(&Target::All);
                if let Some(l) = &mut self.lights {
                    l.set(id, &s);
                }
            }
            Target::Ram => {
                self.ram = s.clone();
                self.ram_edited = true;
            }
            Target::Windows => {
                self.windows = s.clone();
                winlight::write(&s);
            }
        }
        self.drafts.insert(self.target, s);
        if matches!(self.target, Target::All | Target::Light(_)) {
            self.push(window, cx);
        }
        cx.notify();
    }

    /// Shows the look on the lights at once. The controller takes about 90 ms for a state, so while one is on its way
    /// the changes gather and only the latest goes next.
    fn push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing {
            self.write_again = true;
            return;
        }
        let Some(lights) = self.lights.clone() else { return };
        self.writing = true;
        let hw = self.hw.clone();
        Self::slowly(window, cx, move || hw.write(&lights, false), |this, r, window, cx| {
            this.writing = false;
            if let Err(e) = r {
                this.write_again = false;
                this.fail(this.lang.hid(e));
            } else if std::mem::take(&mut this.write_again) {
                this.push(window, cx);
            }
        });
    }

    fn fail(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice { bad: true, text: text.into() });
    }

    pub fn choose(&mut self, t: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.target = t;
        self.slot = 0;
        self.show_color(window, cx);
        cx.notify();
    }

    pub fn choose_slot(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.slot = i;
        self.show_color(window, cx);
        cx.notify();
    }

    pub fn add_color(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.setting();
        let n = s.colors.len();
        if n < self.colors(s.effect) {
            let next = preview::hsv(self.hsv.0 + 90., self.hsv.1.max(0.6), 1.);
            self.edit(window, cx, |s| s.colors.push(next));
            self.choose_slot(n, window, cx);
        }
    }

    pub fn remove_color(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let i = self.slot;
        if self.setting().colors.len() > 1 {
            self.edit(window, cx, |s| {
                s.colors.remove(i.min(s.colors.len() - 1));
            });
            self.choose_slot(i.saturating_sub(1), window, cx);
        }
    }

    /// The controls follow the chosen colour.
    fn show_color(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let colors = self.setting().colors;
        self.slot = self.slot.min(colors.len().saturating_sub(1));
        let c = colors.get(self.slot).copied().unwrap_or_default();
        let (h, s, v) = preview::to_hsv(c);
        // grey has no hue and black no saturation: the sliders stay where they were
        self.hsv = (if s == 0. || v == 0. { self.hsv.0 } else { h }, if v == 0. { self.hsv.1 } else { s }, v);
        self.hex.update(cx, |i, cx| i.set_value(c.hex(), window, cx));
    }

    pub fn pick(&mut self, c: Rgb, window: &mut Window, cx: &mut Context<Self>) {
        let i = self.slot;
        self.edit(window, cx, |s| s.colors[i] = c);
        self.show_color(window, cx);
    }

    pub fn turn(&mut self, knob: Knob, value: f32, window: &mut Window, cx: &mut Context<Self>) {
        let value = value.clamp(0., 1.);
        match knob {
            Knob::Hue => self.hsv.0 = (value * 360.).min(359.9),
            Knob::Saturation => self.hsv.1 = value,
        }
        let (h, s, v) = self.hsv;
        // brightness has a control of its own, so a colour is picked at its full strength
        let v = if v == 0. { 1. } else { v };
        self.hsv.2 = v;
        let (i, c) = (self.slot, preview::hsv(h, s, v));
        self.edit(window, cx, |x| x.colors[i] = c);
        self.hex.update(cx, |x, cx| x.set_value(c.hex(), window, cx));
    }

    pub fn drag_to(&mut self, x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        let Some(knob) = self.drag else { return };
        let b = self.tracks[knob as usize].get();
        if b.size.width > px(0.) {
            self.turn(knob, (x - b.origin.x) / b.size.width, window, cx);
        }
    }

    pub fn set_leds(&mut self, id: LightId, n: i32, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(l) = &mut self.lights {
            l.set_leds(id, n.clamp(1, 240) as u8);
            self.push(window, cx);
            cx.notify();
        }
    }

    // ---- keeping it ----

    fn board_changed(&self) -> bool {
        self.lights.is_some() && self.lights != self.saved
    }

    fn ram_changed(&self) -> bool {
        self.state.ram_on && self.ram_setup != RamSetup::Missing && self.ram_saved.as_ref() != Some(&self.ram)
    }

    pub fn changed(&self) -> bool {
        self.board_changed() || self.ram_changed()
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.notice = None;
        let hw = self.hw.clone();
        let lights = self.lights.clone().filter(|_| self.board_changed());
        let ram = self.ram_changed().then(|| self.ram.clone());
        let sent = (lights.clone(), ram.clone());
        let work = move || {
            (lights.map(|l| hw.write(&l, true)), ram.map(|r| hardware::ram_apply(&r, true)))
        };
        Self::slowly(window, cx, work, move |this, (board, ram), _, _| {
            this.busy = false;
            match board {
                Some(Ok(())) => {
                    this.state.lights = sent.0.clone();
                    this.saved = sent.0;
                }
                Some(Err(e)) => this.fail(this.lang.hid(e)),
                None => {}
            }
            if let Some(status) = ram {
                match &status.error {
                    None => {
                        this.ram_edited = this.ram_edited && sent.1.as_ref() != Some(&this.ram);
                        this.ram_saved = sent.1.clone();
                        this.state.ram = sent.1;
                        this.ram_info = status;
                    }
                    Some(e) => {
                        let text = this.lang.ram(e);
                        this.fail(text);
                    }
                }
            }
            this.store();
            if this.notice.is_none() {
                let forgets = this.lights.as_ref().is_some_and(|l| l.parts.iter().any(|p| !p.saves));
                let text = if forgets && !this.state.restore {
                    this.lang.t(
                        "Saved. This controller may forget it without power: then turn on “Restore at sign-in”.",
                        "Elmentve. Ez a vezérlő áram nélkül elfelejtheti: akkor kapcsold be a „Betöltés belépéskor” opciót.",
                    )
                } else {
                    this.lang.t("Saved in the hardware. You can close the window.", "Elmentve a hardverbe. Bezárhatod az ablakot.")
                };
                this.notice = Some(Notice { bad: false, text: text.into() });
            }
        });
    }

    fn store(&mut self) {
        if self.state.save(&self.state_path).is_err() {
            self.fail(self.lang.t("The settings file could not be written.", "A beállításfájl nem írható."));
        }
    }

    pub fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // a controller that cannot be read never said what it showed before the first change
        let lost = matches!((&self.lights, &self.saved), (Some(now), Some(then))
            if now.iter().zip(then.iter()).any(|((_, n), (_, t))| n.known && !t.known));
        self.lights = self.saved.clone();
        if let Some(r) = &self.ram_saved {
            self.ram = r.clone();
        }
        self.ram_edited = false;
        self.drafts.clear();
        self.notice = None;
        if lost {
            self.fail(self.lang.t(
                "This controller cannot tell what it showed before, so that look cannot be put back.",
                "Ez a vezérlő nem árulja el, mit mutatott korábban, ezért azt nem lehet visszaállítani.",
            ));
        }
        self.push(window, cx);
        self.show_color(window, cx);
        cx.notify();
    }

    /// What is lit when the window closes is what stays, as with Mystic Light.
    fn keep_on_close(&mut self) {
        if let Some(l) = self.lights.clone().filter(|_| self.board_changed())
            && self.hw.write(&l, true).is_ok()
        {
            self.state.lights = Some(l);
        }
        if self.ram_edited && self.ram_changed() && self.other.is_none() && hardware::ram_send(&self.ram, true).is_ok() {
            self.state.ram = Some(self.ram.clone());
        }
        let _ = self.state.save(&self.state_path);
    }

    pub fn blink(&mut self, id: LightId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lights) = self.lights.clone() else { return };
        self.busy = true;
        let hw = self.hw.clone();
        Self::slowly(window, cx, move || hw.blink(&lights, id), |this, r, _, _| {
            this.busy = false;
            if let Err(e) = r {
                this.fail(this.lang.hid(e));
            }
        });
    }

    pub fn set_restore(&mut self, on: bool, cx: &mut Context<Self>) {
        self.state.restore = on && signin::set(true);
        if !on {
            signin::set(false);
        }
        if self.state.lights.is_none() {
            self.state.lights = self.saved.clone();
        }
        self.store();
        cx.notify();
    }

    pub fn switch_language(&mut self, cx: &mut Context<Self>) {
        self.lang.hu = !self.lang.hu;
        self.state.lang = Some(if self.lang.hu { "hu" } else { "en" }.into());
        self.store();
        cx.notify();
    }

    // ---- what needs administrator rights ----

    fn outcome(&mut self, o: Outcome) -> bool {
        let l = self.lang;
        match o {
            Outcome::Done => return true,
            Outcome::Declined => self.fail(l.t("Windows' permission was not given.", "Nem kaptam engedélyt a Windowstól.")),
            Outcome::NeedsRestart => self.fail(l.t(
                "The driver is installed. Restart Windows to use it.",
                "A driver telepítve. Indítsd újra a Windowst a használatához.",
            )),
            Outcome::Driver => self.fail(l.t("The PawnIO driver could not be installed.", "A PawnIO driver nem települt.")),
            Outcome::Failed => self.fail(l.t("The helper program failed.", "A segédprogram hibával leállt.")),
        }
        o == Outcome::NeedsRestart
    }

    /// The answer to the first start's question. It is asked once; the memory page keeps the button.
    pub fn answer(&mut self, install: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = false;
        self.state.asked = true;
        self.store();
        if install {
            self.install_ram(window, cx);
        }
        cx.notify();
    }

    /// Board name and USB ids of the lighting controllers, for a report about a board that does not work.
    pub fn copy_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Self::slowly(window, cx, board::report, |this, text, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            let text = this.lang.t("Copied. It holds no serial numbers.", "Vágólapra másolva. Sorozatszám nincs benne.");
            this.notice = Some(Notice { bad: false, text: text.into() });
        });
    }

    pub fn install_ram(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.notice = None;
        let work = || (hardware::elevated("install"), hardware::ram_setup(), hardware::ram_status());
        Self::slowly(window, cx, work, |this, (o, setup, status), _, _| {
            this.busy = false;
            this.ram_setup = setup;
            if this.outcome(o) {
                this.state.ram_on = true;
                this.ram_info = status.unwrap_or_default();
                this.store();
            }
        });
    }

    pub fn remove_ram(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.notice = None;
        Self::slowly(window, cx, || (hardware::elevated("uninstall"), hardware::ram_setup()), |this, (o, setup), _, _| {
            this.busy = false;
            this.ram_setup = setup;
            if this.outcome(o) {
                this.state.ram_on = false;
                this.ram_info = Status::default();
                this.store();
            }
        });
    }

    pub fn stop_mystic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.notice = None;
        Self::slowly(window, cx, || (hardware::elevated("stop-mystic"), sys::other_program()), |this, (o, on), window, cx| {
            this.busy = false;
            this.other = on;
            if this.outcome(o) {
                this.load(window, cx);
            }
        });
    }
}

fn hwnd_of(window: &Window) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}
