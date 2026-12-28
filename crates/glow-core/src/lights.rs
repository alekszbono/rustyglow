//! The lights of a motherboard, whoever made it: what the window shows and changes, and what a controller is asked for.

use serde::{Deserialize, Serialize};

use crate::model::{Effect, Setting};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A 12 V header: one colour for the whole strip.
    Rgb,
    /// A 5 V header whose LEDs have colours of their own.
    Argb,
    /// MSI's EZ Conn, for its fans.
    Fan,
    /// Part of the board itself.
    Board,
}

/// Who made the controller, and with it how it is spoken to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Maker {
    Msi,
    /// MSI boards from before the 761-byte controller.
    MsiOlder,
    Asus,
    Gigabyte,
    Asrock,
}

impl Maker {
    pub fn name(self) -> &'static str {
        match self {
            Maker::Msi | Maker::MsiOlder => "MSI Mystic Light",
            Maker::Asus => "ASUS Aura",
            Maker::Gigabyte => "Gigabyte RGB Fusion",
            Maker::Asrock => "ASRock Polychrome",
        }
    }

    /// Tried on a real board of the family. The others follow the documented protocol.
    pub fn tried(self) -> bool {
        self == Maker::Msi
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Light {
    pub name: String,
    pub kind: Kind,
    /// How many LEDs hang on it, where the controller wants to know.
    pub leds: Option<u8>,
    pub setting: Setting,
    /// `setting` came from the controller or from the user. Otherwise it is a guess and is never sent.
    pub known: bool,
    pub effects: Vec<Effect>,
}

impl Light {
    /// A light whose look the controller cannot tell.
    pub fn unknown(name: impl Into<String>, kind: Kind, effects: &[Effect]) -> Light {
        Light { name: name.into(), kind, leds: None, setting: Setting::default(), known: false, effects: effects.to_vec() }
    }

    fn put(&mut self, s: &Setting) {
        self.setting = s.clone();
        if !self.effects.contains(&s.effect) {
            self.setting.effect = Effect::Static;
        }
        self.known = true;
    }
}

/// One controller and the lights on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub maker: Maker,
    pub lights: Vec<Light>,
    /// All the same and in step, as after [`Lights::set_all`].
    pub together: bool,
    /// Colours an effect takes at most.
    pub colors: u8,
    /// Effects that only come in the controller's rainbow.
    pub rainbow_only: Vec<Effect>,
    pub speeds: bool,
    /// The controller is known to keep the look without power.
    pub saves: bool,
    /// The state as it was read, for the bytes this program has no name for.
    pub raw: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LightId {
    pub part: usize,
    pub light: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lights {
    pub parts: Vec<Part>,
}

impl Lights {
    pub fn iter(&self) -> impl Iterator<Item = (LightId, &Light)> {
        self.parts
            .iter()
            .enumerate()
            .flat_map(|(part, p)| p.lights.iter().enumerate().map(move |(light, l)| (LightId { part, light }, l)))
    }

    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    pub fn get(&self, id: LightId) -> Option<&Light> {
        self.parts.get(id.part)?.lights.get(id.light)
    }

    pub fn part(&self, id: LightId) -> Option<&Part> {
        self.parts.get(id.part)
    }

    /// The light that stands for all of them: an addressable header if there is one, as it can show the most.
    pub fn main(&self) -> Option<LightId> {
        self.iter().find(|(_, l)| l.kind == Kind::Argb).or_else(|| self.iter().next()).map(|(id, _)| id)
    }

    pub fn set(&mut self, id: LightId, s: &Setting) {
        if let Some(p) = self.parts.get_mut(id.part)
            && let Some(l) = p.lights.get_mut(id.light)
        {
            p.together = false;
            l.put(s);
        }
    }

    pub fn set_all(&mut self, s: &Setting) {
        for p in &mut self.parts {
            p.together = true;
            for l in &mut p.lights {
                l.put(s);
            }
        }
    }

    pub fn set_leds(&mut self, id: LightId, n: u8) {
        if let Some(l) = self.parts.get_mut(id.part).and_then(|p| p.lights.get_mut(id.light))
            && l.leds.is_some()
        {
            l.leds = Some(n);
        }
    }

    /// Fills in what the controllers could not tell from what was saved last, light by light.
    pub fn remember(&mut self, last: &Lights) {
        for p in &mut self.parts {
            let Some(old) = last.parts.iter().find(|o| {
                o.maker == p.maker && o.lights.len() == p.lights.len() && o.lights.iter().zip(&p.lights).all(|(a, b)| a.name == b.name)
            }) else {
                continue;
            };
            let mut filled = false;
            for (l, o) in p.lights.iter_mut().zip(&old.lights) {
                if !l.known && o.known && o.setting.is_valid() {
                    l.setting = o.setting.clone();
                    l.known = true;
                    filled = true;
                }
            }
            if filled && old.together && p.lights.iter().zip(&old.lights).all(|(l, o)| l.known && l.setting == o.setting) {
                p.together = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Rgb;

    fn two() -> Lights {
        let part = |lights| Part {
            maker: Maker::Asus,
            lights,
            together: false,
            colors: 1,
            rainbow_only: vec![],
            speeds: false,
            saves: true,
            raw: vec![],
        };
        Lights {
            parts: vec![
                part(vec![Light::unknown("Board", Kind::Board, &[Effect::Static, Effect::Off])]),
                part(vec![Light::unknown("ARGB 1", Kind::Argb, &Effect::ALL)]),
            ],
        }
    }

    #[test]
    fn a_light_without_the_effect_stays_lit_in_the_same_colour() {
        let mut l = two();
        let wave = Setting { effect: Effect::Wave, colors: vec![Rgb::new(1, 2, 3)], ..Setting::default() };
        l.set_all(&wave);
        assert_eq!(l.parts[1].lights[0].setting, wave);
        assert_eq!(l.parts[0].lights[0].setting, Setting { effect: Effect::Static, ..wave });
        assert_eq!(l.main(), Some(LightId { part: 1, light: 0 }));
    }

    #[test]
    fn only_unknown_looks_are_filled_in_and_only_for_the_same_lights() {
        let mut saved = two();
        saved.set_all(&Setting { colors: vec![Rgb::new(9, 9, 9)], ..Setting::default() });
        let mut now = two();
        now.parts[1].lights[0].name = "other".into();
        now.remember(&saved);
        assert!(now.parts[0].lights[0].known && !now.parts[1].lights[0].known);
        assert!(now.parts[0].together && !now.parts[1].together);
        let mine = Setting { colors: vec![Rgb::new(1, 1, 1)], ..Setting::default() };
        now.set(LightId { part: 0, light: 0 }, &mine);
        now.remember(&saved);
        assert_eq!(now.parts[0].lights[0].setting, mine);
        assert!(!now.parts[0].together);
    }
}
