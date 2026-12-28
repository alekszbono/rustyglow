//! rustyfiles' look, from the `look.json` it writes for its add-ons, followed while the window is open.

use std::path::PathBuf;
use std::time::SystemTime;

use gpui_kit::component::theme::{Theme, ThemeMode};
use glow_core::model::Rgb;
use glow_core::store::View;
use gpui_kit::*;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Glass,
    Mica,
    MicaAlt,
    Acrylic,
    Solid,
}

impl Material {
    /// As rustyfiles writes them.
    pub const ALL: [(&'static str, Material); 5] = [
        ("glass", Material::Glass),
        ("mica", Material::Mica),
        ("mica_alt", Material::MicaAlt),
        ("acrylic", Material::Acrylic),
        ("solid", Material::Solid),
    ];

    fn of(name: &str) -> Option<Material> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|(_, m)| *m)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub black: bool,
    pub language: Option<String>,
    pub font: Option<String>,
    pub text_percent: f32,
    pub material: Material,
    /// Frost, tint, refraction, saturation, surface.
    pub glass: [f32; 5],
    pub window: Hsla,
    pub content: Hsla,
    pub card: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub border: Hsla,
    pub divider: Hsla,
    pub accent: Hsla,
    pub accent_text: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub selection: Hsla,
    pub danger: Hsla,
    /// The panes' corners.
    pub round: f32,
    pub compact: bool,
}

/// `#RRGGBB` or `#RRGGBBAA`.
fn color(s: &str) -> Option<Hsla> {
    let h = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(rgba((v << 8) | 0xff).into()),
        8 => Some(rgba(v).into()),
        _ => None,
    }
}

pub fn solid(c: Rgb) -> Hsla {
    rgb((u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)).into()
}

pub fn plain_rgb(c: Hsla) -> Rgb {
    let c = c.to_rgb();
    let f = |x: f32| (x.clamp(0., 1.) * 255.).round() as u8;
    Rgb::new(f(c.r), f(c.g), f(c.b))
}

impl Look {
    /// Windows 11's own colours, for a start without rustyfiles.
    pub fn plain(dark: bool) -> Look {
        let c = |d: u32, l: u32| -> Hsla { rgba(if dark { d } else { l }).into() };
        Look {
            dark,
            black: false,
            language: None,
            font: None,
            text_percent: 100.,
            material: Material::Mica,
            glass: [50.; 5],
            window: c(0x20202066, 0xF3F3F366),
            content: c(0x14141473, 0xFFFFFF80),
            card: c(0x2C2C2CFF, 0xFFFFFFFF),
            text: c(0xFFFFFFF0, 0x000000E4),
            text_secondary: c(0xFFFFFFB3, 0x0000009E),
            border: c(0xFFFFFF14, 0x0000001A),
            divider: c(0xFFFFFF12, 0x00000014),
            accent: c(0x4CC2FFFF, 0x005FB8FF),
            accent_text: c(0x000000E6, 0xFFFFFFFF),
            hover: c(0xFFFFFF0F, 0x0000000A),
            pressed: c(0xFFFFFF1A, 0x00000012),
            selection: c(0xFFFFFF16, 0x0000000F),
            danger: c(0xFF99A4FF, 0xC42B1CFF),
            round: 18.,
            compact: false,
        }
    }

