//! What a user can ask of a light, whatever hardware it is on.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn parse(s: &str) -> Option<Rgb> {
        let h = s.trim().trim_start_matches('#');
        if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(h, 16).ok()?;
        Some(Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }

    /// This colour at `level` of `max` brightness, for hardware that has no brightness of its own.
    pub fn dimmed(self, level: u8, max: u8) -> Rgb {
        let f = |c: u8| (u16::from(c) * u16::from(level.min(max)) / u16::from(max.max(1))) as u8;
        Rgb::new(f(self.r), f(self.g), f(self.b))
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Rgb, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::parse(&s).ok_or_else(|| serde::de::Error::custom("a colour is #RRGGBB"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Off,
    Static,
    Breathing,
    Wave,
    Ring,
    Fire,
    Lightning,
    Meteor,
}

impl Effect {
    pub const ALL: [Effect; 8] = [
        Effect::Static,
        Effect::Breathing,
        Effect::Wave,
        Effect::Ring,
        Effect::Meteor,
        Effect::Fire,
        Effect::Lightning,
        Effect::Off,
    ];

    /// How many colours of the user's the effect can use.
    pub fn max_colors(self) -> usize {
        match self {
            Effect::Off => 0,
            Effect::Static => 1,
            _ => MAX_COLORS,
        }
    }

    pub fn moves(self) -> bool {
        !matches!(self, Effect::Off | Effect::Static)
    }
}

pub const MAX_COLORS: usize = 4;
pub const MAX_BRIGHTNESS: u8 = 5;
/// 0 slow, 1 medium, 2 fast.
pub const MAX_SPEED: u8 = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub effect: Effect,
    pub colors: Vec<Rgb>,
    pub brightness: u8,
    pub speed: u8,
    /// The hardware's own rainbow instead of `colors`.
    pub rainbow: bool,
}

impl Default for Setting {
    fn default() -> Setting {
        Setting { effect: Effect::Static, colors: vec![Rgb::new(255, 0, 0)], brightness: MAX_BRIGHTNESS, speed: 1, rainbow: false }
    }
}

impl Setting {
    pub fn is_valid(&self) -> bool {
        (1..=MAX_COLORS).contains(&self.colors.len()) && self.brightness <= MAX_BRIGHTNESS && self.speed <= MAX_SPEED
    }

    /// The colours the effect really uses: never empty, never more than it takes.
    pub fn used_colors(&self) -> Vec<Rgb> {
        let n = self.effect.max_colors().max(1);
        let mut v: Vec<Rgb> = self.colors.iter().copied().take(n).collect();
        if v.is_empty() {
            v.push(Rgb::default());
        }
        v
    }

    /// The rainbow only means something to an effect that moves.
    pub fn uses_rainbow(&self) -> bool {
        self.rainbow && self.effect.moves()
    }
}
