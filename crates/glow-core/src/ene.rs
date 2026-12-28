//! RGB memory with an ENE controller (what Mystic Light calls ENE_DRAM_DDR5), over SMBus.
//!
//! The memory's own SPD and power chips sit on the same bus, and a stray write there can make a module unusable. So:
//! * [`Addr`] exists only for 0x70 to 0x77. SPD (0x50..), its hub and the power chip (0x48..) cannot be named at all.
//! * [`Reg`] lists the registers that are ever written: colours, effect, apply, save, and the controller's own address.
//! * A chip is written to only after it answered as an ENE controller and gave a firmware name from [`FIRMWARE`].
//! * Every write is read back. The first difference ends the job, and nothing goes to flash before every module agreed.

use serde::{Deserialize, Serialize};

use crate::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Addr(u8);

impl Addr {
    /// Where every module's controller listens until it is given an address of its own.
    pub const SHARED: Addr = Addr(0x77);

    pub fn new(a: u8) -> Option<Addr> {
        (0x70..=0x77).contains(&a).then_some(Addr(a))
    }

    pub fn get(self) -> u8 {
        self.0
    }

    fn all() -> impl Iterator<Item = Addr> {
        (0x70..=0x77).map(Addr)
    }
}

/// The bus did not carry the transfer out (no answer, collision, timeout).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusError;

/// The four transfers this needs, to lighting addresses only.
pub trait SmBus {
    fn read_byte(&self, addr: Addr) -> Result<u8, BusError>;
    fn read_byte_data(&self, addr: Addr, command: u8) -> Result<u8, BusError>;
    fn write_byte_data(&self, addr: Addr, command: u8, value: u8) -> Result<(), BusError>;
    fn write_word_data(&self, addr: Addr, command: u8, value: u16) -> Result<(), BusError>;
    fn pause(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum RamError {
    /// Another lighting program is running: two of them on one bus.
    OtherProgram,
    DriverMissing,
    /// The driver is there but its SMBus module does not take this chipset.
    Unsupported,
    /// Another program held the bus too long.
    Busy,
    NothingFound,
    /// Lighting chips answered, with firmware this program does not know. Nothing was written.
    UnknownFirmware { name: String },
    Io { address: u8 },
    /// A value read back differently. Nothing was saved to flash.
    Mismatch { address: u8 },
    BadRequest,
}

/// Where a firmware keeps its effect colours, and for how many LEDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    colors: u16,
    max_leds: u8,
}

const V1: Layout = Layout { colors: 0x8010, max_leds: 5 };
const V2: Layout = Layout { colors: 0x8160, max_leds: 10 };

/// The memory controllers whose registers are known.
const FIRMWARE: &[(&str, Layout)] = &[("DIMM_LED-0102", V1), ("DIMM_LED-0103", V1), ("AUDA0-E6K5-0101", V2)];

const NAME: u16 = 0x1000;
const MICRON: u16 = 0x1030;
const LED_COUNT: u16 = 0x1C02;

/// Every register that is ever written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reg {
    /// Byte `n` of the effect colours.
    Color(Layout, u8),
    Direct,
    Mode,
    Speed,
    Direction,
    Apply,
    Slot,
    Address,
}

impl Reg {
    fn at(self) -> u16 {
        match self {
            Reg::Color(l, n) => l.colors + u16::from(n.min(l.max_leds * 3 - 1)),
            Reg::Direct => 0x8020,
            Reg::Mode => 0x8021,
            Reg::Speed => 0x8022,
            Reg::Direction => 0x8023,
            Reg::Apply => 0x80A0,
            Reg::Slot => 0x80F8,
            Reg::Address => 0x80F9,
        }
    }
}

const APPLY: u8 = 0x01;
const SAVE: u8 = 0xAA;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stick {
    pub addr: Addr,
    pub name: String,
    pub leds: u8,
    layout: Layout,
}

fn retry<T>(bus: &impl SmBus, mut f: impl FnMut() -> Result<T, BusError>) -> Result<T, BusError> {
    for _ in 0..2 {
        if let Ok(v) = f() {
            return Ok(v);
        }
        bus.pause(2);
    }
    f()
}

