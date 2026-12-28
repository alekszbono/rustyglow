//! Mystic Light boards from before the 761-byte controller: one feature report, 0x52, in three lengths.
//!
//! The length says which lights are where. A light is ten bytes: `effect, RGB, brightness << 2 | speed, second RGB,
//! flags, 0`. The last byte of the report asks for flash. Nothing is written to a report whose length is not one of the
//! three, and a board under MSI's own USB vendor id must be on the list of those the protocol is known to fit: a report
//! of the wrong shape has left controllers of this age dark.

use crate::board::Controller;
use crate::hid::{Hid, HidError};
use crate::lights::{Kind, Light, Maker, Part};
use crate::model::{Effect, MAX_BRIGHTNESS, MAX_SPEED, Rgb, Setting};

pub const REPORT_ID: u8 = 0x52;

/// USB product ids, which are MSI's board numbers.
const BOARDS: &[u16] = &[
    0x1720, 0x7B12, 0x7B16, 0x7B17, 0x7B18, 0x7B50, 0x7B85, 0x7B92, 0x7B93, 0x7C02, 0x7C34, 0x7C35, 0x7C36, 0x7C37, 0x7C56,
    0x7C59, 0x7C60, 0x7C67, 0x7C71, 0x7C73, 0x7C75, 0x7C76, 0x7C77, 0x7C79, 0x7C80, 0x7C81, 0x7C82, 0x7C83, 0x7C84,
    0x7C86, 0x7C87, 0x7C90, 0x7C91, 0x7C92, 0x7C94, 0x7C95, 0x7C98, 0x7D03, 0x7D04, 0x7D06, 0x7D07, 0x7D08, 0x7D09, 0x7D13,
    0x7D14, 0x7D15, 0x7D17, 0x7D18, 0x7D19, 0x7D20, 0x7D25, 0x7D27, 0x7D28, 0x7D29, 0x7D30, 0x7D31, 0x7D32, 0x7D33,
    0x7D36, 0x7D37, 0x7D38, 0x7D40, 0x7D41, 0x7D42, 0x7D43, 0x7D46, 0x7D50, 0x7D51, 0x7D52, 0x7D53, 0x7D54, 0x7D59,
    0x7D67, 0x7D69, 0x7D70, 0x7D73, 0x7D74, 0x7D75, 0x7D76, 0x7D77, 0x7D78, 0x7D86, 0x7D88, 0x7D89, 0x7D90, 0x7D91,
    0x7D93, 0x7D96, 0x7D97, 0x7D98, 0x7D99, 0x7E01, 0x7E03, 0x7E06, 0x7E07, 0x7E09, 0x7E10, 0x7E12, 0x7E16, 0x7E24,
    0x7E25, 0x7E26, 0x7E27, 0x7E28, 0x7E30, 0xB926,
];

/// Its first firmware used another layout.
const NEEDS_FIRMWARE_6: u16 = 0x7C56;
/// From this board number on the second 12 V header moved, and a third 5 V header took the Corsair fans' place.
const NEWER: u16 = 0x7D03;

const OWN_COLORS: u8 = 0x80;
const JRGB_FOLLOWS: u8 = 0x80;
const ONBOARD_IN_STEP: u8 = 0x01;

/// The board number at the start of the serial, for controllers under MSI's common USB id.
pub fn model(serial: &str) -> u16 {
    serial.get(..4).and_then(|s| u16::from_str_radix(s, 16).ok()).unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    name: &'static str,
    kind: Kind,
    at: usize,
    leds: bool,
}

struct Layout {
    len: usize,
    slots: Vec<Slot>,
    /// The first of the board's own lights, and the ones that follow it.
    onboard: usize,
    onboard_more: Vec<usize>,
}

fn layout(got: usize, model: u16) -> Option<Layout> {
    let slot = |name, kind, at, leds| Slot { name, kind, at, leds };
    // some controllers count one byte more than they use
    match got {
        185 | 186 => {
            let newer = model >= NEWER;
            let mut slots = vec![
                slot("JRGB1", Kind::Rgb, 1, false),
                slot("JRGB2", Kind::Rgb, if newer { 134 } else { 174 }, false),
                slot("JRAINBOW1", Kind::Argb, 31, true),
                slot("JRAINBOW2", Kind::Argb, 42, true),
            ];
            if newer {
                slots.push(slot("JRAINBOW3", Kind::Argb, 53, false));
            }
            slots.push(slot("Pipe 1", Kind::Board, 11, false));
            slots.push(slot("Pipe 2", Kind::Board, 21, false));
            slots.push(slot("Onboard", Kind::Board, 74, false));
            let mut more: Vec<usize> = (84..=164).step_by(10).collect();
            if newer {
                more.retain(|a| *a != 134);
                more.push(64);
            }
            Some(Layout { len: 185, slots, onboard: 74, onboard_more: more })
        }
        162 | 163 => Some(Layout {
            len: 162,
            slots: vec![
                slot("JRGB1", Kind::Rgb, 1, false),
                slot("JRGB2", Kind::Rgb, 151, false),
                slot("JRAINBOW1", Kind::Argb, 11, false),
                slot("Onboard", Kind::Board, 41, false),
            ],
            onboard: 41,
            onboard_more: (51..=141).step_by(10).collect(),
        }),
        112 | 113 => Some(Layout {
            len: 112,
            slots: vec![
                slot("JRGB1", Kind::Rgb, 1, false),
                slot("JRAINBOW1", Kind::Argb, 11, false),
                slot("Onboard", Kind::Board, 41, false),
            ],
            onboard: 41,
            onboard_more: (51..=101).step_by(10).collect(),
        }),
        _ => None,
    }
}

