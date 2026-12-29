//! The window's words, in English, Hungarian, Turkish and Korean.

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
    Ko,
}

impl Lang {
    /// The languages with the names their speakers give them, and the codes they are saved under.
    pub const ALL: [(&'static str, &'static str); 4] = [("en", "English"), ("hu", "Magyar"), ("tr", "Türkçe"), ("ko", "한국어")];

    pub fn of(code: &str) -> Lang {
        match code.to_ascii_lowercase().get(..2) {
            Some("hu") => Lang::Hu,
            Some("tr") => Lang::Tr,
            Some("ko") => Lang::Ko,
            _ => Lang::En,
        }
    }

    /// Windows' display language.
    pub fn of_system() -> Option<String> {
        let mut buf = [0u16; 85];
        let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    }

    pub fn t(self, en: &'static str, hu: &'static str, tr: &'static str, ko: &'static str) -> &'static str {
        match self {
            Lang::En => en,
            Lang::Hu => hu,
            Lang::Tr => tr,
            Lang::Ko => ko,
        }
    }

    pub fn show(self, s: Show) -> &'static str {
        match s {
            Show::Pulse => self.t("Bass pulse", "Basszuslüktetés", "Bas vuruşu", "저음 펄스"),
            Show::Spectrum => self.t("Spectrum", "Spektrum", "Spektrum", "스펙트럼"),
            Show::Meter => self.t("Volume meter", "Hangerőmérő", "Ses göstergesi", "볼륨 미터"),
            Show::Beat => self.t("Beat colours", "Ütemszínek", "Ritim renkleri", "박자에 맞춘 색 변화"),
            Show::BeatMeteor => self.t("Beat meteor", "Ütemmeteor", "Ritim meteoru", "박자에 맞춘 유성"),
            Show::Party => self.t("Party", "Buli", "Parti", "파티"),
            Show::Orbit => self.t("Around", "Körbe", "Çevresinde", "순환"),
            Show::Meteor => self.t("Meteor", "Meteor", "Meteor", "유성"),
            Show::Rain => self.t("Shower", "Zápor", "Sağanak", "소나기"),
            Show::Scanner => self.t("Scanner", "Pásztázó", "Tarayıcı", "스캐너"),
            Show::Chase => self.t("Chase", "Futófény", "Koşan ışık", "추적 조명"),
            Show::Wipe => self.t("Wipe", "Törlés", "Süpürme", "쓸기"),
            Show::Flow => self.t("Flow", "Áramlás", "Akış", "흐름"),
            Show::Ripple => self.t("Ripple", "Hullámgyűrű", "Dalgacık", "잔물결"),
            Show::Aurora => self.t("Northern lights", "Sarki fény", "Kuzey ışıkları", "오로라"),
            Show::Plasma => self.t("Plasma", "Plazma", "Plazma", "플라스마"),
            Show::Ocean => self.t("Ocean", "Óceán", "Okyanus", "바다"),
            Show::Fire => self.t("Fire", "Tűz", "Ateş", "불꽃"),
            Show::Candle => self.t("Candle", "Gyertya", "Mum", "촛불"),
            Show::Stars => self.t("Stars", "Csillagok", "Yıldızlar", "별"),
            Show::Heartbeat => self.t("Heartbeat", "Szívverés", "Kalp atışı", "심장 박동"),
            Show::Storm => self.t("Storm", "Vihar", "Fırtına", "폭풍"),
        }
    }

    pub fn group(self, g: Group) -> &'static str {
        match g {
            Group::Music => self.t("Music", "Zene", "Müzik", "음악"),
            Group::Motion => self.t("Motion", "Mozgás", "Hareket", "움직임"),
            Group::Calm => self.t("Calm", "Nyugodt", "Sakin", "차분함"),
            Group::Hardware => self.t("In the hardware", "Hardverben futó", "Donanımda çalışan", "하드웨어 내장"),
        }
    }

    pub fn ready(self, r: &Ready) -> &'static str {
        r.names[self as usize]
    }

    pub fn effect(self, e: Effect) -> &'static str {
        match e {
            Effect::Off => self.t("Off", "Ki", "Kapalı", "끄기"),
            Effect::Static => self.t("Static", "Statikus", "Sabit", "고정"),
            Effect::Breathing => self.t("Breathing", "Légzés", "Nefes", "숨쉬기"),
            Effect::Wave => self.t("Wave", "Hullám", "Dalga", "물결"),
            Effect::Ring => self.t("Cycle", "Színváltás", "Renk döngüsü", "색 순환"),
            Effect::Fire => self.t("Fire", "Tűz", "Ateş", "불꽃"),
            Effect::Lightning => self.t("Lightning", "Villám", "Şimşek", "번개"),
            Effect::Meteor => self.t("Meteor", "Meteor", "Meteor", "유성"),
        }
    }

    pub fn hid(self, e: HidError) -> &'static str {
        match e {
            HidError::NotFound => self.t("No supported USB lighting controller found on this motherboard.", "Ezen az alaplapon nincs támogatott USB-s fényvezérlő.", "Bu anakartta desteklenen bir USB ışık denetleyicisi bulunamadı.", "이 메인보드에서 지원되는 USB 조명 컨트롤러를 찾을 수 없습니다."),
            HidError::OtherFamily => self.t("This board has a lighting controller that rustyglow does not know how to use safely. Nothing was written to it.", "Ennek a lapnak a fényvezérlőjét a rustyglow nem tudja biztonságosan kezelni. Nem írt rá semmit.", "Bu kartta rustyglow'un güvenle kullanmayı bilmediği bir ışık denetleyicisi var. Ona hiçbir şey yazılmadı.", "이 보드의 조명 컨트롤러를 rustyglow가 안전하게 제어하는 방법을 알 수 없습니다. 아무것도 기록하지 않았습니다."),
            HidError::Failed => self.t("The motherboard's controller does not answer.", "Az alaplap vezérlője nem válaszol.", "Anakartın denetleyicisi yanıt vermiyor.", "메인보드 컨트롤러가 응답하지 않습니다."),
            HidError::Overwritten => self.t("The controller holds another look than the one sent. Another lighting program is writing to it.", "A vezérlőben más beállítás van, mint amit küldtünk. Egy másik fényprogram is ír rá.", "Denetleyicideki görünüm gönderilenden farklı. Başka bir ışık programı da ona yazıyor.", "컨트롤러에 전송한 설정과 다른 조명 상태가 저장되어 있습니다. 다른 조명 프로그램이 설정을 변경하고 있습니다."),
        }
    }

    pub fn ram(self, e: &RamError) -> String {
        match e {
            RamError::OtherProgram => self
                .t("Memory was not changed: another lighting program is running on the same bus. Close it first.", "A RAM nem változott: egy másik fényprogram ugyanazt a buszt használja. Előbb zárd be.", "Bellek değiştirilmedi: aynı veri yolunu başka bir ışık programı kullanıyor. Önce onu kapatın.", "메모리 설정을 변경하지 않았습니다. 같은 버스를 다른 조명 프로그램이 사용 중입니다. 먼저 해당 프로그램을 종료하세요.")
                .into(),
            RamError::DriverMissing => {
                self.t("The PawnIO driver does not answer.", "A PawnIO driver nem válaszol.", "PawnIO sürücüsü yanıt vermiyor.", "PawnIO 드라이버가 응답하지 않습니다.").into()
            }
            RamError::Unsupported => self
                .t("The memory bus of this chipset is not supported.", "Ennek a chipsetnek a memóriabusza nem támogatott.", "Bu yonga setinin bellek veri yolu desteklenmiyor.", "이 칩셋의 메모리 버스는 지원되지 않습니다.")
                .into(),
            RamError::Busy => self
                .t("The memory bus was busy too long. Try again.", "A memóriabusz túl sokáig foglalt volt. Próbáld újra.", "Bellek veri yolu çok uzun süre meşguldü. Yeniden deneyin.", "메모리 버스가 너무 오랫동안 사용 중입니다. 다시 시도하세요.")
                .into(),
            RamError::NothingFound => {
                self.t("No memory with a known light found.", "Nem találtam ismert világítású RAM-ot.", "Işığı tanınan bir bellek bulunamadı.", "지원되는 조명이 있는 메모리를 찾을 수 없습니다.").into()
            }
            RamError::UnknownFirmware { name } => format!(
                "{} {name}",
                self.t("This memory's controller is not known, so nothing was written:", "Ennek a RAM-nak a vezérlője ismeretlen, ezért nem írtam rá:", "Bu belleğin denetleyicisi bilinmiyor, bu yüzden hiçbir şey yazılmadı:", "지원 여부를 알 수 없는 메모리 컨트롤러입니다. 아무것도 기록하지 않았습니다:")
            ),
            RamError::Io { address } => format!(
                "{} (0x{address:02X})",
                self.t("A memory module stopped answering. Nothing was saved.", "Egy RAM modul nem válaszolt. Nem mentettem semmit.", "Bir bellek modülü yanıt vermeyi kesti. Hiçbir şey kaydedilmedi.", "메모리 모듈이 응답하지 않습니다. 아무것도 저장하지 않았습니다.")
            ),
            RamError::Mismatch { address } => format!(
                "{} (0x{address:02X})",
                self.t("A memory module did not take the look. Nothing was saved.", "Egy RAM modul nem vette át a beállítást. Nem mentettem semmit.", "Bir bellek modülü görünümü almadı. Hiçbir şey kaydedilmedi.", "메모리 모듈에 조명 설정을 적용하지 못했습니다. 아무것도 저장하지 않았습니다.")
            ),
            RamError::BadRequest => self.t("The request could not be read.", "A kérés nem olvasható.", "İstek okunamadı.", "요청을 읽을 수 없습니다.").into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn korean_selection_and_existing_fallbacks() {
        assert_eq!(Lang::of("ko"), Lang::Ko);
        assert_eq!(Lang::of("ko-KR"), Lang::Ko);
        assert_eq!(Lang::of("KO_kr"), Lang::Ko);
        assert_eq!(Lang::of("hu-HU"), Lang::Hu);
        assert_eq!(Lang::of("tr-TR"), Lang::Tr);
        assert_eq!(Lang::of("fr"), Lang::En);
        assert_eq!(Lang::Ko.t("en", "hu", "tr", "한국어"), "한국어");
        assert_eq!(Lang::ALL[Lang::Ko as usize], ("ko", "한국어"));
    }

    #[test]
    fn korean_safety_messages_keep_diagnostics() {
        let text = Lang::Ko.hid(HidError::OtherFamily);
        assert!(text.contains("아무것도 기록하지 않았습니다"));
        let text = Lang::Ko.ram(&RamError::OtherProgram);
        assert!(text.contains("메모리 설정을 변경하지 않았습니다"));
        let text = Lang::Ko.ram(&RamError::Io { address: 0x50 });
        assert!(text.contains("아무것도 저장하지 않았습니다"));
        assert!(text.contains("0x50"));
    }

    #[test]
    fn every_builtin_preset_has_a_korean_name() {
        for preset in glow_core::presets::READY {
            let name = Lang::Ko.ready(preset);
            assert!(name.chars().any(|c| ('가'..='힣').contains(&c)));
            assert_eq!(Lang::En.ready(preset), preset.names[0]);
            assert_eq!(Lang::Hu.ready(preset), preset.names[1]);
            assert_eq!(Lang::Tr.ready(preset), preset.names[2]);
        }
    }
}
