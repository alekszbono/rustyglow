//! Gigabyte RGB Fusion 2 over USB: an ITE chip that runs the effects itself but cannot say which one is on.
//!
//! Everything is a 64-byte feature report 0xCC. An effect goes to a light's own register (0x20 on) and shows when 0x28
//! names the lights to refresh. Which number is which part of the board differs from board to board, so the lights that
//! are not headers only have numbers here.

use crate::board::Controller;
use crate::hid::{Hid, HidError};
use crate::lights::{Kind, Light, Maker, Part};
use crate::model::{Effect, MAX_BRIGHTNESS, Setting};

const ID: u8 = 0xCC;
/// Newer firmware can keep a look in flash.
const CAN_SAVE: u8 = 0x01;
const HAS_LAMP_ARRAY: u8 = 0x02;

/// A light's name, kind and number.
fn lights(product: u16, device: u8) -> Vec<(String, Kind, u8)> {
    let led = |n: u8| (format!("LED {n}"), Kind::Board, n - 1);
    let head = |name: &str, n| (name.to_owned(), Kind::Argb, n);
    match (product, device) {
        (0xA100, _) => vec![head("D_LED", 0)],
        (0x8950, _) => vec![head("ARGB 1", 2), head("ARGB 2", 3)],
        (0x5711, 0) => [head("ARGB 1", 5), head("ARGB 2", 6), head("ARGB 3", 7), head("ARGB 4", 8)]
            .into_iter()
            .chain([1, 2, 3, 4, 5, 10, 11].map(led))
            .collect(),
        (0x5711, _) => [1, 2, 3, 4, 5, 9, 10, 11].map(led).into(),
        (_, 0) => [head("D_LED1", 5), head("D_LED2", 6)].into_iter().chain([1, 2, 3, 4, 5, 8].map(led)).collect(),
        _ => (1..=8).map(led).collect(),
    }
}

fn effects(kind: Kind) -> Vec<Effect> {
    let mut v = vec![Effect::Static, Effect::Breathing, Effect::Ring, Effect::Lightning, Effect::Off];
    if kind == Kind::Argb {
        v.insert(2, Effect::Wave);
    }
    v
}

fn packet(product: u16, number: u8, s: &Setting) -> [u8; 64] {
    let mut p = [0u8; 64];
    let (register, mask) = match number {
        _ if product == 0xA100 => (0x20, 0xFF),
        0..=7 => (0x20 + number, 1u32 << number),
        n => (0x90 + n - 8, 1u32 << n),
    };
    p[0] = ID;
    p[1] = register;
    p[2..6].copy_from_slice(&mask.to_le_bytes());
    p[11] = 1;
    if s.effect == Effect::Off {
        return p;
    }
    p[12] = (u16::from(s.brightness.min(MAX_BRIGHTNESS)) * 255 / u16::from(MAX_BRIGHTNESS)) as u8;
    let c = s.used_colors()[0];
    p[14..17].copy_from_slice(&[c.b, c.g, c.r]);
    // the chip counts how long a step takes, 0 being the fastest
    let slow = [7u16, 4, 1][usize::from(s.speed.min(2))];
    let mut times = |t: [u16; 3]| {
        for (i, t) in t.into_iter().enumerate() {
            p[22 + i * 2..24 + i * 2].copy_from_slice(&t.to_le_bytes());
        }
    };
    match s.effect {
        Effect::Breathing => {
            let t = if slow <= 6 { 400 + slow * 100 } else { 1000 + (slow - 6) * 200 };
            times([t, t, 200]);
            p[11] = 2;
            p[30] = if s.rainbow { 7 } else { 0 };
        }
        Effect::Lightning => {
            times([100, 100, slow * 200 + 700]);
            p[11] = 3;
            p[30..33].copy_from_slice(&[if s.rainbow { 7 } else { 0 }, 1, 2]);
        }
        Effect::Ring => {
            times([slow * 100 + 300, slow * 100 + 100, 0]);
            p[11] = 4;
            p[30] = 7;
        }
        Effect::Wave => {
            times([((slow + 1) * (slow + 1) + slow + 11) * 5 / 2, 0, 0]);
            p[11] = 6;
            p[30..32].copy_from_slice(&[7, 1]);
        }
        _ => {}
    }
    p
}

pub struct Gigabyte<H> {
    dev: H,
    product: u16,
    can: u8,
    lights: Vec<(String, Kind, u8)>,
    ready: bool,
}

