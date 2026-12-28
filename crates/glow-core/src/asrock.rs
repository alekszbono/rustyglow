//! ASRock Polychrome over USB. Every light can be read and set by its own number; 5 V headers also keep an LED count.

use crate::board::Controller;
use crate::hid::{Hid, HidError};
use crate::lights::{Kind, Light, Maker, Part};
use crate::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};

const NAMES: [(&str, Kind); 8] = [
    ("RGB 1", Kind::Rgb),
    ("RGB 2", Kind::Rgb),
    ("ARGB 1", Kind::Argb),
    ("ARGB 2", Kind::Argb),
    ("Chipset", Kind::Board),
    ("I/O cover", Kind::Board),
    ("PCB", Kind::Board),
    ("ARGB 3 / audio", Kind::Argb),
];

const NOT_THERE: u8 = 0x1E;
const MAX_LEDS: u8 = 100;

const EFFECTS: [(Effect, u8); 7] = [
    (Effect::Static, 0x01),
    (Effect::Breathing, 0x02),
    (Effect::Ring, 0x04),
    (Effect::Lightning, 0x03),
    (Effect::Off, 0x00),
    (Effect::Wave, 0x07),
    (Effect::Meteor, 0x0B),
];
/// How long a step takes, from slow to fast.
const SPEEDS: [u8; 3] = [0xF8, 0xE0, 0xB0];

fn effects(kind: Kind) -> Vec<Effect> {
    let n = if kind == Kind::Argb { 7 } else { 5 };
    EFFECTS[..n].iter().map(|(e, _)| *e).collect()
}

pub struct Asrock<H> {
    dev: H,
    /// LED counts, one byte each.
    counts: [u8; 8],
    /// Lights wired red first; the others take green first.
    red_first: u8,
    there: Vec<u8>,
}

impl<H: Hid> Asrock<H> {
    pub fn open(dev: H) -> Option<Asrock<H>> {
        let table = |n: u8| dev.ask(&[0, 0x14, 0, n], |a| a.len() >= 12);
        let counts: [u8; 8] = table(2)?[4..12].try_into().ok()?;
        let (red_first, present) = (table(3)?[4], table(1)?[4]);
        let there: Vec<u8> = (0..8).filter(|z| counts[usize::from(*z)] != NOT_THERE && present >> z & 1 == 1).collect();
        (!there.is_empty()).then_some(Asrock { dev, counts, red_first, there })
    }

    fn order(&self, zone: u8, c: [u8; 3]) -> [u8; 3] {
        if self.red_first >> zone & 1 == 1 { c } else { [c[1], c[0], c[2]] }
    }

    fn look(&self, zone: u8) -> Option<Setting> {
        let a = self.dev.ask(&[0, 0x11, 0, zone], |a| a.len() > 8 && a[3] == zone)?;
        let effect = EFFECTS.iter().find(|(_, c)| *c == a[4])?.0;
        let [r, g, b] = self.order(zone, [a[5], a[6], a[7]]);
        let speed = (0..3).min_by_key(|i| SPEEDS[usize::from(*i)].abs_diff(a[8])).unwrap_or(1);
        Some(Setting { effect, colors: vec![Rgb::new(r, g, b)], brightness: MAX_BRIGHTNESS, speed, rainbow: false })
    }

    fn done(&self, report: &[u8]) -> bool {
        // it answers every report, and takes the next one after that
        self.dev.send(report) && self.dev.receive(500).is_some()
    }
}

impl<H: Hid + Send> Controller for Asrock<H> {
    fn read(&mut self) -> Result<Part, HidError> {
        let lights = self.there.iter().map(|&z| {
            let (name, kind) = NAMES[usize::from(z)];
            let mut l = Light::unknown(name, kind, &effects(kind));
            l.leds = (kind == Kind::Argb).then_some(self.counts[usize::from(z)]);
            if let Some(s) = self.look(z).filter(|s| l.effects.contains(&s.effect)) {
                (l.setting, l.known) = (s, true);
            }
            l
        });
        Ok(Part {
            maker: Maker::Asrock,
            lights: lights.collect(),
            together: false,
            colors: 1,
            rainbow_only: vec![Effect::Wave, Effect::Ring, Effect::Meteor],
            speeds: true,
            saves: false,
            raw: Vec::new(),
        })
    }

