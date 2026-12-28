//! The window's words, in English, Hungarian and Turkish.

use glow_core::ene::RamError;
use glow_core::hid::HidError;
use glow_core::live::Show;
use glow_core::model::Effect;
use glow_core::presets::{Group, Ready};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Hu,
    Tr,
}

impl Lang {
    /// The languages with the names their speakers give them, and the codes they are saved under.
    pub const ALL: [(&'static str, &'static str); 3] = [("en", "English"), ("hu", "Magyar"), ("tr", "Türkçe")];

    pub fn of(code: &str) -> Lang {
        match code.to_ascii_lowercase().get(..2) {
            Some("hu") => Lang::Hu,
            Some("tr") => Lang::Tr,
            _ => Lang::En,
        }
    }

    /// Windows' display language.
    pub fn of_system() -> Option<String> {
        let mut buf = [0u16; 85];
        let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    }

    pub fn t(self, en: &'static str, hu: &'static str, tr: &'static str) -> &'static str {
        match self {
            Lang::En => en,
            Lang::Hu => hu,
            Lang::Tr => tr,
        }
    }

    pub fn show(self, s: Show) -> &'static str {
        match s {
            Show::Pulse => self.t("Bass pulse", "Basszuslüktetés", "Bas vuruşu"),
            Show::Spectrum => self.t("Spectrum", "Spektrum", "Spektrum"),
            Show::Meter => self.t("Volume meter", "Hangerőmérő", "Ses göstergesi"),
            Show::Beat => self.t("Beat colours", "Ütemszínek", "Ritim renkleri"),
            Show::BeatMeteor => self.t("Beat meteor", "Ütemmeteor", "Ritim meteoru"),
            Show::Party => self.t("Party", "Buli", "Parti"),
            Show::Orbit => self.t("Around", "Körbe", "Çevresinde"),
            Show::Meteor => self.t("Meteor", "Meteor", "Meteor"),
            Show::Rain => self.t("Shower", "Zápor", "Sağanak"),
            Show::Scanner => self.t("Scanner", "Pásztázó", "Tarayıcı"),
            Show::Chase => self.t("Chase", "Futófény", "Koşan ışık"),
            Show::Wipe => self.t("Wipe", "Törlés", "Süpürme"),
            Show::Flow => self.t("Flow", "Áramlás", "Akış"),
            Show::Ripple => self.t("Ripple", "Hullámgyűrű", "Dalgacık"),
            Show::Aurora => self.t("Northern lights", "Sarki fény", "Kuzey ışıkları"),
            Show::Plasma => self.t("Plasma", "Plazma", "Plazma"),
            Show::Ocean => self.t("Ocean", "Óceán", "Okyanus"),
            Show::Fire => self.t("Fire", "Tűz", "Ateş"),
            Show::Candle => self.t("Candle", "Gyertya", "Mum"),
            Show::Stars => self.t("Stars", "Csillagok", "Yıldızlar"),
            Show::Heartbeat => self.t("Heartbeat", "Szívverés", "Kalp atışı"),
            Show::Storm => self.t("Storm", "Vihar", "Fırtına"),
        }
    }