const EFFECTS: [(Effect, u8); 6] = [
    (Effect::Static, 1),
    (Effect::Breathing, 2),
    (Effect::Lightning, 5),
    (Effect::Meteor, 7),
    (Effect::Ring, 15),
    (Effect::Wave, 23),
];

fn effects(kind: Kind) -> Vec<Effect> {
    match kind {
        Kind::Rgb => vec![Effect::Static, Effect::Breathing, Effect::Lightning, Effect::Off],
        _ => EFFECTS.iter().map(|(e, _)| *e).chain([Effect::Off]).collect(),
    }
}

fn get(b: &[u8], at: usize) -> Setting {
    let z = &b[at..at + 10];
    let (one, two) = (Rgb::new(z[1], z[2], z[3]), Rgb::new(z[5], z[6], z[7]));
    let mut effect = EFFECTS.iter().find(|(_, c)| *c == z[0]).map_or(Effect::Static, |(e, _)| *e);
    let rainbow = effect.moves() && z[8] & OWN_COLORS == 0;
    if z[0] == 0 || (effect == Effect::Static && one == Rgb::default()) {
        effect = Effect::Off;
    }
    Setting {
        effect,
        colors: if one == two || !effect.moves() { vec![one] } else { vec![one, two] },
        brightness: ((z[4] >> 2) & 0x1F).div_ceil(2).min(MAX_BRIGHTNESS),
        speed: (z[4] & 0x03).min(MAX_SPEED),
        rainbow,
    }
}

fn put(b: &mut [u8], at: usize, s: &Setting) {
    let colors = if s.effect == Effect::Off { vec![Rgb::default()] } else { s.used_colors() };
    let (one, two) = (colors[0], *colors.get(1).unwrap_or(&colors[0]));
    let z = &mut b[at..at + 10];
    // "off" does not work on all of them, black does
    z[0] = EFFECTS.iter().find(|(e, _)| *e == s.effect).map_or(1, |(_, c)| *c);
    z[1..4].copy_from_slice(&[one.r, one.g, one.b]);
    z[4] = (s.brightness.min(MAX_BRIGHTNESS) * 2) << 2 | s.speed.min(MAX_SPEED);
    z[5..8].copy_from_slice(&[two.r, two.g, two.b]);
    z[8] = (z[8] & !OWN_COLORS) | if s.uses_rainbow() || s.effect == Effect::Ring { 0 } else { OWN_COLORS };
    // where the third 5 V header is, this says that it is one
    z[9] = if at == 53 { 4 } else { 0 };
}

impl Layout {
    fn part(&self, b: &[u8]) -> Part {
        let lights: Vec<Light> = self
            .slots
            .iter()
            .map(|s| Light {
                name: s.name.into(),
                kind: s.kind,
                leds: s.leds.then(|| b[s.at + 10].max(1)),
                setting: get(b, s.at),
                known: true,
                effects: effects(s.kind),
            })
            .collect();
        Part {
            maker: Maker::MsiOlder,
            together: lights.windows(2).all(|w| w[0].setting == w[1].setting),
            lights,
            colors: 2,
            rainbow_only: vec![Effect::Ring],
            speeds: true,
            saves: true,
            raw: b.to_vec(),
        }
    }

    fn bytes(&self, part: &Part) -> Option<Vec<u8>> {
        let mut b = part.raw.clone();
        if b.len() != self.len || part.lights.len() != self.slots.len() {
            return None;
        }
        let was = self.part(&b);
        let mut touched = false;
        for ((slot, l), old) in self.slots.iter().zip(&part.lights).zip(&was.lights) {
            if l.setting != old.setting {
                touched = true;
                put(&mut b, slot.at, &l.setting);
                if slot.at == self.onboard {
                    for at in &self.onboard_more {
                        put(&mut b, *at, &l.setting);
                    }
                }
            }
            if let Some(n) = l.leds.filter(|_| l.leds != old.leds) {
                b[slot.at + 10] = n;
            }
        }
        if touched {
            // headers told to follow the board's own lights would not show a look of their own
            b[self.onboard + 4] &= !JRGB_FOLLOWS;
            b[self.onboard + 8] = b[self.onboard + 8] & OWN_COLORS | ONBOARD_IN_STEP;
        }
        b[self.len - 1] = 0;
        Some(b)
    }
}