    fn write(&mut self, part: &Part, save: bool) -> Result<(), HidError> {
        if part.lights.len() != self.there.len() {
            return Err(HidError::Failed);
        }
        let mut counts = self.counts;
        for (z, l) in self.there.iter().zip(&part.lights) {
            if let Some(n) = l.leds.filter(|n| *n != counts[usize::from(*z)]) {
                // 30 would read as "not there"
                counts[usize::from(*z)] = if n == NOT_THERE { NOT_THERE + 1 } else { n.min(MAX_LEDS) };
            }
        }
        let mut ok = true;
        if counts != self.counts {
            ok &= self.done(&[&[0, 0x15, 0, 2][..], &counts].concat());
            self.counts = counts;
        }
        for (&z, l) in self.there.iter().zip(&part.lights).filter(|(_, l)| l.known) {
            let s = &l.setting;
            let code = EFFECTS.iter().find(|(e, _)| *e == s.effect).map_or(1, |(_, c)| *c);
            let c = s.used_colors()[0].dimmed(s.brightness, MAX_BRIGHTNESS);
            let [x, y, b] = self.order(z, [c.r, c.g, c.b]);
            ok &= self.done(&[0, 0x10, 0, z, code, x, y, b, SPEEDS[usize::from(s.speed.min(2))], 0xFF]);
        }
        if save {
            ok &= self.done(&[0, 0x12]);
        }
        if ok { Ok(()) } else { Err(HidError::Failed) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::fake::Fake;
    use crate::lights::{LightId, Lights};

    /// A board with a 12 V header, a 5 V header and a lit chipset that is wired red first.
    fn board() -> Fake {
        Fake::answering(|q| {
            let mut a = vec![0; 64];
            match (q[1], q.get(3).copied().unwrap_or(0)) {
                (0x14, 2) => a[4..12].copy_from_slice(&[1, NOT_THERE, 60, NOT_THERE, 1, NOT_THERE, 1, NOT_THERE]),
                (0x14, 3) => a[4] = 0b0001_0000,
                (0x14, 1) => a[4] = 0b0001_0101,
                (0x11, z) => a[3..9].copy_from_slice(&[z, 2, 10, 20, 30, 0xE0]),
                _ => {}
            }
            Some(a)
        })
    }

    #[test]
    fn lights_and_looks_are_read() {
        let part = Asrock::open(board()).unwrap().read().unwrap();
        assert_eq!(part.lights.iter().map(|l| &*l.name).collect::<Vec<_>>(), ["RGB 1", "ARGB 1", "Chipset"]);
        assert_eq!(part.lights[1].leds, Some(60));
        assert_eq!(part.lights[0].setting.colors, [Rgb::new(20, 10, 30)]);
        assert_eq!(part.lights[2].setting.colors, [Rgb::new(10, 20, 30)]);
        assert_eq!((part.lights[0].setting.effect, part.lights[0].setting.speed), (Effect::Breathing, 1));
    }

    #[test]
    fn colours_go_out_in_the_order_they_came() {
        let mut c = Asrock::open(board()).unwrap();
        let mut l = Lights { parts: vec![c.read().unwrap()] };
        l.set_leds(LightId { part: 0, light: 1 }, NOT_THERE);
        c.dev.sent.borrow_mut().clear();
        c.write(&l.parts[0], true).unwrap();
        let sent = c.dev.sent.borrow();
        assert_eq!(sent[0], [0, 0x15, 0, 2, 1, NOT_THERE, NOT_THERE + 1, NOT_THERE, 1, NOT_THERE, 1, NOT_THERE]);
        assert_eq!(sent[1], [0, 0x10, 0, 0, 2, 10, 20, 30, 0xE0, 0xFF]);
        assert_eq!(sent[3], [0, 0x10, 0, 4, 2, 10, 20, 30, 0xE0, 0xFF]);
        assert_eq!(sent[4], [0, 0x12]);
    }
}
