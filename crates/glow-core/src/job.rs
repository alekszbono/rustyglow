//! What the window and the elevated memory helper say to each other: a request file the user can write, and a status
//! file only the helper can.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::ene::RamError;
use crate::model::Setting;
use crate::sys;

pub const TASK: &str = "rustyglow-ram";
/// Goes up when the helper itself has to change. A window that needs a newer one asks for Windows' permission again;
/// other new versions leave the installed helper as it is.
pub const HELPER_REVISION: u32 = 1;
/// The PawnIO that FACEIT stopped refusing; an older one is brought up to it.
pub const PAWNIO_VERSION: [u32; 3] = [2, 2, 0];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// Tells one request's answer from an earlier one's.
    pub id: u64,
    pub setting: Setting,
    pub save: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub id: u64,
    /// The installed helper's [`HELPER_REVISION`]. Version 0.1.0 did not say it.
    #[serde(default = "first_revision")]
    pub helper: u32,
    pub error: Option<RamError>,
    pub sticks: Vec<StickInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickInfo {
    pub address: u8,
    pub firmware: String,
    pub leds: u8,
}

fn first_revision() -> u32 {
    1
}

pub fn request_path() -> Option<PathBuf> {
    Some(sys::config_dir()?.join("ram-request.json"))
}

pub fn status_path() -> Option<PathBuf> {
    Some(sys::helper_dir()?.join("ram-status.json"))
}

/// The request comes from a file any program of the user's can write, so nothing in it is taken on trust.
pub fn parse_request(bytes: &[u8]) -> Result<Request, RamError> {
    if bytes.len() > 4096 {
        return Err(RamError::BadRequest);
    }
    serde_json::from_slice::<Request>(bytes).ok().filter(|r| r.setting.is_valid()).ok_or(RamError::BadRequest)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_helper_of_the_first_version_is_still_good() {
        let said = r#"{"id":5,"error":null,"sticks":[{"address":113,"firmware":"AUDA0-E6K5-0101","leds":8}]}"#;
        assert_eq!(serde_json::from_str::<Status>(said).unwrap().helper, HELPER_REVISION);
    }

    use super::*;
    use crate::model::Rgb;

    fn json(r: &Request) -> Vec<u8> {
        serde_json::to_vec(r).unwrap()
    }

    #[test]
    fn only_a_sound_request_is_taken() {
        let ok = Request { id: 7, setting: Setting::default(), save: true };
        assert_eq!(parse_request(&json(&ok)), Ok(ok.clone()));

        let with = |f: fn(&mut Setting)| {
            let mut r = ok.clone();
            f(&mut r.setting);
            json(&r)
        };
        let extra = String::from_utf8(json(&ok)).unwrap().replacen('{', r#"{"address":80,"#, 1);
        for bad in [
            with(|s| s.brightness = 6),
            with(|s| s.speed = 3),
            with(|s| s.colors.clear()),
            with(|s| s.colors = vec![Rgb::default(); 5]),
            extra.into_bytes(),
            vec![b' '; 5000],
            b"{".to_vec(),
            vec![],
        ] {
            assert_eq!(parse_request(&bad), Err(RamError::BadRequest));
        }
    }
}