/// Reading a register means naming it first; naming it twice does no harm, so a read may be tried again.
fn read(bus: &impl SmBus, a: Addr, reg: u16) -> Result<u8, RamError> {
    retry(bus, || {
        bus.write_word_data(a, 0x00, reg.swap_bytes())?;
        bus.read_byte_data(a, 0x81)
    })
    .map_err(|_| RamError::Io { address: a.0 })
}

/// A write is never tried again: after an error nobody knows what the chip took.
fn write(bus: &impl SmBus, a: Addr, reg: Reg, value: u8) -> Result<(), RamError> {
    let err = |_| RamError::Io { address: a.0 };
    bus.write_word_data(a, 0x00, reg.at().swap_bytes()).map_err(err)?;
    bus.write_byte_data(a, 0x01, value).map_err(err)
}

fn write_checked(bus: &impl SmBus, a: Addr, reg: Reg, value: u8) -> Result<(), RamError> {
    write(bus, a, reg, value)?;
    if read(bus, a, reg.at())? == value { Ok(()) } else { Err(RamError::Mismatch { address: a.0 }) }
}

fn read_text(bus: &impl SmBus, a: Addr, reg: u16) -> Result<String, RamError> {
    let mut s = String::new();
    for i in 0..16 {
        match read(bus, a, reg + i)? {
            0 => break,
            c @ 0x20..=0x7e => s.push(c as char),
            _ => s.push('?'),
        }
    }
    Ok(s)
}

/// An ENE controller counts 0 to 15 at 0xA0 to 0xAF. Plain reads, nothing is written.
fn is_ene(bus: &impl SmBus, a: Addr) -> bool {
    (0..16).all(|i| retry(bus, || bus.read_byte_data(a, 0xA0 + i)) == Ok(i))
}

/// `Ok(None)`: not an ENE controller. `Err(UnknownFirmware)`: one, but not known here.
fn identify(bus: &impl SmBus, a: Addr) -> Result<Option<Stick>, RamError> {
    if bus.read_byte(a).is_err() || !is_ene(bus, a) {
        return Ok(None);
    }
    let name = read_text(bus, a, NAME)?;
    // Micron's own modules look alike at first and speak otherwise
    if read_text(bus, a, MICRON)?.starts_with("Micron") {
        return Err(RamError::UnknownFirmware { name: format!("Micron {name}") });
    }
    let Some((_, layout)) = FIRMWARE.iter().find(|(n, _)| *n == name) else {
        return Err(RamError::UnknownFirmware { name });
    };
    let leds = read(bus, a, LED_COUNT)?;
    if leds == 0 || leds > layout.max_leds {
        return Err(RamError::UnknownFirmware { name: format!("{name}, {leds} LED") });
    }
    Ok(Some(Stick { addr: a, name, leds, layout: *layout }))
}

/// Finds the modules, giving those that still share 0x77 (after a cold start) an address each.
pub fn discover(bus: &impl SmBus) -> Result<Vec<Stick>, RamError> {
    for slot in 0..8 {
        if identify(bus, Addr::SHARED)?.is_none() {
            break;
        }
        // the slot a module is not in simply leaves the address free for the next one
        let Some(free) = Addr::all().find(|a| *a != Addr::SHARED && bus.read_byte(*a).is_err()) else { break };
        write(bus, Addr::SHARED, Reg::Slot, slot)?;
        write(bus, Addr::SHARED, Reg::Address, free.0 << 1)?;
        bus.pause(1);
    }
    let mut found = Vec::new();
    let mut unknown = None;
    for a in Addr::all() {
        match identify(bus, a) {
            Ok(Some(s)) => found.push(s),
            Ok(None) => {}
            Err(e) => unknown = Some(e),
        }
    }
    match (found.is_empty(), unknown) {
        (false, _) => Ok(found),
        (true, Some(e)) => Err(e),
        (true, None) => Err(RamError::NothingFound),
    }
}

