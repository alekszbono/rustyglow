//! Saved looks, and the ones that come with the program.

use serde::{Deserialize, Deserializer, Serialize};

use crate::lights::Lights;
use crate::live::{Motion, Place, Show};
use crate::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    pub id: u64,
    /// The ready-made preset it was ticked from.
    #[serde(default)]
    pub from: Option<String>,
    /// Empty while it has the ready-made one's name, which is translated.
    #[serde(default)]
    pub name: String,
    /// On the panel.
    pub shown: bool,
    pub look: Setting,
    /// Lights that looked different from `look` when it was saved, by name.
    #[serde(default)]
    pub each: Vec<(String, Setting)>,
    /// Drawn by this program instead of the controller. `look` has its colours, brightness and speed.
    #[serde(default)]
    pub motion: Option<Motion>,
}

impl Preset {
    fn is_valid(&self) -> bool {
        self.look.is_valid() && self.each.iter().all(|(_, s)| s.is_valid()) && self.motion.as_ref().is_none_or(Motion::is_valid)
    }

    /// The lights as this preset wants them. A live effect leaves them alone: they are what comes back after it.
    pub fn put_on(&self, lights: &mut Lights) {
        if self.motion.is_some() {
            return;
        }
        lights.set_all(&self.look);
        let named: Vec<_> = lights.iter().map(|(id, l)| (id, l.name.clone())).collect();
        for (id, name) in named {
            if let Some((_, s)) = self.each.iter().find(|(n, _)| *n == name) {
                lights.set(id, s);
            }
        }
    }

    /// What tells it from the ready-made one it came from.
    pub fn is_changed(&self) -> bool {
        self.ready().is_some_and(|r| {
            let r = r.preset(self.id);
            (&r.look, &r.motion, r.each.is_empty()) != (&self.look, &self.motion, self.each.is_empty())
        })
    }

    pub fn ready(&self) -> Option<&'static Ready> {
        READY.iter().find(|r| Some(r.id) == self.from.as_deref())
    }
}

/// The Custom Panel: whether and how it is shown, and what is on it.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub on: bool,
    /// Its title, when the user gave it one.
    pub name: String,
    /// Under the devices instead of above them.
    pub below: bool,
    /// Tiles in two columns instead of a list.
    pub tiles: bool,
    /// No moving previews on the panel.
    pub still: bool,
    #[serde(deserialize_with = "sound_ones")]
    pub presets: Vec<Preset>,
    /// The lights a live effect runs through, in order.
    pub places: Vec<Place>,
}

/// One preset this version cannot read (from a newer one, or edited by hand) does not cost the user the others.
fn sound_ones<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Preset>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|v| serde_json::from_value::<Preset>(v).ok()).filter(Preset::is_valid).collect())
}

impl Panel {
    pub fn get(&self, id: u64) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Preset> {
        self.presets.iter_mut().find(|p| p.id == id)
    }

    /// Adds it at the end under a number of its own.
    pub fn add(&mut self, mut p: Preset) -> u64 {
        p.id = self.presets.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let id = p.id;
        self.presets.push(p);
        id
    }

    /// A name nobody has yet: "Preset 3".
    pub fn free_name(&self, word: &str) -> String {
        (1..).map(|n| format!("{word} {n}")).find(|n| self.presets.iter().all(|p| p.name != *n)).unwrap_or_default()
    }

    /// Ticks or unticks a ready-made preset. Unticking hides it, so changes made to it are still there next time.
    pub fn tick(&mut self, r: &'static Ready, on: bool) -> Option<u64> {
        if let Some(p) = self.presets.iter_mut().find(|p| p.from.as_deref() == Some(r.id)) {
            p.shown = on;
            return on.then_some(p.id);
        }
        on.then(|| self.add(r.preset(0)))
    }

    pub fn is_ticked(&self, r: &Ready) -> bool {
        self.presets.iter().any(|p| p.shown && p.from.as_deref() == Some(r.id))
    }

