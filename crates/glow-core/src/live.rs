//! Effects this program draws itself, LED by LED, because no controller has them: they follow the sound, or run from one
//! header to the next. They last as long as something keeps drawing them.
//!
//! Every effect is a function of the time and the sound, so the window's preview and the lights show the same thing.

use serde::{Deserialize, Serialize};

use crate::lights::{Kind, LightId, Lights, Maker};
use crate::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};
use crate::preview::{along, hsv, mix, noise, scale};
use crate::sound::{BANDS, Sound};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    // with the sound
    Pulse,
    Spectrum,
    Meter,
    Beat,
    BeatMeteor,
    Party,
    // along the lights
    Orbit,
    Meteor,
    Rain,
    Scanner,
    Chase,
    Wipe,
    Flow,
    Ripple,
    // for a quiet room
    Aurora,
    Plasma,
    Ocean,
    Fire,
    Candle,
    Stars,
    Heartbeat,
    Storm,
}

impl Show {
    pub const ALL: [Show; 22] = [
        Show::Pulse,
        Show::Spectrum,
        Show::Meter,
        Show::Beat,
        Show::BeatMeteor,
        Show::Party,
        Show::Orbit,
        Show::Meteor,
        Show::Rain,
        Show::Scanner,
        Show::Chase,
        Show::Wipe,
        Show::Flow,
        Show::Ripple,
        Show::Aurora,
        Show::Plasma,
        Show::Ocean,
        Show::Fire,
        Show::Candle,
        Show::Stars,
        Show::Heartbeat,
        Show::Storm,
    ];

    pub fn listens(self) -> bool {
        matches!(self, Show::Pulse | Show::Spectrum | Show::Meter | Show::Beat | Show::BeatMeteor | Show::Party)
    }

    /// The effect has a length or a width to choose.
    pub fn has_size(self) -> bool {
        !matches!(self, Show::Pulse | Show::Spectrum | Show::Meter | Show::Beat | Show::Wipe | Show::Candle | Show::Heartbeat | Show::Storm)
    }

    /// Speed means something to it: the sound sets the pace of the others.
    pub fn has_speed(self) -> bool {
        !matches!(self, Show::Spectrum | Show::Meter | Show::Beat | Show::Party)
    }

    /// Something moves along the strip, so direction, mirroring and going from header to header show.
    pub fn travels(self) -> bool {
        !matches!(self, Show::Pulse | Show::Beat | Show::Candle | Show::Heartbeat | Show::Storm)
    }
}

pub const MAX_STEP: u8 = 4;

/// What a live effect has besides the colours, brightness and speed of a [`Setting`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Motion {
    pub show: Show,
    /// 0 short to 4 long.
    pub size: u8,
    /// How strongly it answers the sound, 0 to 4.
    pub react: u8,
    /// Outward from the middle.
    pub mirror: bool,
    pub reverse: bool,
    /// One long run through all headers instead of the same on each.
    pub across: bool,
}

impl Motion {
    pub fn new(show: Show) -> Motion {
        Motion { show, size: 2, react: 2, mirror: false, reverse: false, across: matches!(show, Show::Orbit | Show::Meteor) }
    }

    pub fn is_valid(&self) -> bool {
        self.size <= MAX_STEP && self.react <= MAX_STEP
    }
}

/// A light's place in the case, in the order the user gave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub on: bool,
    /// Its first LED is at the far end.
    pub reverse: bool,
}

/// A light as a live effect sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strip {
    pub id: LightId,
    pub leds: usize,
    pub reverse: bool,
}

/// Which lights of a controller can be drawn on from here.
pub fn can_show(maker: Maker, kind: Kind) -> bool {
    match maker {
        Maker::Msi => kind != Kind::Board,
        Maker::MsiOlder | Maker::Asus | Maker::Gigabyte => true,
        // nobody knows whether it wears its memory out on every change
        Maker::Asrock => false,
    }
}

