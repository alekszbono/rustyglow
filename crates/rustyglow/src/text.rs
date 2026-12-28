//! The window's words, in English and Hungarian.

use glow_core::ene::RamError;
use glow_core::hid::HidError;
use glow_core::model::Effect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lang {
    pub hu: bool,
}

impl Lang {
    pub fn of(code: &str) -> Lang {
        Lang { hu: code.to_ascii_lowercase().starts_with("hu") }
    }

    pub fn t(self, en: &'static str, hu: &'static str) -> &'static str {
        if self.hu { hu } else { en }
    }

    pub fn effect(self, e: Effect) -> &'static str {
        match e {
            Effect::Off => self.t("Off", "Ki"),
            Effect::Static => self.t("Static", "Statikus"),
            Effect::Breathing => self.t("Breathing", "Légzés"),
            Effect::Wave => self.t("Wave", "Hullám"),
            Effect::Ring => self.t("Cycle", "Színváltás"),
            Effect::Fire => self.t("Fire", "Tűz"),
            Effect::Lightning => self.t("Lightning", "Villám"),
            Effect::Meteor => self.t("Meteor", "Meteor"),
        }
    }

    pub fn hid(self, e: HidError) -> &'static str {
        match e {
            HidError::NotFound => self.t(
                "No supported USB lighting controller found on this motherboard.",
                "Ezen az alaplapon nincs támogatott USB-s fényvezérlő.",
            ),
            HidError::OtherFamily => self.t(
                "This board has a lighting controller that rustyglow does not know how to use safely. Nothing was written to it.",
                "Ennek a lapnak a fényvezérlőjét a rustyglow nem tudja biztonságosan kezelni. Nem írt rá semmit.",
            ),
            HidError::Failed => self.t("The motherboard's controller does not answer.", "Az alaplap vezérlője nem válaszol."),
            HidError::Overwritten => self.t(
                "The controller holds another look than the one sent. Another lighting program is writing to it.",
                "A vezérlőben más beállítás van, mint amit küldtünk. Egy másik fényprogram is ír rá.",
            ),
        }
    }

    pub fn ram(self, e: &RamError) -> String {
        match e {
            RamError::OtherProgram => self
                .t(
                    "Memory was not changed: another lighting program is running on the same bus. Close it first.",
                    "A RAM nem változott: egy másik fényprogram ugyanazt a buszt használja. Előbb zárd be.",
                )
                .into(),
            RamError::DriverMissing => {
                self.t("The PawnIO driver does not answer.", "A PawnIO driver nem válaszol.").into()
            }
            RamError::Unsupported => self
                .t("The memory bus of this chipset is not supported.", "Ennek a chipsetnek a memóriabusza nem támogatott.")
                .into(),
            RamError::Busy => self
                .t("The memory bus was busy too long. Try again.", "A memóriabusz túl sokáig foglalt volt. Próbáld újra.")
                .into(),
            RamError::NothingFound => {
                self.t("No memory with a known light found.", "Nem találtam ismert világítású RAM-ot.").into()
            }
            RamError::UnknownFirmware { name } => format!(
                "{} {name}",
                self.t(
                    "This memory's controller is not known, so nothing was written:",
                    "Ennek a RAM-nak a vezérlője ismeretlen, ezért nem írtam rá:"
                )
            ),
            RamError::Io { address } => format!(
                "{} (0x{address:02X})",
                self.t("A memory module stopped answering. Nothing was saved.", "Egy RAM modul nem válaszolt. Nem mentettem semmit.")
            ),
            RamError::Mismatch { address } => format!(
                "{} (0x{address:02X})",
                self.t(
                    "A memory module did not take the look. Nothing was saved.",
                    "Egy RAM modul nem vette át a beállítást. Nem mentettem semmit."
                )
            ),
            RamError::BadRequest => self.t("The request could not be read.", "A kérés nem olvasható.").into(),
        }
    }
}
