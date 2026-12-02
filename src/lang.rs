// The two languages of the window and of the exported files: Turkish and
// English. Each text is written in place as a pair, `lang.t("Kaydet", "Save")`,
// so a screen and its translation are read together and none can go missing.

use crate::model::Weekday;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Tr,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Tr, Lang::En];

    /// The Turkish or the English text
    pub fn t<'a>(self, tr: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Tr => tr,
            Lang::En => en,
        }
    }

    /// Like `t` for anything, e.g. two `format!`s
    pub fn pick<T>(self, tr: T, en: T) -> T {
        match self {
            Lang::Tr => tr,
            Lang::En => en,
        }
    }

    /// Its own name, as shown in the language switch
    pub fn name(self) -> &'static str {
        match self {
            Lang::Tr => "Türkçe",
            Lang::En => "English",
        }
    }

    /// "tr" / "en", for files and HTML
    pub fn code(self) -> &'static str {
        match self {
            Lang::Tr => "tr",
            Lang::En => "en",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code.trim())
    }

    /// The name of a day, e.g. "Çarşamba" / "Wednesday"
    pub fn day(self, day: Weekday) -> &'static str {
        match self {
            Lang::Tr => match day {
                Weekday::Monday => "Pazartesi",
                Weekday::Tuesday => "Salı",
                Weekday::Wednesday => "Çarşamba",
                Weekday::Thursday => "Perşembe",
                Weekday::Friday => "Cuma",
                Weekday::Saturday => "Cumartesi",
                Weekday::Sunday => "Pazar",
            },
            Lang::En => match day {
                Weekday::Monday => "Monday",
                Weekday::Tuesday => "Tuesday",
                Weekday::Wednesday => "Wednesday",
                Weekday::Thursday => "Thursday",
                Weekday::Friday => "Friday",
                Weekday::Saturday => "Saturday",
                Weekday::Sunday => "Sunday",
            },
        }
    }
}