/// The user's order first, then lights that were never placed.
pub fn places(lights: &Lights, saved: &[Place]) -> Vec<(LightId, Place)> {
    let mut there: Vec<(LightId, String)> = lights
        .iter()
        .filter(|(id, l)| lights.part(*id).is_some_and(|p| can_show(p.maker, l.kind)))
        .map(|(id, l)| (id, l.name.clone()))
        .collect();
    let mut v = Vec::new();
    for p in saved {
        if let Some(i) = there.iter().position(|(_, n)| *n == p.name) {
            v.push((there.remove(i).0, p.clone()));
        }
    }
    v.extend(there.into_iter().map(|(id, name)| (id, Place { name, on: true, reverse: false })));
    v
}

pub fn strips(lights: &Lights, saved: &[Place]) -> Vec<Strip> {
    places(lights, saved)
        .into_iter()
        .filter(|(_, p)| p.on)
        .filter_map(|(id, p)| {
            let (l, part) = (lights.get(id)?, lights.part(id)?);
            let each = matches!(part.maker, Maker::Msi | Maker::Asus) && matches!(l.kind, Kind::Argb | Kind::Fan);
            // where the controller does not say how many there are, more than there are does no harm
            let leds = if each { usize::from(l.leds.unwrap_or(60)).clamp(1, 240) } else { 1 };
            Some(Strip { id, leds, reverse: p.reverse })
        })
        .collect()
}

/// One picture for all strips.
pub fn frame(look: &Setting, m: &Motion, strips: &[Strip], t: f32, sound: &Sound) -> Vec<(LightId, Vec<Rgb>)> {
    let total: usize = strips.iter().map(|s| s.leds).sum();
    let mut before = 0;
    strips
        .iter()
        .map(|s| {
            let (first, n) = if m.across { (before, total) } else { (0, s.leds) };
            before += s.leds;
            let at = |i: usize| first + if s.reverse { s.leds - 1 - i } else { i };
            (s.id, (0..s.leds).map(|i| led(look, m, at(i), n, t, sound)).collect())
        })
        .collect()
}

/// Colour number `k` of the user's, or of the rainbow.
fn nth(look: &Setting, k: f32) -> Rgb {
    if look.uses_rainbow() {
        return hsv((k * 47.).rem_euclid(360.), 1., 1.);
    }
    let c = look.used_colors();
    c[k.rem_euclid(c.len() as f32) as usize % c.len()]
}

fn brighter(a: Rgb, b: Rgb) -> Rgb {
    Rgb::new(a.r.max(b.r), a.g.max(b.g), a.b.max(b.b))
}

/// A bright head at 0 that fades out over `w` behind it.
fn tail(behind: f32, w: f32) -> f32 {
    if (0. ..w).contains(&behind) { (1. - behind / w).powi(2) } else { 0. }
}

fn wave(x: f32) -> f32 {
    x.sin() * 0.5 + 0.5
}

/// Noise that moves smoothly with `t`.
fn drift(seed: u32, t: f32) -> f32 {
    let (a, k) = (t.max(0.) as u32, t.max(0.).fract());
    let k = k * k * (3. - 2. * k);
    noise(seed, a) * (1. - k) + noise(seed, a + 1) * k
}

