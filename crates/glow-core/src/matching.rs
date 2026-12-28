//! Makes memory look like the other lights. LEDs of different makes show the same numbers in different tones, so the user
//! tunes red, green, blue and white by eye, and every other colour is mixed from those.

use serde::{Deserialize, Serialize};

use crate::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Match {
    /// What memory is sent to look like pure red, green and blue elsewhere.
    pub primaries: [[u8; 3]; 3],
    /// How much of each of the three goes into white.
    pub white: [u8; 3],
}

impl Default for Match {
    fn default() -> Match {
        Match { primaries: [[255, 0, 0], [0, 255, 0], [0, 0, 255]], white: [255; 3] }
    }
}

impl Match {
    /// The colours to compare: red, green, blue, white.
    pub const PATCHES: [Rgb; 4] = [Rgb::new(255, 0, 0), Rgb::new(0, 255, 0), Rgb::new(0, 0, 255), Rgb::new(255, 255, 255)];

    /// The three values behind patch `i`.
    pub fn row(&self, i: usize) -> [u8; 3] {
        self.primaries.get(i).copied().unwrap_or(self.white)
    }

    pub fn row_mut(&mut self, i: usize) -> &mut [u8; 3] {
        self.primaries.get_mut(i).unwrap_or(&mut self.white)
    }

    /// Light adds up, so a colour is the sum of its parts. A sum too bright for the LED is dimmed as a whole: cutting off one
    /// channel would change the tone.
    pub fn color(&self, c: Rgb) -> Rgb {
        // one colour alone is as strong as its patch was; white only sets how they are balanced against each other
        let parts = [c.r, c.g, c.b].map(f32::from);
        let most = parts.into_iter().fold(0., f32::max);
        if most == 0. || *self == Match::default() {
            return c;
        }
        let mixed = parts.iter().sum::<f32>() - most;
        let balance = (mixed / most).min(1.);
        let mut out = [0f32; 3];
        for ((part, primary), white) in parts.iter().zip(&self.primaries).zip(self.white) {
            let share = 1. - balance * (1. - f32::from(white) / 255.);
            for (o, p) in out.iter_mut().zip(primary) {
                *o += part / 255. * share * f32::from(*p);
            }
        }
        let over = out.into_iter().fold(255., f32::max) / 255.;
        let [r, g, b] = out.map(|o| (o / over).round() as u8);
        Rgb::new(r, g, b)
    }

    pub fn look(&self, s: &Setting) -> Setting {
        Setting { colors: s.colors.iter().map(|c| self.color(*c)).collect(), ..s.clone() }
    }

    /// Patch `i` as a look for the other lights.
    pub fn patch(i: usize) -> Setting {
        let c = Self::PATCHES[i.min(3)];
        Setting { effect: Effect::Static, colors: vec![c], brightness: MAX_BRIGHTNESS, speed: 1, rainbow: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untouched_it_changes_nothing() {
        for c in [Rgb::new(0, 20, 255), Rgb::new(1, 2, 3), Rgb::new(255, 255, 255), Rgb::default()] {
            assert_eq!(Match::default().color(c), c);
        }
        let mut nearly = Match::default();
        nearly.white[0] = 254;
        assert_eq!(nearly.color(Rgb::new(255, 0, 0)), Rgb::new(255, 0, 0));
    }

    #[test]
    fn each_patch_becomes_what_the_user_set() {
        let m = Match { primaries: [[250, 10, 0], [0, 200, 30], [0, 60, 255]], white: [255; 3] };
        for i in 0..3 {
            let [r, g, b] = m.row(i);
            assert_eq!(m.color(Match::PATCHES[i]), Rgb::new(r, g, b));
        }
        // half the light is half of every part
        assert_eq!(m.color(Rgb::new(0, 0, 51)), Rgb::new(0, 12, 51));
        let m = Match { white: [255, 128, 200], ..Match::default() };
        assert_eq!(m.color(Match::PATCHES[3]), Rgb::new(255, 128, 200));
        assert_eq!(m.color(Match::PATCHES[1]), Match::PATCHES[1]);
    }

    #[test]
    fn swapped_wires_can_be_put_right_and_too_much_light_keeps_its_tone() {
        let swapped = Match { primaries: [[255, 0, 0], [0, 0, 255], [0, 255, 0]], ..Match::default() };
        assert_eq!(swapped.color(Rgb::new(9, 20, 255)), Rgb::new(9, 255, 20));
        let warm = Match { primaries: [[255, 45, 0], [0, 255, 0], [0, 0, 255]], ..Match::default() };
        assert_eq!(warm.color(Rgb::new(255, 255, 0)), Rgb::new(217, 255, 0));
    }
}
