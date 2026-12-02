// The window's language. There is one window, so the chosen language is kept
// in one place that every page and widget reads with `t("Türkçe", "English")`.
// It is remembered between runs (settings.rs).

use std::sync::atomic::{AtomicU8, Ordering};

use super::settings;
pub use crate::lang::Lang;

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn lang() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::Tr,
    }
}

/// Switches the language and remembers it for the next start
pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
    settings::set("language", lang.code());
}

/// Reads the language chosen last time (Turkish when there is none)
pub fn load() {
    let saved = settings::get("language")
        .and_then(|code| Lang::from_code(&code))
        .unwrap_or_default();
    CURRENT.store(saved as u8, Ordering::Relaxed);
}

/// The Turkish or the English text, in the current language
pub fn t<'a>(tr: &'a str, en: &'a str) -> &'a str {
    lang().t(tr, en)
}

/// Like `t` for anything, e.g. two `format!`s
pub fn pick<T>(tr: T, en: T) -> T {
    lang().pick(tr, en)
}