    /// Reads what it knows and leaves the rest as Windows has it. `None` when it is not JSON at all.
    pub fn parse(raw: &str, system_dark: bool) -> Option<Look> {
        let v: Value = serde_json::from_str(raw).ok()?;
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
        let dark = match text("theme") {
            Some("light") => false,
            Some("dark" | "black") => true,
            _ => system_dark,
        };
        let mut l = Look::plain(dark);
        l.black = text("theme") == Some("black");
        l.language = text("language").map(str::to_owned);
        l.font = text("font").map(str::to_owned);
        l.text_percent = v.get("text_percent").and_then(Value::as_f64).unwrap_or(100.).clamp(80., 140.) as f32;
        l.material = text("material").and_then(Material::of).unwrap_or(Material::Mica);
        for (i, k) in ["frost", "tint", "refraction", "saturation", "surface"].into_iter().enumerate() {
            if let Some(n) = v.get("glass").and_then(|g| g.get(k)).and_then(Value::as_f64) {
                l.glass[i] = (n as f32).clamp(0., 100.);
            }
        }
        let get = |k: &str| v.get("colors").and_then(|c| c.get(k)).and_then(Value::as_str).and_then(color);
        for (k, slot) in [
            ("window", &mut l.window),
            ("content", &mut l.content),
            ("card", &mut l.card),
            ("text", &mut l.text),
            ("text_secondary", &mut l.text_secondary),
            ("border", &mut l.border),
            ("divider", &mut l.divider),
            ("accent", &mut l.accent),
            ("accent_text", &mut l.accent_text),
            ("hover", &mut l.hover),
            ("pressed", &mut l.pressed),
            ("selection", &mut l.selection),
            ("danger", &mut l.danger),
        ] {
            if let Some(c) = get(k) {
                *slot = c;
            }
        }
        if let Some(c) = text("accent").and_then(color) {
            l.accent = c;
        }
        Some(l)
    }

    /// What the user chose in rustyglow's own settings, over what rustyfiles or Windows says.
    pub fn with(mut self, v: &View) -> Look {
        if let Some(theme) = v.theme.as_deref() {
            let dark = theme != "light";
            if dark != self.dark {
                // the colours were made for the other theme; the rest stays
                self = Look {
                    language: self.language,
                    font: self.font,
                    text_percent: self.text_percent,
                    material: self.material,
                    glass: self.glass,
                    accent: self.accent,
                    accent_text: self.accent_text,
                    ..Look::plain(dark)
                };
            }
            self.black = theme == "black";
        }
        if let Some(c) = v.accent {
            self.accent = solid(c);
            let light = 0.299 * f32::from(c.r) + 0.587 * f32::from(c.g) + 0.114 * f32::from(c.b);
            self.accent_text = if light > 140. { black().opacity(0.9) } else { white() };
        }
        if let Some(m) = v.material.as_deref().and_then(Material::of) {
            self.material = m;
        }
        if let Some(g) = v.glass {
            self.glass = g.map(|n| f32::from(n.min(100)));
        }
        if let Some(p) = v.text_percent {
            self.text_percent = f32::from(p).clamp(80., 140.);
        }
        if let Some(r) = v.round {
            self.round = f32::from(r.min(28));
        }
        self.compact = v.compact;
        self
    }

    /// The washes over running glass, at rustyfiles' "surface" strength.
    fn washes(&self) -> (f32, f32) {
        let ((w1, c1), (w2, c2)) = if self.dark { ((0.18, 0.22), (0.40, 0.45)) } else { ((0.20, 0.35), (0.30, 0.50)) };
        let v = self.glass[4] / 50.;
        let mix = |a: f32, b: f32| if v <= 1. { a * v } else { a + (b - a) * (v - 1.) };
        let (w, c) = (mix(w1, w2), mix(c1, c2));
        if self.black { ((w * 2.4).min(0.92), (c * 1.8).min(0.92)) } else { (w, c) }
    }

    /// The look as drawn: over glass, over a Windows material, or on a plain ground.
    pub fn drawn(&self, over_glass: bool) -> Look {
        let mut l = self.clone();
        if over_glass {
            (l.window.a, l.content.a) = self.washes();
        } else if self.material == Material::Solid || self.black {
            l.window = Look::plain(self.dark).card;
            if self.black {
                l.window = black();
            }
        }
        l
    }

    pub fn background(&self, over_glass: bool) -> WindowBackgroundAppearance {
        match self.material {
            _ if over_glass => WindowBackgroundAppearance::Transparent,
            _ if self.black => WindowBackgroundAppearance::Opaque,
            Material::Solid => WindowBackgroundAppearance::Opaque,
            Material::Acrylic => WindowBackgroundAppearance::Blurred,
            Material::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
            Material::Mica | Material::Glass => WindowBackgroundAppearance::MicaBackdrop,
        }
    }