/// LED `i` of `n` at `t` seconds.
pub fn led(look: &Setting, m: &Motion, i: usize, n: usize, t: f32, sound: &Sound) -> Rgb {
    let n = n.max(1);
    let mut x = (i as f32 + 0.5) / n as f32;
    if m.mirror {
        x = (2. * x - 1.).abs();
    }
    if m.reverse {
        x = 1. - x;
    }
    let t = t * [0.5, 1., 1.8][usize::from(look.speed.min(2))];
    let size = usize::from(m.size.min(MAX_STEP));
    let w = [0.08, 0.16, 0.28, 0.45, 0.7][size];
    let gain = [0.5, 0.75, 1., 1.4, 2.][usize::from(m.react.min(MAX_STEP))];
    let loud = |v: f32| (v * gain).clamp(0., 1.);
    let c = match m.show {
        Show::Pulse => scale(along(look, t / 24.), 0.06 + 0.94 * loud(sound.bass)),
        Show::Spectrum => {
            let at = x * BANDS as f32 - 0.5;
            let (a, k) = (at.max(0.) as usize, at.max(0.).fract());
            let v = sound.bands[a.min(BANDS - 1)] * (1. - k) + sound.bands[(a + 1).min(BANDS - 1)] * k;
            scale(along(look, x * 0.999), 0.04 + 0.96 * loud(v).powf(1.4))
        }
        Show::Meter => {
            // the edge is soft over one LED, so it does not jump
            let lit = ((loud(sound.level) - x) * n as f32 + 0.5).clamp(0., 1.);
            scale(along(look, x * 0.999), 0.03 + 0.97 * lit)
        }
        Show::Beat => scale(nth(look, sound.count as f32), 0.15 + 0.85 * loud((-3.5 * sound.beats[0]).exp())),
        Show::BeatMeteor => {
            let pace = [1.6, 1., 0.6][usize::from(look.speed.min(2))];
            sound.beats.iter().enumerate().fold(Rgb::default(), |c, (k, age)| {
                let head = age / pace * (1. + w);
                brighter(c, scale(nth(look, sound.count as f32 - k as f32), tail(head - x, w)))
            })
        }
        Show::Party => {
            let block = (x * [12., 8., 6., 4., 2.][size]) as u32;
            let k = (noise(block, sound.count) * 997.).floor();
            scale(nth(look, k), 0.12 + 0.88 * loud((-2.5 * sound.beats[0]).exp().max(sound.level * 0.7)))
        }
        Show::Orbit => {
            let head = t / 3.;
            let one = tail((head - x).rem_euclid(1.), w.min(0.48));
            let two = tail((head + 0.5 - x).rem_euclid(1.), w.min(0.48));
            brighter(scale(nth(look, 0.), one), scale(nth(look, 1.), two))
        }
        Show::Meteor => {
            let run = t / 2.;
            scale(nth(look, run.floor()), tail(run.fract() * (1. + w) - x, w))
        }
        Show::Rain => (0..5).fold(Rgb::default(), |c, k| {
            let run = t / 1.4 + noise(k, 11);
            let round = run.floor();
            let start = noise(k, round as u32);
            let head = start + run.fract() * 0.6;
            brighter(c, scale(nth(look, round + k as f32), tail(head - x, w * 0.5) * (1. - run.fract())))
        }),
        Show::Scanner => {
            let p = (t / 2.).rem_euclid(2.);
            let at = if p < 1. { p } else { 2. - p };
            scale(along(look, t / 8.), (1. - (x - at).abs() / (w * 0.6)).clamp(0., 1.).powi(2))
        }
        Show::Chase => {
            let block = (3 + 2 * size) as f32;
            let p = x * n as f32 / block - t * 1.6;
            scale(nth(look, p.floor()), if p.rem_euclid(1.) < 0.45 { 1. } else { 0. })
        }
        Show::Wipe => {
            let run = t / 2.;
            let edge = ((run.fract() * 1.1 - x) * 12.).clamp(0., 1.);
            mix(nth(look, run.floor()), nth(look, run.floor() + 1.), edge)
        }
        Show::Flow => along(look, x * [0.25, 0.5, 1., 2., 3.][size] - t / 4.),
        Show::Ripple => (0..3).fold(Rgb::default(), |c, k| {
            let run = t / 2.2 + k as f32 / 3.;
            let (round, p) = (run.floor(), run.fract());
            let far = (x - noise(k, round as u32)).abs();
            brighter(c, scale(nth(look, round + k as f32), (1. - (far - p * 0.8).abs() / (w * 0.5)).clamp(0., 1.) * (1. - p)))
        }),
        Show::Aurora => {
            let s = [8., 6., 4., 3., 2.][size];
            let curtain = wave(x * s + t * 0.5) * wave(x * s * 0.6 - t * 0.35 + 1.);
            scale(along(look, 0.5 * wave(x * s * 0.5 + t * 0.25) + t / 60.), 0.1 + 0.9 * curtain)
        }
        Show::Plasma => {
            let s = [14., 10., 7., 4., 2.][size];
            let v = (x * s + t).sin() + (x * s * 0.6 - t * 1.3).sin() + (t * 0.7 + x * 2.).sin();
            along(look, v / 6. + 0.5)
        }
        Show::Ocean => {
            let s = [16., 12., 8., 5., 3.][size];
            let swell = 0.6 * wave(x * s - t * 1.1) + 0.4 * wave(x * s * 1.7 + t * 0.7);
            scale(along(look, x * 0.4 + 0.15 * (t * 0.3).sin()), 0.25 + 0.75 * swell * swell)
        }
        Show::Fire => {
            let f = drift((x * n as f32 / (1 + size) as f32) as u32, t * 9.);
            let base = if look.uses_rainbow() { mix(Rgb::new(255, 30, 0), Rgb::new(255, 170, 0), f) } else { nth(look, (f * 1.99).floor()) };
            scale(base, 0.25 + 0.75 * f)
        }
        Show::Candle => scale(nth(look, 0.), 0.45 + 0.4 * drift(5, t * 7.) + 0.15 * drift(9, t * 17.)),
        Show::Stars => {
            let own = noise(i as u32, 3);
            let lit = wave(t * (0.8 + own * 2.) + own * 40.).powi([24, 16, 10, 6, 3][size]);
            scale(nth(look, (noise(i as u32, 8) * 97.).floor()), 0.03 + 0.97 * lit)
        }
        Show::Heartbeat => {
            let p = (t / 1.1).fract();
            let bump = |at: f32, w: f32| (1. - ((p - at) / w).abs()).clamp(0., 1.);
            scale(along(look, (t / 1.1).floor() / 4.), 0.05 + 0.95 * bump(0.12, 0.1).max(0.7 * bump(0.36, 0.14)))
        }
        Show::Storm => {
            let beat = (t * 1.1) as u32;
            let p = (t * 1.1).fract();
            let lit = noise(beat, 7) > 0.6 && (p < 0.08 || (0.16..0.34).contains(&p));
            mix(scale(nth(look, 0.), 0.12 + 0.08 * drift(2, t)), nth(look, 1.), if lit { 1. - p * 2. } else { 0. })
        }
    };
    scale(c, f32::from(look.brightness) / f32::from(MAX_BRIGHTNESS))
}

