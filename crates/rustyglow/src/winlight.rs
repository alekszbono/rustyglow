//! Devices of any maker that speak Windows' Dynamic Lighting (HID LampArray). Windows itself lights them and remembers
//! the look, so this only changes Windows' own settings: Settings › Personalisation › Dynamic Lighting.

use glow_core::model::{Effect, MAX_BRIGHTNESS, Rgb, Setting};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegGetValueW, RegSetKeyValueW};
use windows::core::{HSTRING, w};

pub const EFFECTS: [Effect; 5] = [Effect::Static, Effect::Breathing, Effect::Ring, Effect::Wave, Effect::Off];

const KEY: windows::core::PCWSTR = w!(r"Software\Microsoft\Lighting");

fn get(name: &str) -> Option<u32> {
    let (mut v, mut len) = (0u32, 4u32);
    let r = unsafe {
        let out = Some((&raw mut v).cast());
        RegGetValueW(HKEY_CURRENT_USER, KEY, &HSTRING::from(name), RRF_RT_REG_DWORD, None, out, Some(&mut len))
    };
    r.is_ok().then_some(v)
}

fn set(name: &str, v: u32) -> bool {
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, KEY, &HSTRING::from(name), REG_DWORD.0, Some((&raw const v).cast()), 4).is_ok()
    }
}

/// Windows keeps a colour as 0xAABBGGRR.
fn pack(c: Rgb) -> u32 {
    u32::from_le_bytes([c.r, c.g, c.b, 0xff])
}

pub fn read() -> Setting {
    let [r, g, b, _] = get("Color").unwrap_or(0xffff_ffff).to_le_bytes();
    Setting {
        effect: match (get("AmbientLightingEnabled"), get("EffectType")) {
            (Some(0), _) => Effect::Off,
            (_, Some(1)) => Effect::Breathing,
            (_, Some(2)) => Effect::Ring,
            (_, Some(4)) => Effect::Wave,
            _ => Effect::Static,
        },
        colors: vec![Rgb::new(r, g, b)],
        brightness: (get("Brightness").unwrap_or(100).min(100) / 20) as u8,
        speed: (get("Speed").unwrap_or(5).min(10) / 4) as u8,
        rainbow: false,
    }
}

pub fn write(s: &Setting) -> bool {
    if s.effect == Effect::Off {
        return set("AmbientLightingEnabled", 0);
    }
    let c = s.used_colors();
    let effect = match s.effect {
        Effect::Breathing => 1,
        Effect::Ring => 2,
        Effect::Wave => 4,
        _ => 0,
    };
    [
        ("UseSystemAccentColor", 0),
        ("Color", pack(c[0])),
        ("Color2", pack(c[c.len() - 1])),
        ("Brightness", u32::from(s.brightness.min(MAX_BRIGHTNESS)) * 20),
        ("Speed", u32::from(s.speed) * 4 + 1),
        ("EffectType", effect),
        ("AmbientLightingEnabled", 1),
    ]
    .into_iter()
    .all(|(k, v)| set(k, v))
}