    /// On the window and on the kit's own components (input, buttons, switch).
    pub fn apply(&self, over_glass: bool, window: &mut Window, cx: &mut App) {
        Theme::change(if self.dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
        let rem = px(16. * self.text_percent / 100.);
        Theme::update(cx, |t| {
            let c = &mut t.colors;
            c.background = self.window;
            c.foreground = self.text;
            c.muted_foreground = self.text_secondary;
            c.border = self.border;
            c.input = self.border;
            c.ring = self.accent;
            c.primary = self.accent;
            c.primary_foreground = self.accent_text;
            c.primary_hover = self.accent.opacity(0.9);
            c.primary_active = self.accent.opacity(0.8);
            c.button_primary = self.accent;
            c.button_primary_foreground = self.accent_text;
            c.button_primary_hover = self.accent.opacity(0.9);
            c.button_primary_active = self.accent.opacity(0.8);
            c.danger = self.danger;
            c.secondary = self.selection;
            c.secondary_hover = self.hover;
            c.accent = self.hover;
            c.accent_foreground = self.text;
            c.selection = self.accent.opacity(0.35);
            c.title_bar = transparent_black();
            c.title_bar_border = transparent_black();
            c.popover = Hsla { a: 1., ..self.card };
            t.font_family = self.font.clone().unwrap_or_else(|| "Segoe UI Variable Text".into()).into();
            t.font_size = rem;
        });
        window.set_rem_size(rem);
        window.set_background_appearance(self.background(over_glass));
    }
}

/// Where rustyfiles said the file is, or where it is for an add-on it installed.
pub fn path() -> Option<PathBuf> {
    let given = std::env::var_os("RUSTYFILES_LOOK").map(PathBuf::from);
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.ancestors().nth(3)?.join("look.json")));
    let usual = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"rustyfiles-addons\look.json"));
    [given, beside, usual].into_iter().flatten().find(|p| p.is_file())
}

pub fn stamp(path: &Option<PathBuf>) -> Option<SystemTime> {
    std::fs::metadata(path.as_ref()?).ok()?.modified().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn rustyfiles_file_is_followed_and_gaps_are_filled() {
        let l = Look::parse(
            r##"{"theme":"light","language":"hu","material":"glass","glass":{"frost":52,"surface":900},
                "accent":"#FF6666","text_percent":112,"colors":{"card":"#2C2C2C80","text":"nonsense"},"new":1}"##,
            true,
        )
        .unwrap();
        assert!(!l.dark);
        assert_eq!((l.language.as_deref(), l.material, l.text_percent), (Some("hu"), Material::Glass, 112.));
        assert_eq!(l.glass, [52., 50., 50., 50., 100.]);
        assert_eq!(l.accent, color("#FF6666").unwrap());
        assert!((l.card.a - 0.5).abs() < 0.01);
        assert_eq!(l.text, Look::plain(false).text);
    }

    #[::core::prelude::v1::test]
    fn a_broken_file_is_no_look() {
        assert!(Look::parse("{", true).is_none());
        assert!(Look::parse("{}", true).unwrap().dark);
    }

    #[::core::prelude::v1::test]
    fn the_users_own_choices_win_and_the_rest_is_followed() {
        let file = r##"{"theme":"dark","font":"Hack","material":"glass","glass":{"frost":52},"accent":"#FF6666","colors":{"text":"#FF0000"}}"##;
        let base = Look::parse(file, true).unwrap();
        assert_eq!(base.clone().with(&View::default()), base);
        let v = View {
            theme: Some("light".into()),
            accent: Some(Rgb::new(0, 0, 160)),
            material: Some("solid".into()),
            text_percent: Some(125),
            round: Some(4),
            ..View::default()
        };
        let l = base.clone().with(&v);
        assert_eq!((l.dark, l.material, l.text_percent, l.round), (false, Material::Solid, 125., 4.));
        assert_eq!((l.font.as_deref(), l.glass[0]), (Some("Hack"), 52.));
        // the file's red text was for its dark theme
        assert_eq!((l.text, l.accent_text), (Look::plain(false).text, white()));
        assert!(base.with(&View { theme: Some("black".into()), ..View::default() }).black);
    }
}