impl<H: Hid> Gigabyte<H> {
    pub fn open(dev: H, product: u16) -> Option<Gigabyte<H>> {
        if !dev.set_feature(&[ID, 0x60]) {
            return None;
        }
        let r = dev.feature(ID).filter(|r| r.len() >= 40 && r[0] == ID)?;
        Some(Gigabyte { dev, product, can: r[11], lights: lights(product, r[2]), ready: false })
    }
}

impl<H: Hid + Send> Controller for Gigabyte<H> {
    fn read(&mut self) -> Result<Part, HidError> {
        Ok(Part {
            maker: Maker::Gigabyte,
            lights: self.lights.iter().map(|(name, kind, _)| Light::unknown(name, *kind, &effects(*kind))).collect(),
            together: false,
            colors: 1,
            rainbow_only: vec![Effect::Wave, Effect::Ring],
            speeds: true,
            saves: self.can & CAN_SAVE != 0,
            raw: Vec::new(),
        })
    }

    fn write(&mut self, part: &Part, save: bool) -> Result<(), HidError> {
        if part.lights.len() != self.lights.len() {
            return Err(HidError::Failed);
        }
        let mut ok = true;
        if !self.ready {
            if self.can & HAS_LAMP_ARRAY != 0 {
                // Windows' Dynamic Lighting would draw over it
                ok &= self.dev.set_feature(&[ID, 0x48, 0]);
            }
            // no following the sound, and the headers under the chip's own effects
            ok &= self.dev.set_feature(&[ID, 0x31, 0]) && self.dev.set_feature(&[ID, 0x32, 0]);
            self.dev.pause(50);
            self.ready = ok;
        }
        let mut shown = [0u8; 4];
        for ((_, _, number), l) in self.lights.iter().zip(&part.lights).filter(|(_, l)| l.known) {
            let p = packet(self.product, *number, &l.setting);
            ok &= self.dev.set_feature(&p);
            for (a, b) in shown.iter_mut().zip(&p[2..6]) {
                *a |= b;
            }
        }
        ok &= self.dev.set_feature(&[&[ID, 0x28][..], &shown].concat());
        if save && self.can & CAN_SAVE != 0 {
            ok &= self.dev.set_feature(&[ID, 0x47, 1]);
            self.dev.pause(20);
            ok &= self.dev.set_feature(&[ID, 0x5E, 0]);
        }
        if ok { Ok(()) } else { Err(HidError::Failed) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::fake::Fake;
    use crate::lights::{LightId, Lights};
    use crate::model::Rgb;

    fn chip(can: u8) -> Fake {
        let mut r = vec![0; 64];
        (r[0], r[11]) = (ID, can);
        Fake::with_feature(r)
    }

    #[test]
    fn a_header_is_set_alone() {
        let mut c = Gigabyte::open(chip(1), 0x5702).unwrap();
        let mut l = Lights { parts: vec![c.read().unwrap()] };
        assert_eq!(l.parts[0].lights[1].name, "D_LED2");
        c.dev.sent.borrow_mut().clear();
        l.set(LightId { part: 0, light: 1 }, &Setting { colors: vec![Rgb::new(1, 2, 3)], ..Setting::default() });
        c.write(&l.parts[0], true).unwrap();
        let sent = c.dev.sent.borrow();
        let p = &sent[2];
        assert_eq!(p[..18], [ID, 0x26, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 1, 255, 0, 3, 2, 1, 0]);
        assert_eq!(sent[3], [ID, 0x28, 0x40, 0, 0, 0]);
        assert_eq!((&sent[4][..], &sent[5][..]), (&[ID, 0x47, 1][..], &[ID, 0x5E, 0][..]));
        assert_eq!(sent.len(), 6);
    }

    #[test]
    fn a_chip_that_cannot_save_is_not_asked_to() {
        let mut c = Gigabyte::open(chip(0), 0x8297).unwrap();
        let mut l = Lights { parts: vec![c.read().unwrap()] };
        assert!(!l.parts[0].saves);
        l.set_all(&Setting { effect: Effect::Wave, ..Setting::default() });
        c.write(&l.parts[0], true).unwrap();
        assert!(!c.dev.sent.borrow().iter().any(|p| matches!(p[1], 0x47 | 0x5E)));
        // a light that has no wave stays static
        assert_eq!(l.parts[0].lights[2].setting.effect, Effect::Static);
    }

    #[test]
    fn numbers_above_seven_use_the_second_block() {
        let p = packet(0x5711, 8, &Setting::default());
        assert_eq!(p[1..6], [0x90, 0, 1, 0, 0]);
    }
}
