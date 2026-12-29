//! The window's state and what its controls do. How it looks is `view.rs`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use glow_core::hid::{self, HidError};
use glow_core::job::Status;
use glow_core::lights::{Kind, LightId, Lights, Maker, Part};
use glow_core::live::{self, Motion, Place};
use glow_core::matching::Match;
use glow_core::model::{Effect, MAX_COLORS, Rgb, Setting};
use glow_core::presets::{Group, Preset, Ready};
use glow_core::sound::Sound;
use glow_core::store::{State, View};
use glow_core::{board, preview, sys};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::glass::{Glass, Poll};
use crate::hardware::{self, Hardware, Outcome, RamSetup};
use crate::look::{self, Look, Material};
use crate::player::{self, Player, Score};
use crate::text::Lang;
use crate::{signin, winlight};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// The Custom Panel's page.
    Custom,
    All,
    Light(LightId),
    Ram,
    /// Whatever Windows' Dynamic Lighting drives.
    Windows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Knob {
    Hue,
    Saturation,
    /// One of HyperGlass' five values.
    Glass(usize),
    /// Red, green or blue of the patch that is being matched.
    Tune(usize),
}

/// The parts of the Custom Panel's page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Edit,
    Library,
    Places,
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
    /// What memory shows now, saved or not. `None`: nobody knows.
    ram_lit: Option<Setting>,
    ram_writing: bool,
    /// The patch all lights show while memory's colours are matched to the others.
    pub tuning: Option<usize>,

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
    pub tracks: RefCell<HashMap<Knob, Rc<Cell<Bounds<Pixels>>>>>,

    /// The settings page is open instead of the lights.
    pub settings: bool,
    pub tab: Tab,
    /// The preset on the Custom Panel's page.
    pub selected: Option<u64>,
    pub renaming: Option<u64>,
    /// Asked to delete this one; the next click does it.
    pub deleting: Option<u64>,
    pub panel_scroll: ScrollHandle,
    /// `None`: all groups.
    pub group: Option<Group>,
    pub rename: Entity<InputState>,
    pub find: Entity<InputState>,
    pub title: Entity<InputState>,
    pub accent: Entity<InputState>,
    /// The live effect that plays. Its preset is `state.playing`.
    pub player: Option<Player>,
    /// Something in `state` changed that is not on the disk yet.
    unstored: bool,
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
        let [rename, find, title, accent] = std::array::from_fn(|_| cx.new(|cx| InputState::new(window, cx)));
        let subs = vec![
            cx.subscribe_in(&rename, window, |this, _, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    this.end_rename(cx);
                }
            }),
            cx.subscribe_in(&find, window, |_, _, _: &InputEvent, _, cx| cx.notify()),
            cx.subscribe_in(&title, window, |this, input, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::Change) && input.focus_handle(cx).is_focused(window) {
                    this.state.panel.name = input.read(cx).value().trim().chars().take(40).collect();
                    this.keep(cx);
                }
            }),
            cx.subscribe_in(&accent, window, |this, input, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::Change)
                    && input.focus_handle(cx).is_focused(window)
                    && let Some(c) = Rgb::parse(&input.read(cx).value())
                {
                    this.set_view(window, cx, |v| v.accent = Some(c));
                }
            }),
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
            lang: Lang::En,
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
            // a live effect that was playing left another look on it
            ram_lit: state.ram.as_ref().filter(|_| state.playing.is_none()).map(|r| state.ram_saved_match.look(r)),
            ram_writing: false,
            tuning: None,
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
            settings: false,
            tab: Tab::Edit,
            selected: None,
            renaming: None,
            deleting: None,
            panel_scroll: ScrollHandle::new(),
            group: None,
            rename,
            find,
            title,
            accent,
            player: None,
            unstored: false,
            born: Instant::now(),
            _subs: subs,
        };
        let name = app.state.panel.name.clone();
        app.title.update(cx, |i, cx| i.set_value(name, window, cx));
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
        }).with(&self.state.view);
        let code = self.state.lang.clone().or_else(|| self.lang_arg.clone()).or_else(|| self.base.language.clone());
        self.lang = Lang::of(&code.or_else(Lang::of_system).unwrap_or_default());
        // Use a Korean-capable Windows font unless the host chose a custom font.
        if self.lang == Lang::Ko && self.base.font.as_deref().is_none_or(|font| font == "Segoe UI Variable Text") {
            self.base.font = Some("Malgun Gothic".into());
        }
        let (find, title) = (self.lang.t("Search presets", "Preset keresése", "Ön ayar ara", "프리셋 검색"), self.panel_word());
        self.find.update(cx, |i, cx| i.set_placeholder(find, window, cx));
        self.title.update(cx, |i, cx| i.set_placeholder(title, window, cx));
        if !self.accent.focus_handle(cx).is_focused(window) {
            let c = self.state.view.accent.unwrap_or_else(|| look::plain_rgb(self.base.accent));
            self.accent.update(cx, |i, cx| i.set_value(c.hex(), window, cx));
        }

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
                    let panel = this.state.panel.on && !this.state.panel.still && this.state.panel.presets.iter().any(|p| p.shown);
                    let library = this.target == Target::Custom && !this.settings;
                    let moving = window.is_window_active() && (panel || library || (!this.settings && this.setting().effect.moves()));
                    if moving {
                        cx.notify();
                    }
                    if last.elapsed() > Duration::from_secs(1) {
                        last = Instant::now();
                        if this.unstored {
                            this.store();
                        }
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
        if self.player.is_some() && self.lights.is_some() {
            // the controller would tell of the effect, not of the look under it
            return;
        }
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
            match this.state.playing.filter(|id| this.state.keep_playing && this.state.panel.get(*id).is_some()) {
                Some(id) => this.play(id, window, cx),
                // ended the hard way in the middle of an effect: the look under it comes back now
                None if this.state.playing.take().is_some() => this.push(window, cx),
                None => {}
            }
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
            (Target::Custom, _) => self.preset().map(|p| p.look.clone()).unwrap_or_default(),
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
            Target::Custom if self.motion().is_none() => l.main()?,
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
            Target::Custom if self.motion().is_some() => MAX_COLORS,
            _ => self.chosen().map_or(usize::MAX, |(p, _)| p.colors.into()),
        };
        e.max_colors().min(most)
    }

    /// The effect only comes in the controller's own colours here.
    pub fn own_colors(&self, e: Effect) -> bool {
        self.chosen().is_some_and(|(p, _)| p.rainbow_only.contains(&e))
    }

    pub fn has_speed(&self) -> bool {
        match self.motion() {
            Some(m) => m.show.has_speed(),
            None => self.chosen().is_none_or(|(p, _)| p.speeds),
        }
    }

    /// A controller of a family rustyglow was not tried on yet.
    pub fn untried(&self) -> Option<&'static str> {
        self.lights.as_ref()?.parts.iter().map(|p| p.maker).find(|m| !m.tried()).map(Maker::name)
    }

    pub fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut Setting)) {
        self.tune(None, window, cx);
        let mut s = self.setting();
        change(&mut s);
        self.notice = None;
        if self.target == Target::Custom {
            self.edit_preset(window, cx, |p| p.look = s);
            return;
        }
        if matches!(self.target, Target::All | Target::Light(_)) {
            self.stop_playing(window, cx);
        }
        match self.target {
            Target::Custom => {}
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
                self.push_ram(window, cx);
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
        self.push_ram(window, cx);
        if self.writing {
            self.write_again = true;
            return;
        }
        let Some(lights) = self.lights.clone() else { return };
        if self.player.is_some() {
            // shown when the effect ends
            return self.pass_on();
        }
        // a look nobody knows could not be put back
        let lights = match self.tuning.filter(|_| lights.iter().all(|(_, l)| l.known)) {
            Some(i) => {
                let mut all = lights;
                all.set_all(&Match::patch(i));
                all
            }
            None => lights,
        };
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

    /// Memory follows what is set as well, about five times a second. Only saving writes to its flash.
    fn push_ram(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // a look that was never set here is not known, so there would be nothing to go back to after a live effect
        let known = self.ram_edited || self.ram_saved.is_some();
        if self.ram_writing || !known || !self.state.ram_on || self.ram_setup == RamSetup::Missing || self.other.is_some() {
            return;
        }
        let want = self.state.ram_match.look(&self.ram_now());
        if self.ram_lit.as_ref() == Some(&want) {
            return;
        }
        self.ram_writing = true;
        let sent = want.clone();
        Self::slowly(window, cx, move || hardware::ram_apply(&want, false), move |this, status, window, cx| {
            this.ram_writing = false;
            match &status.error {
                None => {
                    this.ram_lit = Some(sent);
                    this.ram_info = status;
                    this.push_ram(window, cx);
                }
                Some(e) => {
                    let text = this.lang.ram(e);
                    this.fail(text);
                }
            }
        });
    }

    /// What memory should show: its own look, or its closest effect to the live one.
    fn ram_now(&self) -> Setting {
        if let Some(i) = self.tuning {
            return Match::patch(i);
        }
        let playing = self.state.playing.filter(|_| self.player.is_some()).and_then(|id| self.state.panel.get(id));
        match playing.and_then(|p| Some((p, p.motion.as_ref()?))) {
            Some((p, m)) => live::closest(&p.look, m),
            None => self.ram.clone(),
        }
    }

    fn fail(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice { bad: true, text: text.into() });
    }

    pub fn choose(&mut self, t: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.tune(None, window, cx);
        self.target = t;
        self.settings = false;
        self.deleting = None;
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
            Knob::Glass(i) => {
                let mut g = self.base.glass.map(|n| n.round() as u8);
                g[i] = (value * 100.).round() as u8;
                return self.set_view(window, cx, |v| v.glass = Some(g));
            }
            Knob::Tune(i) => {
                let Some(patch) = self.tuning else { return };
                self.state.ram_match.row_mut(patch)[i] = (value * 255.).round() as u8;
                self.ram_edited = true;
                self.push_ram(window, cx);
                return self.keep(cx);
            }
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
        let Some(b) = self.tracks.borrow().get(&knob).map(|b| b.get()) else { return };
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
        self.state.ram_on && self.ram_setup != RamSetup::Missing
            && (self.ram_saved.as_ref() != Some(&self.ram) || self.state.ram_match != self.state.ram_saved_match)
    }

    /// Whether there is a look to go back to after matching.
    pub fn can_tune(&self) -> bool {
        self.ram_edited || self.ram_saved.is_some()
    }

    /// Shows a patch on all lights to compare them, or ends that.
    pub fn tune(&mut self, patch: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if self.tuning == patch {
            return;
        }
        if patch.is_some() {
            self.stop_playing(window, cx);
        }
        self.tuning = patch;
        self.push(window, cx);
        cx.notify();
    }

    pub fn reset_match(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.ram_match = Match::default();
        self.ram_edited = true;
        self.push_ram(window, cx);
        self.keep(cx);
    }

    pub fn changed(&self) -> bool {
        self.board_changed() || self.ram_changed()
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tune(None, window, cx);
        self.busy = true;
        self.notice = None;
        let hw = self.hw.clone();
        let lights = self.lights.clone().filter(|_| self.board_changed());
        let ram = self.ram_changed().then(|| self.ram.clone());
        let matched = self.state.ram_match;
        let sent = (lights.clone(), ram.clone());
        let work = move || {
            (lights.map(|l| hw.write(&l, true)), ram.map(|r| hardware::ram_apply(&matched.look(&r), true)))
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
                        this.ram_edited = this.ram_edited && (sent.1.as_ref() != Some(&this.ram) || this.state.ram_match != matched);
                        this.state.ram_saved_match = matched;
                        this.ram_saved = sent.1.clone();
                        this.ram_lit = sent.1.as_ref().map(|r| matched.look(r));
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
                    this.lang.t("Saved. This controller may forget it without power: then turn on “Restore at sign-in”.", "Elmentve. Ez a vezérlő áram nélkül elfelejtheti: akkor kapcsold be a „Betöltés belépéskor” opciót.", "Kaydedildi. Bu denetleyici elektriksiz kalınca unutabilir: o zaman “Oturum açılışında geri yükle” seçeneğini açın.", "저장했습니다. 전원이 차단되면 이 컨트롤러의 설정이 초기화될 수 있습니다. 이 경우 \"로그인 시 복원\"을 켜세요.")
                } else {
                    this.lang.t("Saved in the hardware. You can close the window.", "Elmentve a hardverbe. Bezárhatod az ablakot.", "Donanıma kaydedildi. Pencereyi kapatabilirsiniz.", "하드웨어에 저장했습니다. 창을 닫아도 됩니다.")
                };
                this.notice = Some(Notice { bad: false, text: text.into() });
            }
        });
    }

    fn store(&mut self) {
        self.unstored = false;
        if self.state.save(&self.state_path).is_err() {
            self.fail(self.lang.t("The settings file could not be written.", "A beállításfájl nem írható.", "Ayar dosyası yazılamadı.", "설정 파일을 저장할 수 없습니다."));
        }
    }

    pub fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_playing(window, cx);
        // a controller that cannot be read never said what it showed before the first change
        let lost = matches!((&self.lights, &self.saved), (Some(now), Some(then))
            if now.iter().zip(then.iter()).any(|((_, n), (_, t))| n.known && !t.known));
        self.lights = self.saved.clone();
        self.tuning = None;
        if let Some(r) = &self.ram_saved {
            self.ram = r.clone();
            self.state.ram_match = self.state.ram_saved_match;
        }
        self.ram_edited = false;
        self.drafts.clear();
        self.notice = None;
        if lost {
            self.fail(self.lang.t("This controller cannot tell what it showed before, so that look cannot be put back.", "Ez a vezérlő nem árulja el, mit mutatott korábban, ezért azt nem lehet visszaállítani.", "Bu denetleyici önceden ne gösterdiğini söyleyemiyor, bu yüzden o görünüm geri getirilemez.", "이 컨트롤러는 이전 조명 상태를 확인할 수 없어 해당 상태로 복원할 수 없습니다."));
        }
        self.push(window, cx);
        self.show_color(window, cx);
        cx.notify();
    }

    /// What is lit when the window closes is what stays, as with Mystic Light. A live effect cannot stay by itself: the look
    /// under it comes back, or a player without a window takes over.
    fn keep_on_close(&mut self) {
        let playing = self.player.take().is_some();
        let tuning = self.tuning.take().is_some();
        let changed = self.board_changed();
        if let Some(l) = if playing { self.at_rest() } else { self.lights.clone() }
            && (playing || tuning || changed)
            && self.hw.write(&l, changed).is_ok()
            && changed
        {
            self.state.lights = Some(l);
        }
        let go_on = playing && self.state.keep_playing;
        if self.ram_edited && self.ram_changed() && self.other.is_none() {
            if hardware::ram_send(&self.state.ram_match.look(&self.ram), true).is_ok() {
                self.state.ram = Some(self.ram.clone());
                self.state.ram_saved_match = self.state.ram_match;
            }
        } else if let Some(r) = self.ram_saved.as_ref().map(|r| self.state.ram_saved_match.look(r))
            && !go_on
            && (self.ram_writing || self.ram_lit.as_ref() != Some(&r))
            && self.state.ram_on
            && self.ram_setup != RamSetup::Missing
            && self.other.is_none()
        {
            let _ = hardware::ram_send(&r, false);
        }
        if !go_on {
            self.state.playing = None;
        }
        if self.state.save(&self.state_path).is_ok() && go_on {
            player::leave_one_behind();
        }
    }

    // ---- presets and live effects ----

    /// The Custom Panel's name when the user gave it none.
    pub fn panel_word(&self) -> &'static str {
        self.lang.t("Custom Panel", "Egyéni panel", "Özel panel", "사용자 지정 패널")
    }

    pub fn preset(&self) -> Option<&Preset> {
        self.state.panel.get(self.selected?)
    }

    /// The live effect the controls speak of.
    pub fn motion(&self) -> Option<&Motion> {
        self.preset().filter(|_| self.target == Target::Custom)?.motion.as_ref()
    }

    pub fn name_of(&self, p: &Preset) -> String {
        if p.name.is_empty() { p.ready().map(|r| self.lang.ready(r)).unwrap_or("–").to_owned() } else { p.name.clone() }
    }

    /// The sound as the lights hear it, or a made-up tune while they do not.
    pub fn sound_for(&self, id: Option<u64>, t: f32) -> Sound {
        match &self.player {
            Some(p) if id.is_some() && id == self.state.playing => p.sound(),
            _ => Sound::demo(t),
        }
    }

    /// Something in the settings file changed: it is written within a second, not on every step of a slider.
    fn keep(&mut self, cx: &mut Context<Self>) {
        self.unstored = true;
        cx.notify();
    }

    fn score(&self) -> Option<Score> {
        let p = self.state.panel.get(self.state.playing?)?;
        let (look, motion) = (p.look.clone(), p.motion.clone()?);
        Some(Score { look, motion, places: self.state.panel.places.clone(), lights: self.lights.clone()? })
    }

    fn at_rest(&self) -> Option<Lights> {
        self.score().map(|s| player::at_rest(&s)).or_else(|| self.lights.clone())
    }

    /// The player follows what was changed here.
    fn pass_on(&self) {
        if let (Some(p), Some(s)) = (&self.player, self.score()) {
            p.change(s);
        }
    }

    /// One click on a preset.
    pub fn use_preset(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(id);
        self.tab = Tab::Edit;
        self.notice = None;
        self.choose(Target::Custom, window, cx);
        self.play(id, window, cx);
    }

    fn play(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.state.panel.get(id).cloned() else { return };
        if p.motion.is_none() {
            self.stop_playing(window, cx);
            self.drafts.clear();
            if let Some(l) = &mut self.lights {
                p.put_on(l);
            }
            if self.state.ram_on {
                self.ram = p.look.clone();
                self.ram_edited = true;
            }
            self.push(window, cx);
            return;
        }
        let Some(lights) = &self.lights else { return };
        if live::strips(lights, &self.state.panel.places).is_empty() {
            self.fail(self.lang.t(
                "No light here can show a live effect. Look at “Lights in the case”.",
                "Itt egyik fény sem tud élő effektet mutatni. Nézd meg a „Fények a házban” részt.",
                "Buradaki hiçbir ışık canlı efekt gösteremez. “Kasadaki ışıklar” bölümüne bakın.", "실시간 효과를 지원하는 조명이 없습니다. \"케이스 내부 조명\"을 확인하세요."));
            return;
        }
        if self.state.lights.is_none() {
            // what to go back to, should this program be ended the hard way
            self.state.lights = self.saved.clone();
        }
        self.state.playing = Some(id);
        if let Some(score) = self.score() {
            match &self.player {
                Some(player) => player.change(score),
                None => self.player = Some(Player::start(self.hw.clone(), score)),
            }
        }
        self.push_ram(window, cx);
        self.keep(cx);
    }

    /// Ends the live effect; the look under it comes back.
    pub fn stop_playing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.player.is_none() {
            return;
        }
        self.lights = self.at_rest();
        self.player = None;
        self.state.playing = None;
        self.push(window, cx);
        self.keep(cx);
    }

    /// Changes the preset on the page; the lights follow.
    pub fn edit_preset(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut Preset)) {
        let Some(id) = self.selected else { return };
        let Some(p) = self.state.panel.get_mut(id) else { return };
        let was = p.look.clone();
        change(p);
        if p.look != was {
            // one look for all from now on
            p.each.clear();
        }
        if let Some(m) = &p.motion {
            debug_assert!(m.is_valid());
        }
        self.play(id, window, cx);
        self.keep(cx);
    }

    pub fn edit_motion(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut Motion)) {
        self.edit_preset(window, cx, |p| {
            if let Some(m) = &mut p.motion {
                change(m);
            }
        });
    }

    pub fn open_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = Tab::Library;
        self.choose(Target::Custom, window, cx);
    }

    /// An effect of the controller's, or one of ours, for the preset on the page.
    pub fn set_show(&mut self, motion: Option<Motion>, effect: Effect, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_preset(window, cx, |p| {
            p.look.effect = effect;
            p.motion = motion;
        });
        self.show_color(window, cx);
    }

    /// The + button: what is set now becomes a preset, ready to be named.
    pub fn save_as_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let word = self.lang.t("Preset", "Preset", "Ön ayar", "프리셋");
        let name = self.state.panel.free_name(word);
        let new = match self.preset().filter(|_| self.target == Target::Custom) {
            Some(p) => Preset { from: None, name, shown: true, ..p.clone() },
            None => {
                let look = self.setting();
                let mine = matches!(self.target, Target::All | Target::Light(_));
                let each = self.lights.iter().flat_map(|l| l.iter()).filter(|(_, l)| mine && l.known && l.setting != look);
                let each = each.map(|(_, l)| (l.name.clone(), l.setting.clone())).collect();
                Preset { id: 0, from: None, name, shown: true, look, each, motion: None }
            }
        };
        let id = self.state.panel.add(new);
        self.selected = Some(id);
        self.tab = Tab::Edit;
        self.choose(Target::Custom, window, cx);
        if self.player.is_some() {
            self.play(id, window, cx);
        }
        self.begin_rename(id, window, cx);
        self.keep(cx);
    }

    pub fn begin_rename(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.state.panel.get(id).map(|p| self.name_of(p)) else { return };
        self.renaming = Some(id);
        if let Some(i) = self.state.panel.presets.iter().filter(|p| p.shown).position(|p| p.id == id) {
            self.panel_scroll.scroll_to_item(i);
        }
        self.rename.update(cx, |i, cx| {
            i.set_value(name, window, cx);
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        cx.notify();
    }

    fn end_rename(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.renaming.take() else { return };
        let name: String = self.rename.read(cx).value().trim().chars().take(40).collect();
        let same = self.state.panel.get(id).is_some_and(|p| self.name_of(p) == name);
        if let Some(p) = self.state.panel.get_mut(id).filter(|p| !same && (!name.is_empty() || p.from.is_some())) {
            // a ready-made one without a name of its own has its translated name back
            p.name = name;
        }
        self.keep(cx);
    }

    pub fn tick(&mut self, r: &'static Ready, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !on && let Some(p) = self.state.panel.presets.iter().find(|p| p.from.as_deref() == Some(r.id)) {
            self.let_go(p.id, window, cx);
        }
        self.state.panel.tick(r, on);
        self.keep(cx);
    }

    /// Shows or hides a preset of the user's own.
    pub fn show_own(&mut self, id: u64, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !on {
            self.let_go(id, window, cx);
        }
        if let Some(p) = self.state.panel.get_mut(id) {
            p.shown = on;
        }
        self.keep(cx);
    }

    fn let_go(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.playing == Some(id) {
            self.stop_playing(window, cx);
        }
        if self.selected == Some(id) {
            self.selected = None;
        }
    }

    pub fn delete_preset(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.let_go(id, window, cx);
        self.state.panel.presets.retain(|p| p.id != id);
        self.keep(cx);
    }

    pub fn restore_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_preset(window, cx, |p| {
            if let Some(r) = p.ready() {
                *p = Preset { name: p.name.clone(), ..r.preset(p.id) };
            }
        });
        self.show_color(window, cx);
    }

    pub fn move_preset(&mut self, id: u64, down: bool, cx: &mut Context<Self>) {
        self.state.panel.shift(id, down);
        self.keep(cx);
    }

    pub fn places(&self) -> Vec<(LightId, Place)> {
        self.lights.as_ref().map(|l| live::places(l, &self.state.panel.places)).unwrap_or_default()
    }

    pub fn set_places(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Vec<Place>)) {
        let mut v: Vec<Place> = self.places().into_iter().map(|(_, p)| p).collect();
        change(&mut v);
        self.state.panel.places = v;
        self.pass_on();
        self.keep(cx);
    }

    pub fn set_panel(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut glow_core::presets::Panel)) {
        change(&mut self.state.panel);
        if !self.state.panel.on && self.target == Target::Custom {
            self.target = Target::All;
        }
        self.keep(cx);
    }

    pub fn set_keep_playing(&mut self, on: bool, cx: &mut Context<Self>) {
        self.state.keep_playing = on;
        self.keep(cx);
    }

    pub fn set_view(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut View)) {
        change(&mut self.state.view);
        self.read_look(window, cx);
        self.keep(cx);
    }

    pub fn set_language(&mut self, code: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        self.state.lang = code.map(str::to_owned);
        self.read_look(window, cx);
        self.keep(cx);
    }

    pub fn blink(&mut self, id: LightId, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_playing(window, cx);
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

    // ---- what needs administrator rights ----

    fn outcome(&mut self, o: Outcome) -> bool {
        let l = self.lang;
        match o {
            Outcome::Done => return true,
            Outcome::Declined => self.fail(l.t("Windows' permission was not given.", "Nem kaptam engedélyt a Windowstól.", "Windows izni verilmedi.", "Windows에서 권한이 허용되지 않았습니다.")),
            Outcome::NeedsRestart => self.fail(l.t("The driver is installed. Restart Windows to use it.", "A driver telepítve. Indítsd újra a Windowst a használatához.", "Sürücü yüklendi. Kullanmak için Windows'u yeniden başlatın.", "드라이버를 설치했습니다. 사용하려면 Windows를 다시 시작하세요.")),
            Outcome::Driver => self.fail(l.t("The PawnIO driver could not be installed.", "A PawnIO driver nem települt.", "PawnIO sürücüsü yüklenemedi.", "PawnIO 드라이버를 설치할 수 없습니다.")),
            Outcome::Failed => self.fail(l.t("The helper program failed.", "A segédprogram hibával leállt.", "Yardımcı program başarısız oldu.", "도우미 프로그램을 실행하지 못했습니다.")),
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
            let text = this.lang.t("Copied. It holds no serial numbers.", "Vágólapra másolva. Sorozatszám nincs benne.", "Kopyalandı. Seri numarası içermez.", "복사했습니다. 일련번호는 포함되지 않습니다.");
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