/// The controller's own effect that comes closest, for memory: its bus is too slow to draw on.
pub fn closest(look: &Setting, m: &Motion) -> Setting {
    let effect = match m.show {
        Show::Fire | Show::Candle | Show::Stars => Effect::Fire,
        Show::Storm => Effect::Lightning,
        Show::Beat | Show::Party | Show::Wipe if look.uses_rainbow() => Effect::Ring,
        Show::Spectrum | Show::Meter | Show::Flow | Show::Aurora | Show::Plasma | Show::Ocean | Show::Ripple if look.uses_rainbow() => Effect::Wave,
        Show::Orbit | Show::Meteor | Show::Rain | Show::Scanner | Show::Chase | Show::BeatMeteor | Show::Flow | Show::Ripple => Effect::Meteor,
        // memory's own wave only comes in rainbow colours
        _ => Effect::Breathing,
    };
    Setting { effect, ..look.clone() }
}

/// The colours, brightness and speed of a live effect: a `Setting` whose own effect only says that it moves.
pub fn paint(colors: &[Rgb], rainbow: bool, speed: u8) -> Setting {
    Setting { effect: Effect::Wave, colors: colors.to_vec(), brightness: MAX_BRIGHTNESS, speed, rainbow }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(light: usize, leds: usize) -> Strip {
        Strip { id: LightId { part: 0, light }, leds, reverse: false }
    }

    #[test]
    fn no_show_panics_and_every_one_lights_something_and_changes() {
        let look = paint(&[Rgb::new(255, 0, 0), Rgb::new(0, 0, 255)], false, 1);
        for show in Show::ALL {
            for (size, flag) in [(0, false), (4, true)] {
                let m = Motion { size, react: 2 + size / 2, mirror: flag, reverse: flag, across: flag, ..Motion::new(show) };
                let strips = [strip(0, 30), strip(1, 1), strip(2, 240)];
                let all: Vec<_> = (0..200).map(|k| frame(&look, &m, &strips, k as f32 * 0.11, &Sound::demo(k as f32 * 0.11))).collect();
                assert_eq!(all[0].iter().map(|(_, c)| c.len()).collect::<Vec<_>>(), [30, 1, 240]);
                assert!(all.iter().any(|f| f[0].1.iter().any(|c| c.r.max(c.b) > 120)), "{show:?} is dark");
                assert!(all.iter().any(|f| *f != all[0]), "{show:?} stands still");
            }
        }
    }

    #[test]
    fn a_meteor_goes_from_header_to_header_and_backwards_on_a_reversed_one() {
        let look = paint(&[Rgb::new(255, 0, 0)], false, 1);
        let m = Motion { size: 0, ..Motion::new(Show::Meteor) };
        let mut strips = [strip(0, 30), strip(1, 30)];
        let hot = |f: &[(LightId, Vec<Rgb>)], s: usize| {
            let (i, c) = f[s].1.iter().enumerate().max_by_key(|(_, c)| c.r).unwrap();
            (c.r > 100).then_some(i)
        };
        let early = frame(&look, &m, &strips, 0.5, &Sound::default());
        assert!(hot(&early, 0).is_some() && hot(&early, 1).is_none());
        let late = frame(&look, &m, &strips, 1.5, &Sound::default());
        assert!(hot(&late, 0).is_none());
        let at = hot(&late, 1).unwrap();
        strips[1].reverse = true;
        assert_eq!(hot(&frame(&look, &m, &strips, 1.5, &Sound::default()), 1), Some(29 - at));
    }

    #[test]
    fn silence_is_dim_and_sound_is_bright() {
        let look = paint(&[Rgb::new(255, 255, 255)], false, 1);
        let loud = Sound { level: 1., bass: 1., bands: [1.; BANDS], beats: [0.; 4], count: 3 };
        for show in Show::ALL.into_iter().filter(|s| s.listens() && *s != Show::BeatMeteor) {
            let m = Motion::new(show);
            assert!(led(&look, &m, 5, 30, 1., &Sound::default()).r < 60, "{show:?}");
            assert!(led(&look, &m, 5, 30, 1., &loud).r > 200, "{show:?}");
        }
    }

    #[test]
    fn memory_never_shows_a_rainbow_nobody_chose() {
        let own = paint(&[Rgb::new(9, 9, 9)], false, 1);
        for show in Show::ALL {
            let s = closest(&own, &Motion::new(show));
            assert!(s.is_valid() && !matches!(s.effect, Effect::Wave | Effect::Ring | Effect::Off), "{show:?}");
        }
        let rainbow = paint(&[Rgb::new(9, 9, 9)], true, 1);
        assert_eq!(closest(&rainbow, &Motion::new(Show::Flow)).effect, Effect::Wave);
    }

    #[test]
    fn brightness_zero_is_dark() {
        let look = Setting { brightness: 0, ..paint(&[Rgb::new(255, 255, 255)], false, 1) };
        assert_eq!(led(&look, &Motion::new(Show::Flow), 0, 9, 0., &Sound::default()), Rgb::default());
    }
}