/// The controller's own effects that come closest to the motherboard's.
fn mode(s: &Setting) -> u8 {
    match s.effect {
        Effect::Off => 0,
        Effect::Static => 1,
        Effect::Breathing if s.rainbow => 6,
        Effect::Breathing => 2,
        Effect::Lightning => 3,
        Effect::Ring => 4,
        Effect::Wave => 5,
        Effect::Meteor if s.rainbow => 8,
        Effect::Meteor => 7,
        Effect::Fire => 13,
    }
}

/// Puts a look on every module; `save` also keeps it in their flash. All or an error, never quietly half.
pub fn apply(bus: &impl SmBus, sticks: &[Stick], s: &Setting, save: bool) -> Result<(), RamError> {
    let colors: Vec<Rgb> = s.used_colors().iter().map(|c| c.dimmed(s.brightness, MAX_BRIGHTNESS)).collect();
    for st in sticks {
        for led in 0..st.leds {
            let c = colors[usize::from(led) * colors.len() / usize::from(st.leds)];
            // red, blue, green: the chip's order
            for (i, v) in [c.r, c.b, c.g].into_iter().enumerate() {
                write_checked(bus, st.addr, Reg::Color(st.layout, led * 3 + i as u8), v)?;
            }
        }
        write_checked(bus, st.addr, Reg::Direct, 0)?;
        write_checked(bus, st.addr, Reg::Mode, mode(s))?;
        // 0 is the fastest here, 4 the slowest
        write_checked(bus, st.addr, Reg::Speed, 4 - 2 * s.speed.min(2))?;
        write_checked(bus, st.addr, Reg::Direction, 0)?;
        write(bus, st.addr, Reg::Apply, APPLY)?;
    }
    if save {
        for st in sticks {
            bus.pause(20);
            write(bus, st.addr, Reg::Apply, SAVE)?;
        }
        bus.pause(100);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    struct Chip {
        slot: u8,
        addr: u8,
        ptr: u16,
        regs: HashMap<u16, u8>,
        /// This register takes no writes.
        stuck: Option<u16>,
    }

    struct Fake {
        chips: RefCell<Vec<Chip>>,
        /// (address, register, value) of every register write.
        log: RefCell<Vec<(u8, u16, u8)>>,
    }

    fn chip(slot: u8, addr: u8, name: &str) -> Chip {
        let mut regs: HashMap<u16, u8> = name.bytes().enumerate().map(|(i, b)| (NAME + i as u16, b)).collect();
        regs.insert(LED_COUNT, 8);
        Chip { slot, addr, ptr: 0, regs, stuck: None }
    }

    fn fake(chips: Vec<Chip>) -> Fake {
        Fake { chips: RefCell::new(chips), log: RefCell::default() }
    }

    const KNOWN: &str = "AUDA0-E6K5-0101";

    impl SmBus for Fake {
        fn read_byte(&self, a: Addr) -> Result<u8, BusError> {
            self.chips.borrow().iter().find(|c| c.addr == a.0).map(|_| 0).ok_or(BusError)
        }
        fn read_byte_data(&self, a: Addr, cmd: u8) -> Result<u8, BusError> {
            let chips = self.chips.borrow();
            let c = chips.iter().find(|c| c.addr == a.0).ok_or(BusError)?;
            Ok(match cmd {
                0xA0..=0xAF => cmd - 0xA0,
                0x81 => c.regs.get(&c.ptr).copied().unwrap_or(0),
                _ => 0xff,
            })
        }
        fn write_byte_data(&self, a: Addr, cmd: u8, v: u8) -> Result<(), BusError> {
            assert_eq!(cmd, 0x01);
            let mut chips = self.chips.borrow_mut();
            let mut any = false;
            for c in chips.iter_mut().filter(|c| c.addr == a.0) {
                any = true;
                self.log.borrow_mut().push((a.0, c.ptr, v));
                if c.stuck != Some(c.ptr) {
                    c.regs.insert(c.ptr, v);
                }
                if c.ptr == 0x80F9 && c.regs.get(&0x80F8) == Some(&c.slot) {
                    c.addr = v >> 1;
                }
            }
            any.then_some(()).ok_or(BusError)
        }
        fn write_word_data(&self, a: Addr, cmd: u8, v: u16) -> Result<(), BusError> {
            assert_eq!(cmd, 0x00);
            let mut any = false;
            for c in self.chips.borrow_mut().iter_mut().filter(|c| c.addr == a.0) {
                c.ptr = v.swap_bytes();
                any = true;
            }
            any.then_some(()).ok_or(BusError)
        }
        fn pause(&self, _: u64) {}
    }

    #[test]
    fn memory_chips_that_are_not_lights_have_no_address_here() {
        for a in (0..=0xff).filter(|a| !(0x70..=0x77).contains(a)) {
            assert_eq!(Addr::new(a), None, "{a:#x}");
        }
        assert!(Addr::new(0x70).is_some());
    }

    #[test]
    fn two_modules_on_the_shared_address_are_told_apart() {
        let bus = fake(vec![chip(1, 0x77, KNOWN), chip(3, 0x77, KNOWN)]);
        let s = discover(&bus).unwrap();
        assert_eq!(s.iter().map(|s| s.addr.0).collect::<Vec<_>>(), [0x70, 0x71]);
        assert_eq!(s[0].leds, 8);
        // a second look finds them where they are and writes nothing
        bus.log.borrow_mut().clear();
        assert_eq!(discover(&bus).unwrap(), s);
        assert!(bus.log.borrow().is_empty());
    }

    #[test]
    fn unknown_firmware_is_never_written_to() {
        let bus = fake(vec![chip(1, 0x77, "AUDA0-NEW-9999"), chip(3, 0x70, "AUDA0-NEW-9999")]);
        assert_eq!(discover(&bus), Err(RamError::UnknownFirmware { name: "AUDA0-NEW-9999".into() }));
        assert!(bus.log.borrow().is_empty());
        assert_eq!(discover(&fake(vec![])), Err(RamError::NothingFound));
    }

    #[test]
    fn colours_go_out_red_blue_green_and_are_saved_once_per_module() {
        let bus = fake(vec![chip(1, 0x70, KNOWN), chip(3, 0x71, KNOWN)]);
        let s = Setting { colors: vec![Rgb::new(10, 20, 30)], ..Setting::default() };
        let sticks = discover(&bus).unwrap();
        apply(&bus, &sticks, &s, true).unwrap();
        for c in bus.chips.borrow().iter() {
            assert_eq!([0, 1, 2, 21, 22, 23].map(|i| c.regs[&(0x8160 + i)]), [10, 30, 20, 10, 30, 20]);
            assert_eq!(c.regs[&0x8021], 1);
        }
        let log = bus.log.borrow();
        let saves: Vec<u8> = log.iter().filter(|(_, r, v)| (*r, *v) == (0x80A0, SAVE)).map(|(a, ..)| *a).collect();
        assert_eq!(saves, [0x70, 0x71]);
        assert!(log.iter().all(|(_, r, _)| (0x8020..=0x80A0).contains(r) || (0x8160..0x8178).contains(r)));
    }

    #[test]
    fn a_module_that_does_not_take_a_value_stops_the_job_before_any_save() {
        let mut bad = chip(3, 0x71, KNOWN);
        bad.stuck = Some(0x8160);
        let bus = fake(vec![chip(1, 0x70, KNOWN), bad]);
        let sticks = discover(&bus).unwrap();
        assert_eq!(apply(&bus, &sticks, &Setting::default(), true), Err(RamError::Mismatch { address: 0x71 }));
        assert!(!bus.log.borrow().iter().any(|(_, r, v)| (*r, *v) == (0x80A0, SAVE)));
    }

    #[test]
    fn brightness_dims_the_colour_itself() {
        let bus = fake(vec![chip(1, 0x70, KNOWN)]);
        let s = Setting { colors: vec![Rgb::new(250, 0, 100)], brightness: 1, ..Setting::default() };
        apply(&bus, &discover(&bus).unwrap(), &s, false).unwrap();
        assert_eq!(bus.chips.borrow()[0].regs[&0x8160], 50);
        assert_eq!(bus.chips.borrow()[0].regs[&0x8161], 20);
    }
}