    pub fn group(self, g: Group) -> &'static str {
        match g {
            Group::Music => self.t("Music", "Zene", "Müzik"),
            Group::Motion => self.t("Motion", "Mozgás", "Hareket"),
            Group::Calm => self.t("Calm", "Nyugodt", "Sakin"),
            Group::Hardware => self.t("In the hardware", "Hardverben futó", "Donanımda çalışan"),
        }
    }

    pub fn ready(self, r: &Ready) -> &'static str {
        r.names[self as usize]
    }

    pub fn effect(self, e: Effect) -> &'static str {
        match e {
            Effect::Off => self.t("Off", "Ki", "Kapalı"),
            Effect::Static => self.t("Static", "Statikus", "Sabit"),
            Effect::Breathing => self.t("Breathing", "Légzés", "Nefes"),
            Effect::Wave => self.t("Wave", "Hullám", "Dalga"),
            Effect::Ring => self.t("Cycle", "Színváltás", "Renk döngüsü"),
            Effect::Fire => self.t("Fire", "Tűz", "Ateş"),
            Effect::Lightning => self.t("Lightning", "Villám", "Şimşek"),
            Effect::Meteor => self.t("Meteor", "Meteor", "Meteor"),
        }
    }

    pub fn hid(self, e: HidError) -> &'static str {
        match e {
            HidError::NotFound => self.t("No supported USB lighting controller found on this motherboard.", "Ezen az alaplapon nincs támogatott USB-s fényvezérlő.", "Bu anakartta desteklenen bir USB ışık denetleyicisi bulunamadı."),
            HidError::OtherFamily => self.t("This board has a lighting controller that rustyglow does not know how to use safely. Nothing was written to it.", "Ennek a lapnak a fényvezérlőjét a rustyglow nem tudja biztonságosan kezelni. Nem írt rá semmit.", "Bu kartta rustyglow'un güvenle kullanmayı bilmediği bir ışık denetleyicisi var. Ona hiçbir şey yazılmadı."),
            HidError::Failed => self.t("The motherboard's controller does not answer.", "Az alaplap vezérlője nem válaszol.", "Anakartın denetleyicisi yanıt vermiyor."),
            HidError::Overwritten => self.t("The controller holds another look than the one sent. Another lighting program is writing to it.", "A vezérlőben más beállítás van, mint amit küldtünk. Egy másik fényprogram is ír rá.", "Denetleyicideki görünüm gönderilenden farklı. Başka bir ışık programı da ona yazıyor."),
        }
    }

    pub fn ram(self, e: &RamError) -> String {
        match e {
            RamError::OtherProgram => self
                .t("Memory was not changed: another lighting program is running on the same bus. Close it first.", "A RAM nem változott: egy másik fényprogram ugyanazt a buszt használja. Előbb zárd be.", "Bellek değiştirilmedi: aynı veri yolunu başka bir ışık programı kullanıyor. Önce onu kapatın.")
                .into(),
            RamError::DriverMissing => {
                self.t("The PawnIO driver does not answer.", "A PawnIO driver nem válaszol.", "PawnIO sürücüsü yanıt vermiyor.").into()
            }
            RamError::Unsupported => self
                .t("The memory bus of this chipset is not supported.", "Ennek a chipsetnek a memóriabusza nem támogatott.", "Bu yonga setinin bellek veri yolu desteklenmiyor.")
                .into(),
            RamError::Busy => self
                .t("The memory bus was busy too long. Try again.", "A memóriabusz túl sokáig foglalt volt. Próbáld újra.", "Bellek veri yolu çok uzun süre meşguldü. Yeniden deneyin.")
                .into(),
            RamError::NothingFound => {
                self.t("No memory with a known light found.", "Nem találtam ismert világítású RAM-ot.", "Işığı tanınan bir bellek bulunamadı.").into()
            }
            RamError::UnknownFirmware { name } => format!(
                "{} {name}",
                self.t("This memory's controller is not known, so nothing was written:", "Ennek a RAM-nak a vezérlője ismeretlen, ezért nem írtam rá:", "Bu belleğin denetleyicisi bilinmiyor, bu yüzden hiçbir şey yazılmadı:")
            ),
            RamError::Io { address } => format!(
                "{} (0x{address:02X})",
                self.t("A memory module stopped answering. Nothing was saved.", "Egy RAM modul nem válaszolt. Nem mentettem semmit.", "Bir bellek modülü yanıt vermeyi kesti. Hiçbir şey kaydedilmedi.")
            ),
            RamError::Mismatch { address } => format!(
                "{} (0x{address:02X})",
                self.t("A memory module did not take the look. Nothing was saved.", "Egy RAM modul nem vette át a beállítást. Nem mentettem semmit.", "Bir bellek modülü görünümü almadı. Hiçbir şey kaydedilmedi.")
            ),
            RamError::BadRequest => self.t("The request could not be read.", "A kérés nem olvasható.", "İstek okunamadı.").into(),
        }
    }
}
