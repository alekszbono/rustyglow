//! ASUS Aura motherboards over USB. The controller runs the effects itself but cannot say which one is on.
//!
//! Reports are 65 bytes and start with 0xEC. A table (0xB0) tells how many LEDs and headers there are, and 0x31/0xB1
//! which effect channel drives what. An effect is set with 0x35 and its colours with 0x36, once for the running computer
//! and, for the board's own lights, once more for when it is off; 0x3F keeps both.

use crate::board::Controller;
use crate::hid::{Hid, HidError};
use crate::lights::{Kind, Light, Maker, Part};
use crate::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};

pub const IDS: [u16; 5] = [0x18F3, 0x1939, 0x19AF, 0x1AA6, 0x1BED];

const EFFECTS: [Effect; 7] =
    [Effect::Static, Effect::Breathing, Effect::Wave, Effect::Ring, Effect::Meteor, Effect::Lightning, Effect::Off];

fn mode(s: &Setting) -> u8 {
    match s.effect {
        Effect::Off => 0,
        Effect::Static | Effect::Fire => 1,
        Effect::Breathing if s.rainbow => 6,
        Effect::Breathing => 2,
        Effect::Lightning => 3,
        Effect::Ring => 4,
        Effect::Wave => 5,
        Effect::Meteor if s.rainbow => 8,
        Effect::Meteor => 7,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Channel {
    effect: u8,
    kind: Kind,
    /// Its place among the sixteen colours the controller has.
    first: u8,
    leds: u8,
}

/// `table` is the configuration table, `told` the channels as `(number, type)`.
fn channels(table: &[u8], told: &[(u8, u8)], firmware: &str) -> Option<Vec<Channel>> {
    let (onboard, headers) = (*table.get(0x1B)?, table[0x02]);
    if usize::from(onboard) + usize::from(headers) > 16 || onboard + headers == 0 {
        return None;
    }
    let fixed = told.iter().find(|(_, t)| t & 0xF0 == 0x10).map(|(c, _)| *c);
    let header = |i: u8| told.iter().find(|(_, t)| *t == 0x20 | i).map(|(c, _)| *c);
    let use_told = !told.is_empty() && (onboard == 0 || fixed.is_some()) && (0..headers).all(|i| header(i).is_some());
    // without an answer: the board first, except on one firmware that counts the headers first
    let headers_first = firmware.starts_with("AULA3-AR32");
    let mut v = Vec::new();
    if onboard > 0 {
        let effect = if use_told { fixed? } else if headers_first { headers } else { 0 };
        v.push(Channel { effect, kind: Kind::Board, first: 0, leds: onboard });
    }
    for i in 0..headers {
        let effect = if use_told { header(i)? } else { i + u8::from(onboard > 0 && !headers_first) };
        v.push(Channel { effect, kind: Kind::Argb, first: onboard + i, leds: 1 });
    }
    Some(v)
}

pub struct Asus<H> {
    dev: H,
    channels: Vec<Channel>,
    ready: bool,
    /// The lights that are drawn on.
    drawn: Vec<bool>,
}

impl<H: Hid> Asus<H> {
    pub fn open(dev: H) -> Option<Asus<H>> {
        let table = dev.ask(&[0xEC, 0xB0], |a| a.len() >= 64 && a[1] == 0x30)?;
        let firmware = dev.ask(&[0xEC, 0x82], |a| a.len() >= 18 && a[1] == 0x02).unwrap_or_default();
        let firmware = String::from_utf8_lossy(firmware.get(2..18).unwrap_or_default()).into_owned();
        let mut told = Vec::new();
        for c in 0..16 {
            dev.send(&[0xEC, 0x31, c]);
            match dev.ask(&[0xEC, 0xB1], |a| a.len() > 3 && a[1] == 0x31 && a[2] == c) {
                Some(a) if a[3] != 0 => told.push((c, a[3])),
                _ => break,
            }
        }
        let channels = channels(&table[4..], &told, &firmware)?;
        Some(Asus { dev, channels, ready: false, drawn: Vec::new() })
    }

    fn get_ready(&mut self) -> Result<(), HidError> {
        if !self.ready {
            // the headers' first protocol, the one every strip understands
            if !self.dev.send(&[0xEC, 0x52, 0x53, 0x00, 0x01]) {
                return Err(HidError::Failed);
            }
            self.dev.receive(100);
            self.dev.pause(50);
            self.ready = true;
        }
        Ok(())
    }

    fn show(&self, c: Channel, s: &Setting, when_off: bool) -> bool {
        let effect = [0xEC, 0x35, c.effect, 0, when_off.into(), mode(s)];
        let color = if s.effect == Effect::Off { Default::default() } else { s.used_colors()[0].dimmed(s.brightness, MAX_BRIGHTNESS) };
        let mask = ((1u32 << c.leds) - 1) << c.first;
        let mut colors = vec![0xEC, 0x36, (mask >> 8) as u8, mask as u8, when_off.into()];
        colors.resize(5 + 3 * usize::from(c.first), 0);
        colors.extend([color.r, color.g, color.b].repeat(c.leds.into()));
        self.dev.send(&effect) && self.dev.send(&colors)
    }
}

impl<H: Hid + Send> Controller for Asus<H> {
    fn read(&mut self) -> Result<Part, HidError> {
        let lights = self.channels.iter().map(|c| match c.kind {
            Kind::Argb => {
                let first = self.channels.iter().find(|c| c.kind == Kind::Argb).map_or(0, |c| c.first);
                Light::unknown(format!("ARGB {}", c.first - first + 1), c.kind, &EFFECTS)
            }
            // the 12 V headers are on the same channel
            _ => Light::unknown("Board + RGB", c.kind, &EFFECTS),
        });
        Ok(Part {
            maker: Maker::Asus,
            lights: lights.collect(),
            together: false,
            colors: 1,
            rainbow_only: vec![Effect::Wave, Effect::Ring],
            speeds: false,
            saves: true,
            raw: Vec::new(),
        })
    }

    fn write(&mut self, part: &Part, save: bool) -> Result<(), HidError> {
        if part.lights.len() != self.channels.len() {
            return Err(HidError::Failed);
        }
        self.get_ready()?;
        self.drawn.clear();
        let mut ok = true;
        for (c, l) in self.channels.iter().zip(&part.lights).filter(|(_, l)| l.known) {
            ok &= self.show(*c, &l.setting, false);
            if save && c.kind == Kind::Board {
                ok &= self.show(*c, &l.setting, true);
            }
        }
        if save {
            ok &= self.dev.send(&[0xEC, 0x3F, 0x55]);
        }
        if ok { Ok(()) } else { Err(HidError::Failed) }
    }

    /// Effect 0xFF shows what 0x40 brings, twenty LEDs at a time.
    fn draw(&mut self, part: &Part, picture: &[Option<Vec<Rgb>>]) -> Result<(), HidError> {
        if part.lights.len() != self.channels.len() || picture.len() != self.channels.len() {
            return Err(HidError::Failed);
        }
        self.get_ready()?;
        let now: Vec<bool> = picture.iter().map(Option::is_some).collect();
        let begin = self.drawn != now;
        let first = self.channels.iter().find(|c| c.kind == Kind::Argb).map_or(0, |c| c.first);
        let mut ok = true;
        for (c, colors) in self.channels.iter().zip(picture) {
            let Some(colors) = colors.as_ref().filter(|c| !c.is_empty()) else { continue };
            if begin {
                ok &= self.dev.send(&[0xEC, 0x35, c.effect, 0, 0, 0xFF]);
            }
            let (area, colors) = match c.kind {
                Kind::Argb => (c.first - first, &colors[..colors.len().min(120)]),
                _ => (4, &vec![colors[0]; c.leds.into()][..]),
            };
            let packets = colors.chunks(20).enumerate();
            let last = packets.len() - 1;
            for (i, leds) in packets {
                let mut r = vec![0xEC, 0x40, area | if i == last { 0x80 } else { 0 }, (i * 20) as u8, leds.len() as u8];
                r.extend(leds.iter().flat_map(|c| [c.r, c.g, c.b]));
                ok &= self.dev.send(&r);
            }
        }
        self.drawn = if ok { now } else { Vec::new() };
        if ok { Ok(()) } else { Err(HidError::Failed) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::fake::Fake;
    use crate::lights::{LightId, Lights};
    use crate::model::Rgb;

    fn table(onboard: u8, headers: u8) -> Vec<u8> {
        let mut t = vec![0; 60];
        (t[0x02], t[0x1B]) = (headers, onboard);
        t
    }

    fn board() -> Fake {
        Fake::answering(|q| match q[1] {
            0xB0 => Some([vec![0xEC, 0x30, 0, 0], table(3, 2), vec![0]].concat()),
            _ => None,
        })
    }

    #[test]
    fn channels_come_from_the_controller_or_from_the_usual_order() {
        let told = [(0, 0x10), (1, 0x10), (3, 0x20), (4, 0x21)];
        let effects = |t: &[(u8, u8)], fw| channels(&table(3, 2), t, fw).unwrap().iter().map(|c| c.effect).collect::<Vec<_>>();
        assert_eq!(effects(&told, "AULA3-AR32-0304"), [0, 3, 4]);
        assert_eq!(effects(&[], "AULA3-AR42-0207"), [0, 1, 2]);
        assert_eq!(effects(&[], "AULA3-AR32-0207"), [2, 0, 1]);
        assert!(channels(&table(0, 0), &[], "").is_none());
        assert!(channels(&table(15, 3), &[], "").is_none());
    }

    #[test]
    fn nothing_but_questions_until_a_light_is_changed() {
        let mut c = Asus::open(board()).unwrap();
        let part = c.read().unwrap();
        assert_eq!(part.lights.iter().map(|l| &*l.name).collect::<Vec<_>>(), ["Board + RGB", "ARGB 1", "ARGB 2"]);
        assert!(part.lights.iter().all(|l| !l.known));
        assert!(c.dev.sent.borrow().iter().all(|r| matches!(r[1], 0xB0 | 0x82 | 0x31 | 0xB1)));
    }

    #[test]
    fn a_header_is_drawn_on_twenty_leds_at_a_time() {
        let mut c = Asus::open(board()).unwrap();
        let part = c.read().unwrap();
        c.dev.sent.borrow_mut().clear();
        let picture = [Some(vec![Rgb::new(5, 6, 7)]), None, Some(vec![Rgb::new(1, 2, 3); 30])];
        c.draw(&part, &picture).unwrap();
        let first = c.dev.sent.borrow_mut().split_off(1);
        assert_eq!(first[0], [0xEC, 0x35, 0, 0, 0, 0xFF]);
        assert_eq!(first[1], [0xEC, 0x40, 0x84, 0, 3, 5, 6, 7, 5, 6, 7, 5, 6, 7]);
        assert_eq!(first[2], [0xEC, 0x35, 2, 0, 0, 0xFF]);
        assert_eq!((&first[3][..6], first[3].len()), (&[0xEC, 0x40, 0x01, 0, 20, 1][..], 65));
        assert_eq!((&first[4][..5], first.len()), (&[0xEC, 0x40, 0x81, 20, 10][..], 5));
        c.draw(&part, &picture).unwrap();
        // no hand-over the second time
        assert_eq!(c.dev.sent.borrow().len(), 1 + 3);
    }

    #[test]
    fn a_header_is_set_alone_and_saved() {
        let mut c = Asus::open(board()).unwrap();
        let mut l = Lights { parts: vec![c.read().unwrap()] };
        l.set(LightId { part: 0, light: 2 }, &Setting { colors: vec![Rgb::new(9, 8, 7)], ..Setting::default() });
        c.dev.sent.borrow_mut().clear();
        c.write(&l.parts[0], true).unwrap();
        let sent = c.dev.sent.borrow();
        assert_eq!(sent[1], [0xEC, 0x35, 2, 0, 0, 1]);
        // the fifth of the sixteen colours
        assert_eq!(sent[2][..5], [0xEC, 0x36, 0, 0b1_0000, 0]);
        assert_eq!(sent[2][5..], [&[0; 12][..], &[9, 8, 7]].concat());
        assert_eq!(sent[3], [0xEC, 0x3F, 0x55]);
        assert_eq!(sent.len(), 4);
    }
}
