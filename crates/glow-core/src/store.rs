//! What rustyglow remembers itself: only what the hardware cannot tell it. A motherboard that can be
//! read is asked, not remembered.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::lights::Lights;
use crate::matching::Match;
use crate::model::{Rgb, Setting};
use crate::presets::Panel;

/// How the user wants the window. What is `None` is as rustyfiles has it, or Windows without rustyfiles.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    /// `light`, `dark` or `black`.
    pub theme: Option<String>,
    pub accent: Option<Rgb>,
    /// `glass`, `mica`, `mica_alt`, `acrylic` or `solid`.
    pub material: Option<String>,
    /// Frost, tint, refraction, saturation, surface: 0 to 100.
    pub glass: Option<[u8; 5]>,
    pub text_percent: Option<u8>,
    /// The panes' corners in pixels.
    pub round: Option<u8>,
    pub compact: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The user turned memory lighting on (the driver and the helper are installed).
    pub ram_on: bool,
    pub ram: Option<Setting>,
    /// How memory's colours are matched to the other lights, and how they were when `ram` was saved in it.
    pub ram_match: Match,
    pub ram_saved_match: Match,
    /// Put the saved look back at sign-in, for hardware that forgets it without power.
    pub restore: bool,
    /// The motherboard's lights as last saved: for `restore`, and for controllers that cannot be read.
    pub lights: Option<Lights>,
    /// The user has answered whether the memory driver may be installed.
    pub asked: bool,
    /// The window's language, when it was chosen in the window: `en`, `hu` or `tr`.
    pub lang: Option<String>,
    pub view: View,
    pub panel: Panel,
    /// The preset whose live effect plays.
    pub playing: Option<u64>,
    /// Play on without the window.
    pub keep_playing: bool,
}

impl State {
    pub fn load(path: &Path) -> State {
        let mut s: State = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        s.ram = s.ram.filter(Setting::is_valid);
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_whole(path, &serde_json::to_vec_pretty(self)?)
    }
}

/// Written beside and moved into place: a reader never sees half a file.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_is_a_fresh_start_and_a_good_one_reads_back() {
        let dir = std::env::temp_dir().join(format!("rustyglow-test-{}", std::process::id()));
        let path = dir.join("state.json");
        assert_eq!(State::load(&path), State::default());
        let s = State { ram_on: true, ram: Some(Setting::default()), restore: true, lights: Some(Lights::default()), asked: true, lang: Some("hu".into()), playing: Some(3), keep_playing: true, ..State::default() };
        s.save(&path).unwrap();
        assert_eq!(State::load(&path), s);
        for broken in ["{", "[]", r#"{"ram_on":3}"#] {
            std::fs::write(&path, broken).unwrap();
            assert_eq!(State::load(&path), State::default());
        }
        std::fs::write(&path, r##"{"ram":{"effect":"static","colors":["#000000"],"brightness":99,"speed":0,"rainbow":false}}"##).unwrap();
        assert_eq!(State::load(&path).ram, None);
        // a file of version 0.1.0
        std::fs::write(&path, r#"{"ram_on":true,"ram":null,"restore":false,"lights":null,"asked":true,"lang":"en"}"#).unwrap();
        assert_eq!(State::load(&path), State { ram_on: true, asked: true, lang: Some("en".into()), ..State::default() });
        let _ = std::fs::remove_dir_all(dir);
    }
}
