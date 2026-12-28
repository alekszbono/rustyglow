//! The lighting state of a Mystic Light motherboard with the 761-byte feature report (MSI's AM5 and LGA1851 boards).
//!
//! Report 0x50 is the whole state: eighteen rows of sixteen bytes, one per header or light, and a last byte that is 1
//! when the controller should also keep the state in its flash. A row is
//! `effect, 4 x RGB, colour count - 1, options, LED count`; the options are
//! `sync 0x80 | reverse 0x40 | own colours 0x20 | brightness << 2 | speed`. Checked against what Mystic Light itself
//! left in the controller of an MS-7E62 (the dump in the tests).

use crate::board::Controller;
use crate::hid::{Hid, HidError};
use crate::lights::{Kind, Light, Maker, Part};
use crate::model::{Effect, MAX_BRIGHTNESS, MAX_SPEED, Rgb, Setting};

pub const REPORT_ID: u8 = 0x50;
pub const REPORT_LEN: usize = 290;

const ROW: usize = 16;
const ROWS: usize = 18;
const ALL_ROW: usize = 17;

const SYNC: u8 = 0x80;
const REVERSE: u8 = 0x40;
const OWN_COLORS: u8 = 0x20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Zone {
    Jrgb1,
    Jrgb2,
    Jargb1,
    Jargb2,
    Jargb3,
    EzConn,
    /// A light of the board itself, by its row: heat sink, I/O cover, onboard LEDs.
    Board(u8),
}

impl Zone {
    /// The headers every board of the family has.
    const HEADERS: [Zone; 5] = [Zone::Jrgb1, Zone::Jargb1, Zone::Jargb2, Zone::Jargb3, Zone::EzConn];

    fn row(self) -> usize {
        match self {
            Zone::Jargb1 => 0,
            Zone::Jargb2 => 1,
            Zone::Jargb3 => 2,
            Zone::EzConn => 3,
            Zone::Jrgb1 => 9,
            Zone::Jrgb2 => 10,
            Zone::Board(r) => usize::from(r).min(ALL_ROW - 1),
        }
    }

    fn kind(self) -> Kind {
        match self {
            Zone::Jrgb1 | Zone::Jrgb2 => Kind::Rgb,
            Zone::Jargb1 | Zone::Jargb2 | Zone::Jargb3 => Kind::Argb,
            Zone::EzConn => Kind::Fan,
            Zone::Board(_) => Kind::Board,
        }
    }

    /// Each LED has its own colour, and their number is the user's to say.
    pub fn addressable(self) -> bool {
        matches!(self.kind(), Kind::Argb | Kind::Fan)
    }

    pub fn name(self) -> String {
        match self {
            Zone::Jrgb1 => "JRGB1".into(),
            Zone::Jrgb2 => "JRGB2".into(),
            Zone::Jargb1 => "JARGB1".into(),
            Zone::Jargb2 => "JARGB2".into(),
            Zone::Jargb3 => "JARGB3".into(),
            Zone::EzConn => "EZ Conn".into(),
            Zone::Board(r @ 4..=8) => format!("Pipe {}", r - 3),
            Zone::Board(r) => format!("Onboard {}", r.saturating_sub(10)),
        }
    }
}

fn effect_byte(e: Effect) -> u8 {
    match e {
        Effect::Off => 0x00,
        Effect::Wave => 0x01,
        Effect::Static => 0x02,
        Effect::Fire => 0x03,
        Effect::Breathing => 0x04,
        Effect::Ring => 0x05,
        Effect::Lightning => 0x06,
        Effect::Meteor => 0x08,
    }
}

fn effect_from(b: u8) -> Effect {
    // 0x07 follows the sound and 0x09 is per-LED streaming: both need a program that keeps running
    Effect::ALL.into_iter().find(|e| effect_byte(*e) == b).unwrap_or(Effect::Static)
}

/// The whole state as the controller holds it. Rows this program does not know keep their bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame([u8; REPORT_LEN]);

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for r in 0..ROWS {
            writeln!(f, "{r:2} {:02x?}", self.row(r))?;
        }
        Ok(())
    }
}

impl Frame {
    /// A state as read from the controller. `None` for a short report, another report, or all zeroes.
    pub fn from_report(bytes: &[u8]) -> Option<Frame> {
        let mut f: [u8; REPORT_LEN] = bytes.get(..REPORT_LEN)?.try_into().ok()?;
        if f[0] != REPORT_ID || f[1..].iter().all(|b| *b == 0) {
            return None;
        }
        f[REPORT_LEN - 1] = 0;
        Some(Frame(f))
    }

