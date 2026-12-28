//! What rustyglow knows about lighting hardware, without a window.
//!
//! `board` finds the motherboard's controller and `msi`, `msi_older`, `asus`, `gigabyte` and `asrock` speak to it over
//! `hid`. `ene` is lit memory, reached over `pawnio`. `live` draws effects no controller has, with `sound` for those that
//! follow the music, and `presets` keeps the user's looks.

pub mod asrock;
pub mod asus;
pub mod board;
pub mod ene;
pub mod gigabyte;
pub mod hid;
pub mod job;
pub mod lights;
pub mod matching;
pub mod model;
pub mod msi;
pub mod msi_older;
pub mod live;
pub mod pawnio;
pub mod presets;
pub mod preview;
pub mod sound;
pub mod store;
pub mod sys;