    /// Moves it one place among those that are shown.
    pub fn shift(&mut self, id: u64, down: bool) {
        let shown: Vec<usize> = (0..self.presets.len()).filter(|i| self.presets[*i].shown).collect();
        let Some(at) = shown.iter().position(|i| self.presets[*i].id == id) else { return };
        let to = if down { at + 1 } else { at.wrapping_sub(1) };
        if let Some(to) = shown.get(to) {
            self.presets.swap(shown[at], *to);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Music,
    Motion,
    Calm,
    /// Runs in the controller, so it stays when nothing runs.
    Hardware,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Music, Group::Motion, Group::Calm, Group::Hardware];
}

#[derive(Clone, Copy, Debug)]
enum What {
    Own(Effect),
    /// The effect, its size, mirrored, across all headers.
    Live(Show, u8, bool, bool),
}

/// A preset that comes with the program.
#[derive(Debug)]
pub struct Ready {
    pub id: &'static str,
    /// English, Hungarian, Turkish.
    pub names: [&'static str; 4],
    pub group: Group,
    /// None: the rainbow.
    colors: &'static [u32],
    speed: u8,
    what: What,
}

impl Ready {
    pub fn preset(&self, id: u64) -> Preset {
        let colors: Vec<Rgb> = self.colors.iter().map(|c| Rgb::new((c >> 16) as u8, (c >> 8) as u8, *c as u8)).collect();
        let (effect, motion) = match self.what {
            What::Own(e) => (e, None),
            What::Live(show, size, mirror, across) => (Effect::Wave, Some(Motion { size, mirror, across, ..Motion::new(show) })),
        };
        let look = Setting {
            effect,
            rainbow: colors.is_empty(),
            colors: if colors.is_empty() { vec![Rgb::new(255, 0, 0)] } else { colors },
            brightness: MAX_BRIGHTNESS,
            speed: self.speed,
        };
        Preset { id, from: Some(self.id.into()), name: String::new(), shown: true, look, each: Vec::new(), motion }
    }