    fn row(&self, r: usize) -> &[u8] {
        &self.0[1 + r * ROW..1 + (r + 1) * ROW]
    }

    fn row_mut(&mut self, r: usize) -> &mut [u8] {
        &mut self.0[1 + r * ROW..1 + (r + 1) * ROW]
    }

    /// The headers, and the board's own lights this board has something set for.
    pub fn zones(&self) -> Vec<Zone> {
        let mut v = Zone::HEADERS.to_vec();
        let extra = (4..=8).chain(11..=16).map(Zone::Board).chain([Zone::Jrgb2]);
        v.extend(extra.filter(|z| self.row(z.row()).iter().any(|b| *b != 0)));
        v
    }

    pub fn get(&self, zone: Zone) -> Setting {
        let row = self.row(zone.row());
        let effect = effect_from(row[0]);
        let n = (usize::from(row[13] & 0x03) + 1).min(effect.max_colors().max(1));
        Setting {
            effect,
            colors: row[1..13].chunks_exact(3).take(n).map(|c| Rgb::new(c[0], c[1], c[2])).collect(),
            brightness: ((row[14] >> 2) & 0x07).min(MAX_BRIGHTNESS),
            speed: (row[14] & 0x03).min(MAX_SPEED),
            rainbow: effect.moves() && row[14] & OWN_COLORS == 0,
        }
    }

    fn put(&mut self, r: usize, s: &Setting, sync: bool) {
        let colors = s.used_colors();
        let row = self.row_mut(r);
        row[0] = effect_byte(s.effect);
        for (i, c) in row[1..13].chunks_exact_mut(3).enumerate() {
            let rgb = colors[i.min(colors.len() - 1)];
            c.copy_from_slice(&[rgb.r, rgb.g, rgb.b]);
        }
        row[13] = (colors.len() - 1) as u8;
        row[14] = (row[14] & REVERSE)
            | if sync { SYNC } else { 0 }
            | if s.uses_rainbow() { 0 } else { OWN_COLORS }
            | (s.brightness.min(MAX_BRIGHTNESS) << 2)
            | s.speed.min(MAX_SPEED);
    }

    /// One zone on its own. The others stop running in step with it but keep their look.
    pub fn set(&mut self, zone: Zone, s: &Setting) {
        for z in self.zones() {
            self.row_mut(z.row())[14] &= !SYNC;
        }
        self.row_mut(ALL_ROW)[14] &= !SYNC;
        self.put(zone.row(), s, false);
    }

    /// Every zone the same and in step, as Mystic Light's "select all".
    pub fn set_all(&mut self, s: &Setting) {
        for z in self.zones() {
            self.put(z.row(), s, true);
        }
        self.put(ALL_ROW, s, true);
    }

    pub fn in_step(&self) -> bool {
        self.zones().iter().all(|z| self.row(z.row())[14] & SYNC != 0)
    }

    pub fn led_count(&self, zone: Zone) -> u8 {
        self.row(zone.row())[15]
    }

    pub fn set_led_count(&mut self, zone: Zone, n: u8) {
        if zone.addressable() {
            self.row_mut(zone.row())[15] = n.clamp(1, 240);
        }
    }

    pub fn report(&self, save: bool) -> [u8; REPORT_LEN] {
        let mut r = self.0;
        r[REPORT_LEN - 1] = u8::from(save);
        r
    }
}

impl Frame {
    fn part(&self) -> Part {
        let light = |z: Zone| Light {
            name: z.name(),
            kind: z.kind(),
            leds: z.addressable().then(|| self.led_count(z)),
            setting: self.get(z),
            known: true,
            effects: Effect::ALL.to_vec(),
        };
        Part {
            maker: Maker::Msi,
            lights: self.zones().into_iter().map(light).collect(),
            together: self.in_step(),
            colors: 4,
            rainbow_only: Vec::new(),
            speeds: true,
            saves: true,
            raw: self.0.to_vec(),
        }
    }