pub struct Older<H> {
    dev: H,
    layout: Layout,
}

impl<H: Hid> Older<H> {
    /// `model` is the board number: the product id, or from the serial under the common id.
    pub fn open(dev: H, model: u16) -> Option<Older<H>> {
        let layout = layout(dev.feature(REPORT_ID)?.len(), model)?;
        if !BOARDS.contains(&model) {
            return None;
        }
        if model == NEEDS_FIRMWARE_6 {
            let mut ask = [0xCC; 64];
            ask[..2].copy_from_slice(&[0x01, 0xB0]);
            if dev.ask(&ask, |a| a.len() > 2)?[2] < 6 {
                return None;
            }
        }
        Some(Older { dev, layout })
    }

    fn state(&self) -> Result<Vec<u8>, HidError> {
        let mut b = self.dev.feature(REPORT_ID).filter(|b| b.len() >= self.layout.len && b[0] == REPORT_ID).ok_or(HidError::Failed)?;
        b.truncate(self.layout.len);
        b[self.layout.len - 1] = 0;
        Ok(b)
    }
}

impl<H: Hid + Send> Controller for Older<H> {
    fn read(&mut self) -> Result<Part, HidError> {
        Ok(self.layout.part(&self.state()?))
    }

    fn write(&mut self, part: &Part, save: bool) -> Result<(), HidError> {
        let mut new = self.layout.bytes(part).ok_or(HidError::Failed)?;
        let last = self.layout.len - 1;
        if self.layout.len == 185 {
            // this one takes a new state only after it was given the one it has
            let mut now = self.state()?;
            now[last] = save.into();
            if !self.dev.set_feature(&now) {
                return Err(HidError::Failed);
            }
        }
        new[last] = save.into();
        if !self.dev.set_feature(&new) {
            return Err(HidError::Failed);
        }
        if save {
            self.dev.pause(80);
            let (got, asked) = (self.layout.part(&self.state()?), self.layout.part(&new));
            if got.lights.iter().zip(&asked.lights).any(|(a, b)| a.setting != b.setting) {
                return Err(HidError::Overwritten);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::fake::Fake;
    use crate::lights::Lights;

    fn board(len: usize) -> Fake {
        let mut b = vec![0u8; len];
        b[0] = REPORT_ID;
        for at in (1..len - 11).step_by(10) {
            b[at] = 1;
        }
        Fake::with_feature(b)
    }

    #[test]
    fn only_the_known_lengths_and_boards_are_taken() {
        for (len, model, ok) in [(185, 0x7C91, true), (162, 0x7B17, true), (112, 0x7B16, true), (185, 0x7E26, true)] {
            assert_eq!(Older::open(board(len), model).is_some(), ok);
        }
        assert!(Older::open(board(184), 0x7C91).is_none());
        assert!(Older::open(board(761), 0x7E62).is_none());
        assert!(Older::open(board(185), 0x7B96).is_none());
        assert!(Older::open(board(185), 0).is_none());
        assert_eq!((model("7E26A1234"), model("")), (0x7E26, 0));
    }

    #[test]
    fn one_header_changes_and_the_rest_keep_their_bytes() {
        let mut c = Older::open(board(185), 0x7C91).unwrap();
        let before = c.state().unwrap();
        let mut l = Lights { parts: vec![c.read().unwrap()] };
        let id = l.iter().find(|(_, l)| l.name == "JRAINBOW1").unwrap().0;
        let s = Setting { effect: Effect::Wave, colors: vec![Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)], brightness: 3, speed: 2, rainbow: false };
        l.set(id, &s);
        l.set_leds(id, 42);
        c.write(&l.parts[0], true).unwrap();
        let after = c.state().unwrap();
        assert_eq!(after[31..42], [23, 1, 2, 3, 6 << 2 | 2, 4, 5, 6, 0x80, 0, 42]);
        assert_eq!((&after[1..31], &after[42..74]), (&before[1..31], &before[42..74]));
        assert_eq!(c.dev.sent.borrow().last().unwrap()[184], 1);
        assert_eq!(c.read().unwrap().lights[id.light].setting, s);
    }

    #[test]
    fn all_lights_take_every_effect_there_and_back() {
        for (len, model) in [(185, 0x7C91), (185, 0x7D75), (162, 0x7B17), (112, 0x7B16)] {
            let mut c = Older::open(board(len), model).unwrap();
            for effect in Effect::ALL {
                let mut l = Lights { parts: vec![c.read().unwrap()] };
                l.set_all(&Setting { effect, colors: vec![Rgb::new(7, 8, 9)], ..Setting::default() });
                c.write(&l.parts[0], true).unwrap();
                for (a, b) in c.read().unwrap().lights.iter().zip(&l.parts[0].lights) {
                    assert_eq!(a.setting.effect, b.setting.effect, "{} {effect:?} {len}", a.name);
                }
            }
        }
    }
}