    /// Whether any of its names has all the words.
    pub fn matches(&self, search: &str) -> bool {
        let all = self.names.join(" ").to_lowercase();
        search.to_lowercase().split_whitespace().all(|w| all.contains(w))
    }
}

const fn ready(id: &'static str, names: [&'static str; 4], group: Group, colors: &'static [u32], speed: u8, what: What) -> Ready {
    Ready { id, names, group, colors, speed, what }
}

use Group::{Calm, Hardware, Motion as Moving, Music};
use What::{Live, Own};

#[rustfmt::skip]
pub const READY: &[Ready] = &[
    ready("bass-pulse", ["Bass pulse", "Basszuslüktetés", "Bas vuruşu", "저음 펄스"], Music, &[0xFF0033, 0x7A00FF], 1, Live(Show::Pulse, 2, false, false)),
    ready("spectrum", ["Spectrum", "Spektrum", "Spektrum", "스펙트럼"], Music, &[], 1, Live(Show::Spectrum, 2, false, false)),
    ready("neon-equalizer", ["Neon equalizer", "Neon hangszínszabályzó", "Neon ekolayzer", "네온 이퀄라이저"], Music, &[0x00F0FF, 0xFF00C8], 1, Live(Show::Spectrum, 2, true, false)),
    ready("volume-meter", ["Volume meter", "Hangerőmérő", "Ses göstergesi", "볼륨 미터"], Music, &[0x00FF40, 0xFFD000, 0xFF1000], 1, Live(Show::Meter, 2, false, false)),
    ready("volume-middle", ["Volume from the middle", "Hangerő középről", "Ortadan ses göstergesi", "중앙에서 퍼지는 볼륨"], Music, &[0x00A0FF, 0xFFFFFF], 1, Live(Show::Meter, 2, true, false)),
    ready("beat-colours", ["Colours on the beat", "Színváltás ütemre", "Ritimle renk değişimi", "박자에 맞춘 색 변화"], Music, &[], 1, Live(Show::Beat, 2, false, false)),
    ready("beat-meteor", ["Meteor on the beat", "Meteor ütemre", "Ritimle meteor", "박자에 맞춘 유성"], Music, &[0x40C8FF, 0xFFFFFF, 0xB040FF], 1, Live(Show::BeatMeteor, 2, false, true)),
    ready("beat-burst", ["Beat burst", "Ütemrobbanás", "Ritim patlaması", "박자 폭발"], Music, &[0xFF5000, 0xFFC000], 2, Live(Show::BeatMeteor, 3, true, false)),
    ready("party", ["Party", "Buli", "Parti", "파티"], Music, &[], 1, Live(Show::Party, 2, false, false)),

    ready("around", ["Around the case", "Körbe a házban", "Kasanın çevresinde", "케이스 순환"], Moving, &[0x00D0FF, 0xFF0080], 1, Live(Show::Orbit, 2, false, true)),
    ready("around-rainbow", ["Rainbow around the case", "Szivárvány körbe a házban", "Kasanın çevresinde gökkuşağı", "케이스 순환 무지개"], Moving, &[], 1, Live(Show::Flow, 2, false, true)),
    ready("meteor", ["Meteor", "Meteor", "Meteor", "유성"], Moving, &[0xBFE8FF, 0x3090FF], 1, Live(Show::Meteor, 2, false, true)),
    ready("meteor-shower", ["Meteor shower", "Meteorzápor", "Meteor yağmuru", "유성우"], Moving, &[0xFFFFFF, 0x60B0FF, 0x9060FF], 1, Live(Show::Rain, 2, false, false)),
    ready("scanner", ["Scanner", "Pásztázó", "Tarayıcı", "스캐너"], Moving, &[0xFF0000], 1, Live(Show::Scanner, 2, false, false)),
    ready("theatre-chase", ["Theatre chase", "Futófény", "Koşan ışıklar", "무대 추적 조명"], Moving, &[0xFFB000, 0xFF3000], 1, Live(Show::Chase, 1, false, false)),
    ready("colour-wipe", ["Colour wipe", "Színtörlés", "Renk süpürme", "색 쓸기"], Moving, &[0xFF0040, 0x00FF90, 0x2060FF], 1, Live(Show::Wipe, 2, false, true)),
    ready("ripple", ["Ripple", "Hullámgyűrű", "Dalgacık", "잔물결"], Moving, &[0x00FFC8, 0x0060FF], 1, Live(Show::Ripple, 2, false, false)),
    ready("synthwave", ["Synthwave", "Synthwave", "Synthwave", "신스웨이브"], Moving, &[0xFF2E97, 0x8A2BFF, 0x00E5FF], 1, Live(Show::Flow, 1, false, false)),

    ready("aurora", ["Northern lights", "Sarki fény", "Kuzey ışıkları", "오로라"], Calm, &[0x00FF88, 0x00C8FF, 0x7A30FF], 0, Live(Show::Aurora, 2, false, false)),
    ready("plasma", ["Plasma", "Plazma", "Plazma", "플라스마"], Calm, &[], 0, Live(Show::Plasma, 3, false, false)),
    ready("lava", ["Lava", "Láva", "Lav", "용암"], Calm, &[0xFF1800, 0xFF7000, 0x900000], 0, Live(Show::Plasma, 3, false, false)),
    ready("ocean", ["Ocean", "Óceán", "Okyanus", "바다"], Calm, &[0x0030FF, 0x00B4FF, 0x00FFD0], 0, Live(Show::Ocean, 2, false, false)),
    ready("forest", ["Forest", "Erdő", "Orman", "숲"], Calm, &[0x108A20, 0x7ACC20, 0x006050], 0, Live(Show::Ocean, 3, false, false)),
    ready("fireplace", ["Fireplace", "Kandalló", "Şömine", "벽난로"], Calm, &[0xFF2A00, 0xFF8A00], 1, Live(Show::Fire, 1, false, false)),
    ready("candle", ["Candle", "Gyertya", "Mum", "촛불"], Calm, &[0xFF7A18], 1, Live(Show::Candle, 2, false, false)),
    ready("starry-night", ["Starry night", "Csillagos ég", "Yıldızlı gece", "별이 빛나는 밤"], Calm, &[0xFFFFFF, 0x80B0FF], 0, Live(Show::Stars, 1, false, false)),
    ready("heartbeat", ["Heartbeat", "Szívverés", "Kalp atışı", "심장 박동"], Calm, &[0xFF0028], 1, Live(Show::Heartbeat, 2, false, false)),
    ready("thunderstorm", ["Thunderstorm", "Zivatar", "Fırtına", "뇌우"], Calm, &[0x1830A0, 0xE8F0FF], 1, Live(Show::Storm, 2, false, false)),

    ready("hw-red", ["Steady red", "Állandó piros", "Sabit kırmızı", "고정 빨강"], Hardware, &[0xFF0000], 1, Own(Effect::Static)),
    ready("hw-white", ["Steady white", "Állandó fehér", "Sabit beyaz", "고정 흰색"], Hardware, &[0xFFFFFF], 1, Own(Effect::Static)),
    ready("hw-warm", ["Warm white", "Meleg fehér", "Sıcak beyaz", "따뜻한 흰색"], Hardware, &[0xFFB060], 1, Own(Effect::Static)),
    ready("hw-rainbow", ["Rainbow wave", "Szivárványhullám", "Gökkuşağı dalgası", "무지개 물결"], Hardware, &[], 1, Own(Effect::Wave)),
    ready("hw-breathing", ["Slow breathing", "Lassú légzés", "Yavaş nefes", "느린 숨쉬기"], Hardware, &[0x0060FF, 0x00FFC0], 0, Own(Effect::Breathing)),
    ready("hw-meteor", ["Built-in meteor", "Beépített meteor", "Yerleşik meteor", "내장 유성"], Hardware, &[0x40A0FF], 1, Own(Effect::Meteor)),
    ready("hw-fire", ["Built-in fire", "Beépített tűz", "Yerleşik ateş", "내장 불꽃"], Hardware, &[0xFF3000, 0xFF9000], 1, Own(Effect::Fire)),
    ready("hw-off", ["Lights off", "Fények ki", "Işıklar kapalı", "조명 끄기"], Hardware, &[0x000000], 1, Own(Effect::Off)),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lights::{Kind, Light, Maker, Part};

    #[test]
    fn every_ready_preset_is_sound_and_has_an_id_of_its_own() {
        for r in READY {
            assert!(r.preset(1).is_valid(), "{}", r.id);
            assert_eq!(READY.iter().filter(|o| o.id == r.id).count(), 1);
            assert_eq!(r.preset(1).motion.is_none(), r.group == Hardware);
            assert_eq!(r.preset(1).motion.is_some_and(|m| m.show.listens()), r.group == Music);
        }
        assert!(READY.iter().any(|r| r.matches("KÖRBE ház")) && !READY[0].matches("meteor"));
    }

    #[test]
    fn unticking_keeps_what_was_changed() {
        let mut p = Panel::default();
        let id = p.tick(&READY[0], true).unwrap();
        p.get_mut(id).unwrap().look.speed = 2;
        assert!(p.get(id).unwrap().is_changed());
        assert_eq!(p.tick(&READY[0], false), None);
        assert!(!p.is_ticked(&READY[0]));
        assert_eq!(p.tick(&READY[0], true), Some(id));
        assert_eq!((p.presets.len(), p.get(id).unwrap().look.speed), (1, 2));
    }

    #[test]
    fn moving_skips_the_hidden_ones() {
        let mut p = Panel::default();
        for r in &READY[..3] {
            p.tick(r, true);
        }
        p.tick(&READY[1], false);
        p.shift(3, false);
        assert_eq!(p.presets.iter().map(|p| p.id).collect::<Vec<_>>(), [3, 2, 1]);
        p.shift(3, false);
        p.shift(1, true);
        assert_eq!(p.presets[0].id, 3);
        assert_eq!(p.add(READY[5].preset(0)), 4);
        assert_eq!(p.free_name("Preset"), "Preset 1");
    }

    #[test]
    fn one_broken_preset_does_not_cost_the_others() {
        let mut p = Panel { on: true, ..Panel::default() };
        p.tick(&READY[0], true);
        p.tick(&READY[9], true);
        let mut v = serde_json::to_value(&p).unwrap();
        v["presets"][0]["motion"]["show"] = "from_the_future".into();
        let back: Panel = serde_json::from_value(v).unwrap();
        assert!(back.on);
        assert_eq!(back.presets, p.presets[1..]);
    }

    #[test]
    fn a_saved_look_goes_back_light_by_light() {
        let light = |n: &str| Light::unknown(n, Kind::Argb, &Effect::ALL);
        let part = Part {
            maker: Maker::Msi,
            lights: vec![light("A"), light("B")],
            together: true,
            colors: 4,
            rainbow_only: vec![],
            speeds: true,
            saves: true,
            raw: vec![],
        };
        let mut lights = Lights { parts: vec![part] };
        let blue = Setting { colors: vec![Rgb::new(0, 0, 255)], ..Setting::default() };
        let mut p = READY.iter().find(|r| r.id == "hw-red").unwrap().preset(1);
        p.each = vec![("B".into(), blue.clone()), ("gone".into(), Setting::default())];
        p.put_on(&mut lights);
        assert_eq!(lights.parts[0].lights[0].setting, p.look);
        assert_eq!(lights.parts[0].lights[1].setting, blue);
        assert!(!lights.parts[0].together);
        let before = lights.clone();
        READY[0].preset(2).put_on(&mut lights);
        assert_eq!(lights, before);
    }
}