    /// The state a part asks for: the bytes it was read with, and over them only what is different now.
    fn of(part: &Part) -> Option<Frame> {
        let mut f = Frame::from_report(&part.raw)?;
        let zones = f.zones();
        if zones.len() != part.lights.len() {
            return None;
        }
        let was = f.part();
        if part.together {
            if !was.together || was.lights.iter().zip(&part.lights).any(|(a, b)| a.setting != b.setting) {
                f.set_all(&part.lights.first()?.setting);
            }
        } else {
            for ((z, a), b) in zones.iter().zip(&was.lights).zip(&part.lights) {
                if was.together || a.setting != b.setting {
                    f.set(*z, &b.setting);
                }
            }
        }
        for (z, l) in zones.iter().zip(&part.lights) {
            if let Some(n) = l.leds.filter(|n| *n != f.led_count(*z)) {
                f.set_led_count(*z, n);
            }
        }
        Some(f)
    }
}

pub struct Msi<H> {
    dev: H,
    switch_checked: bool,
}

impl<H: Hid> Msi<H> {
    pub fn open(dev: H) -> Option<Msi<H>> {
        // the older families answer 0x52 and this one does not
        (dev.feature(crate::msi_older::REPORT_ID).is_none_or(|r| r.len() < 100) && Frame::from_report(&dev.feature(REPORT_ID)?).is_some())
            .then_some(Msi { dev, switch_checked: false })
    }

    fn state(&self) -> Result<Frame, HidError> {
        self.dev.feature(REPORT_ID).and_then(|r| Frame::from_report(&r)).ok_or(HidError::Failed)
    }

    /// The controller has one switch for all its lights. If it is off, no state would show.
    fn lights_on(&self) {
        let mut ask = [0u8; 64];
        ask[..2].copy_from_slice(&[0x01, 0xBA]);
        if self.dev.ask(&ask, |a| a.len() > 6 && a[1] == 0x5A).is_some_and(|a| a[6] == 0) {
            let mut on = [0u8; 64];
            on[..2].copy_from_slice(&[0x01, 0xBB]);
            on[6] = 1;
            self.dev.send(&on);
            self.dev.receive(100);
        }
    }
}

impl<H: Hid + Send> Controller for Msi<H> {
    fn read(&mut self) -> Result<Part, HidError> {
        Ok(self.state()?.part())
    }

