//! Finds the motherboard's lighting controllers and speaks to each in its own way.
//!
//! A controller is taken only when its USB ids, its HID usage and its first answer all fit. Finding one writes nothing
//! to it but questions.

use crate::hid::{self, Device, HidError};
use crate::lights::{LightId, Lights, Part};
use crate::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};
use crate::{asrock, asus, gigabyte, msi, msi_older};

pub trait Controller: Send {
    /// The lights as they are now, or as far as the controller can tell.
    fn read(&mut self) -> Result<Part, HidError>;
    /// Shows a state, and with `save` asks the controller to keep it without power.
    fn write(&mut self, part: &Part, save: bool) -> Result<(), HidError>;
    /// Draws one picture of a live effect: for each light its LEDs, or `None` for a light that keeps its look. Nothing is
    /// saved, and the next `write` ends it. A controller that cannot take single LEDs shows one colour a light.
    fn draw(&mut self, part: &Part, picture: &[Option<Vec<Rgb>>]) -> Result<(), HidError> {
        let mut p = part.clone();
        p.together = false;
        for (l, colors) in p.lights.iter_mut().zip(picture) {
            if let Some(c) = colors.as_ref().and_then(|c| c.first()) {
                let steady = Setting { effect: Effect::Static, colors: vec![*c], brightness: MAX_BRIGHTNESS, speed: 1, rainbow: false };
                (l.setting, l.known) = (steady, true);
            }
        }
        self.write(&p, false)
    }
}

pub const MSI: u16 = 0x1462;
pub const MSI_COMMON: u16 = 0x0DB0;
pub const ASUS: u16 = 0x0B05;
pub const ITE: u16 = 0x048D;
pub const GIGABYTE: u16 = 0x0414;
pub const ASROCK: u16 = 0x26CE;

/// `None`: nothing of ours. `Some(None)`: a known maker's controller that cannot be used.
fn try_open(path: &[u16], d: &Device) -> Option<Option<Box<dyn Controller>>> {
    let boxed = |c: Option<Box<dyn Controller>>| Some(c);
    match (d.vendor, d.product_id, d.usage_page, d.usage) {
        (MSI_COMMON, 0x0076, 0xFF00 | 0x0001, _) | (MSI, _, 0x0001, 0x00) if d.product.eq_ignore_ascii_case("MYSTIC LIGHT") => {
            let model = if d.vendor == MSI { d.product_id } else { msi_older::model(&d.serial) };
            if let Some(c) = hid::open_for_use(path).and_then(|d| msi_older::Older::open(d, model)) {
                return boxed(Some(Box::new(c)));
            }
            boxed(hid::open_for_use(path).and_then(msi::Msi::open).map(|c| Box::new(c) as _))
        }
        (ASUS, id, page, usage) if asus::IDS.contains(&id) => {
            // this one has a second interface that is not the lights
            if id == 0x19AF && (page, usage) != (0xFF72, 0xA1) {
                return None;
            }
            boxed(hid::open_for_use(path).and_then(asus::Asus::open).map(|c| Box::new(c) as _))
        }
        (ITE, 0x8297 | 0x8950 | 0x5702 | 0x5711, 0xFF89, 0xCC) | (GIGABYTE, 0xA100, 0xFF89, 0xCC) => {
            boxed(hid::open_for_use(path).and_then(|h| gigabyte::Gigabyte::open(h, d.product_id)).map(|c| Box::new(c) as _))
        }
        (ASROCK, 0x01A2 | 0x01A6, _, _) => {
            boxed(hid::open_for_use(path).and_then(asrock::Asrock::open).map(|c| Box::new(c) as _))
        }
        _ => None,
    }
}

pub struct Boards {
    found: Vec<Box<dyn Controller>>,
    /// What each was last sent, so that a change to one controller does not disturb the others.
    sent: Vec<Option<Part>>,
}

impl Boards {
    pub fn open() -> Result<Boards, HidError> {
        let mut found = Vec::new();
        let mut other = false;
        for (path, d) in hid::devices() {
            match try_open(&path, &d) {
                Some(Some(c)) => found.push(c),
                Some(None) => other = true,
                None => {}
            }
        }
        if found.is_empty() {
            return Err(if other { HidError::OtherFamily } else { HidError::NotFound });
        }
        Ok(Boards { sent: vec![None; found.len()], found })
    }

    pub fn read(&mut self) -> Result<Lights, HidError> {
        let parts = self.found.iter_mut().map(|c| c.read()).collect::<Result<Vec<_>, _>>()?;
        self.sent = parts.iter().cloned().map(Some).collect();
        Ok(Lights { parts })
    }

    pub fn write(&mut self, lights: &Lights, save: bool) -> Result<(), HidError> {
        if lights.parts.len() != self.found.len() {
            return Err(HidError::Failed);
        }
        for ((c, sent), p) in self.found.iter_mut().zip(&mut self.sent).zip(&lights.parts) {
            let asked = p.lights.iter().any(|l| l.known);
            if asked && (save || sent.as_ref() != Some(p)) {
                *sent = None;
                c.write(p, save)?;
                *sent = Some(p.clone());
            }
        }
        Ok(())
    }
}

impl Boards {
    /// One picture of a live effect. `lights` are the looks underneath, for the lights that are not in it.
    pub fn draw(&mut self, lights: &Lights, picture: &[(LightId, Vec<Rgb>)]) -> Result<(), HidError> {
        if lights.parts.len() != self.found.len() {
            return Err(HidError::Failed);
        }
        for (part, ((c, sent), p)) in self.found.iter_mut().zip(&mut self.sent).zip(&lights.parts).enumerate() {
            let mut all = vec![None; p.lights.len()];
            for (id, colors) in picture.iter().filter(|(id, _)| id.part == part) {
                if let Some(slot) = all.get_mut(id.light) {
                    *slot = Some(colors.clone());
                }
            }
            if all.iter().any(Option::is_some) {
                *sent = None;
                c.draw(p, &all)?;
            }
        }
        Ok(())
    }
}

/// What to put in a bug report when a board is not supported: its name and the USB ids that may be its lights. No serial
/// numbers.
pub fn report() -> String {
    let (maker, model) = crate::sys::board_name();
    let mut v: Vec<String> = hid::devices()
        .into_iter()
        .map(|(_, d)| d)
        .filter(|d| {
            matches!(d.vendor, MSI | MSI_COMMON | ASUS | ITE | GIGABYTE | ASROCK) || d.usage_page == 0x59 || d.usage_page >= 0xFF00
        })
        .map(|d| format!("{:04X}:{:04X} usage {:04X}/{:04X} {}", d.vendor, d.product_id, d.usage_page, d.usage, d.product))
        .collect();
    v.sort();
    v.dedup();
    format!("rustyglow {}\n{maker} {model}\n{}\n", env!("CARGO_PKG_VERSION"), v.join("\n"))
}
