//! What the lights will do, drawn on screen: an approximation of the controller's own effects, one LED at a time.

use crate::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};

/// Hue in degrees, saturation and value 0 to 1.
pub fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let f = |n: f32| {
        let k = (n + h / 60.).rem_euclid(6.);
        ((v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u8
    };
    Rgb::new(f(5.), f(3.), f(1.))
}

pub fn to_hsv(c: Rgb) -> (f32, f32, f32) {
    let [r, g, b] = [c.r, c.g, c.b].map(|x| f32::from(x) / 255.);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d == 0. {
        0.
    } else if max == r {
        60. * ((g - b) / d).rem_euclid(6.)
    } else if max == g {
        60. * ((b - r) / d + 2.)
    } else {
        60. * ((r - g) / d + 4.)
    };
    (h, if max == 0. { 0. } else { d / max }, max)
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let f = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Rgb::new(f(a.r, b.r), f(a.g, b.g), f(a.b, b.b))
}

pub fn scale(c: Rgb, k: f32) -> Rgb {
    mix(Rgb::default(), c, k.clamp(0., 1.))
}

/// The colour at `p` (0 to 1, round and round) along the user's colours or the rainbow.
pub fn along(s: &Setting, p: f32) -> Rgb {
    let p = p.rem_euclid(1.);
    if s.uses_rainbow() {
        return hsv(p * 360., 1., 1.);
    }
    let c = s.used_colors();
    let x = p * c.len() as f32;
    let i = (x as usize).min(c.len() - 1);
    mix(c[i], c[(i + 1) % c.len()], x - i as f32)
}

/// A number from 0 to 1 that looks random and is the same every time.
pub fn noise(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 15)).wrapping_mul(0xC2B2_AE35);
    f32::from((x >> 16) as u16) / 65535.
}

/// LED `i` of `n` at `t` seconds.
pub fn led(s: &Setting, i: usize, n: usize, t: f32) -> Rgb {
    let x = i as f32 / n.max(1) as f32;
    let t = t * [0.5, 1., 1.8][usize::from(s.speed.min(2))];
    let c = match s.effect {
        Effect::Off => return Rgb::default(),
        Effect::Static => s.used_colors()[0],
        Effect::Breathing => {
            let k = (1. - (t * std::f32::consts::TAU / 3.).cos()) / 2.;
            let round = (t / 3.) as usize;
            let steps = if s.uses_rainbow() { 6 } else { s.used_colors().len() };
            scale(along(s, (round % steps) as f32 / steps as f32), k)
        }
        Effect::Wave => along(s, x - t / 3.),
        Effect::Ring => along(s, t / 6.),
        Effect::Meteor => {
            let head = (t / 1.6).rem_euclid(1.) * 1.5;
            let tail = head - x;
            let k = if (0. ..0.5).contains(&tail) { 1. - tail * 2. } else { 0. };
            scale(along(s, (t / 1.6).floor() / 4.), k * k)
        }
        Effect::Fire => {
            let (a, k) = ((t * 9.) as u32, (t * 9.).fract());
            let f = noise(i as u32, a) * (1. - k) + noise(i as u32, a + 1) * k;
            let base = if s.uses_rainbow() { mix(Rgb::new(255, 30, 0), Rgb::new(255, 170, 0), f) } else { along(s, x) };
            scale(base, 0.35 + 0.65 * f)
        }
        Effect::Lightning => {
            let beat = (t * 1.4) as u32;
            let p = (t * 1.4).fract();
            let lit = noise(beat, 7) > 0.35 && (p < 0.08 || (0.14..0.3).contains(&p));
            scale(along(s, noise(beat, 3)), if lit { 1. - p * 2. } else { 0. })
        }
    };
    // the eye sees half the light as much more than half
    scale(c, (f32::from(s.brightness) / f32::from(MAX_BRIGHTNESS)).powf(0.6))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_is_dark_and_static_is_the_colour_itself() {
        let red = Setting::default();
        let off = Setting { effect: Effect::Off, ..red.clone() };
        for i in 0..24 {
            assert_eq!(led(&red, i, 24, 1.3), Rgb::new(255, 0, 0));
            assert_eq!(led(&off, i, 24, 1.3), Rgb::default());
        }
        assert_eq!(led(&Setting { brightness: 0, ..red }, 0, 24, 0.), Rgb::default());
    }

    #[test]
    fn hue_and_back() {
        for c in [Rgb::new(255, 0, 0), Rgb::new(0, 255, 0), Rgb::new(0, 0, 255), Rgb::new(255, 102, 102), Rgb::new(12, 200, 99)] {
            let (h, s, v) = to_hsv(c);
            assert_eq!(hsv(h, s, v), c);
        }
    }

    #[test]
    fn no_effect_panics_at_any_time() {
        for effect in Effect::ALL {
            for rainbow in [false, true] {
                let s = Setting { effect, rainbow, colors: vec![Rgb::new(9, 9, 9); 3], ..Setting::default() };
                for k in 0..400 {
                    led(&s, k % 24, 24, k as f32 * 0.37);
                }
            }
        }
    }
}