    fn write(&mut self, part: &Part, save: bool) -> Result<(), HidError> {
        let frame = Frame::of(part).ok_or(HidError::Failed)?;
        if !self.switch_checked {
            self.switch_checked = true;
            self.lights_on();
        }
        if !self.dev.set_feature(&frame.report(save)) {
            return Err(HidError::Failed);
        }
        if save {
            self.dev.pause(80);
            if self.state()? != frame {
                return Err(HidError::Overwritten);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEATURE_LEN: usize = 761;

    const RED: [u8; 16] = [2, 0xfd, 0, 0, 0xfd, 0, 0, 0xfd, 0, 0, 0xfd, 0, 0, 0, 0xb5, 0x1e];

    /// What Mystic Light left in this machine's MS-7E62: everything static red, in step, brightness 5.
    fn dump() -> Vec<u8> {
        let mut v = vec![0u8; FEATURE_LEN];
        v[0] = REPORT_ID;
        for r in [0, 1, 2, 3, 9, 17] {
            v[1 + r * ROW..1 + (r + 1) * ROW].copy_from_slice(&RED);
        }
        v[1 + 9 * ROW + 15] = 0;
        v[1 + 17 * ROW + 15] = 0;
        v
    }

    fn red() -> Setting {
        Setting { colors: vec![Rgb::new(0xfd, 0, 0)], ..Setting::default() }
    }

    #[test]
    fn mystic_lights_own_state_reads_back() {
        let f = Frame::from_report(&dump()).unwrap();
        assert_eq!(f.zones(), Zone::HEADERS);
        assert!(f.in_step());
        for z in f.zones() {
            assert_eq!(f.get(z), red());
        }
        assert_eq!(f.led_count(Zone::Jargb1), 30);
    }

    #[test]
    fn writing_the_same_look_gives_mystic_lights_bytes() {
        let mut f = Frame::from_report(&dump()).unwrap();
        f.set_all(&red());
        assert_eq!(f.report(false)[..], dump()[..REPORT_LEN]);
    }

    #[test]
    fn saving_changes_only_the_last_byte() {
        let f = Frame::from_report(&dump()).unwrap();
        let (a, b) = (f.report(false), f.report(true));
        assert_eq!(a[..REPORT_LEN - 1], b[..REPORT_LEN - 1]);
        assert_eq!((a[REPORT_LEN - 1], b[REPORT_LEN - 1]), (0, 1));
    }

    #[test]
    fn one_zone_changes_alone_and_every_effect_survives_the_trip() {
        let mut f = Frame::from_report(&dump()).unwrap();
        for effect in Effect::ALL {
            let colors = vec![Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)];
            let s = Setting { effect, colors, brightness: 3, speed: 2, rainbow: false };
            f.set(Zone::Jargb2, &s);
            let back = f.get(Zone::Jargb2);
            assert_eq!((back.effect, back.brightness, back.speed, back.rainbow), (effect, 3, 2, false));
            assert_eq!(back.colors, s.used_colors());
            assert_eq!(f.get(Zone::Jrgb1), red());
            assert!(!f.in_step());
        }
    }

    #[test]
    fn rows_this_program_does_not_show_keep_their_bytes() {
        let mut d = dump();
        // the all-lights row's reverse bit, and an LED count of a header
        d[1 + 17 * ROW + 14] |= REVERSE;
        d[1 + 3 * ROW + 15] = 77;
        let mut f = Frame::from_report(&d).unwrap();
        f.set_all(&Setting { effect: Effect::Wave, rainbow: true, ..Setting::default() });
        assert_ne!(f.report(false)[1 + 17 * ROW + 14] & REVERSE, 0);
        assert_eq!(f.led_count(Zone::EzConn), 77);
        assert!(f.get(Zone::EzConn).rainbow);
        assert!(f.report(false)[1 + 4 * ROW..1 + 9 * ROW].iter().all(|b| *b == 0));
    }

    #[test]
    fn a_boards_own_lights_show_up() {
        let mut d = dump();
        d[1 + 4 * ROW] = 2;
        assert!(Frame::from_report(&d).unwrap().zones().contains(&Zone::Board(4)));
    }

    #[test]
    fn bad_reports_are_refused() {
        assert!(Frame::from_report(&dump()[..200]).is_none());
        assert!(Frame::from_report(&[0; FEATURE_LEN]).is_none());
        let mut d = dump();
        d[0] = 0x52;
        assert!(Frame::from_report(&d).is_none());
        let mut empty = vec![0; FEATURE_LEN];
        empty[0] = REPORT_ID;
        assert!(Frame::from_report(&empty).is_none());
    }

    #[test]
    fn only_addressable_headers_take_a_led_count() {
        let mut f = Frame::from_report(&dump()).unwrap();
        f.set_led_count(Zone::Jrgb1, 9);
        assert_eq!(f.led_count(Zone::Jrgb1), 0);
        f.set_led_count(Zone::Jargb1, 0);
        assert_eq!(f.led_count(Zone::Jargb1), 1);
    }

    #[test]
    fn a_part_that_did_not_change_gives_back_every_byte() {
        let mut d = dump();
        d[1 + 11 * ROW..1 + 12 * ROW].copy_from_slice(&[9, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 3, 0xff, 7]);
        d[1 + ROW + 14] |= REVERSE;
        let f = Frame::from_report(&d).unwrap();
        let part = f.part();
        assert_eq!(Frame::of(&part).unwrap().report(false)[..], d[..REPORT_LEN]);

        // and after a change and back
        let mut lights = crate::lights::Lights { parts: vec![part.clone()] };
        lights.set_all(&Setting { effect: Effect::Fire, ..Setting::default() });
        assert_ne!(Frame::of(&lights.parts[0]).unwrap(), f);
        assert_eq!(Frame::of(&part).unwrap(), f);
    }

    #[test]
    fn a_part_changes_one_light_or_all() {
        let f = Frame::from_report(&dump()).unwrap();
        let mut lights = crate::lights::Lights { parts: vec![f.part()] };
        let blue = Setting { colors: vec![Rgb::new(0, 0, 255)], ..Setting::default() };
        let id = lights.iter().find(|(_, l)| l.name == "JARGB2").unwrap().0;
        lights.set(id, &blue);
        lights.set_leds(id, 60);
        let one = Frame::of(&lights.parts[0]).unwrap();
        assert_eq!((one.get(Zone::Jargb2), one.get(Zone::Jargb1)), (blue.clone(), red()));
        assert_eq!((one.led_count(Zone::Jargb2), one.in_step()), (60, false));

        lights.set_all(&blue);
        let all = Frame::of(&lights.parts[0]).unwrap();
        assert!(all.in_step() && all.zones().iter().all(|z| all.get(*z) == blue));
        assert_eq!(all.led_count(Zone::Jargb2), 60);
    }
}
