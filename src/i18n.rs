// SPDX-License-Identifier: GPL-2.0-or-later
//! Interface language switch (Русский / English).
//!
//! Every user-visible string in the sources is written in Russian;
//! `t()` returns it unchanged for RU and looks up the English
//! translation for EN. The choice is stored in the config ("lang")
//! and applied live — no restart needed, every `t()` call happens
//! during drawing.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Set the interface language ("ru" | "en").
pub fn set_lang(lang: &str) {
    let en = lang.eq_ignore_ascii_case("en") || lang.eq_ignore_ascii_case("english");
    ENGLISH.store(en, Ordering::Relaxed);
    crate::config::set("lang", if en { "en" } else { "ru" });
}

/// True when the English UI is active.
pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// The current language code ("ru" | "en").
pub fn lang() -> &'static str {
    if is_english() {
        "en"
    } else {
        "ru"
    }
}

/// Translate a template and fill its `{}` placeholders left to right
/// (format! requires a literal, so translated templates go through
/// this helper instead).
pub fn tf(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = t(template);
    for a in args {
        out = out.replacen("{}", &a.to_string(), 1);
    }
    out
}

/// Translate a UI string. RU: the source text as is. EN: the
/// dictionary translation (falls back to the source text when a
/// string is not translated yet).
pub fn t(s: &str) -> String {
    if is_english() {
        if let Some(en) = dict().get(s) {
            return (*en).to_string();
        }
    }
    s.to_string()
}

/// RU → EN dictionary. Built once on the first EN lookup.
fn dict() -> &'static HashMap<&'static str, &'static str> {
    static DICT: std::sync::OnceLock<HashMap<&'static str, &'static str>> =
        std::sync::OnceLock::new();
    DICT.get_or_init(|| build_dict())
}

include!("i18n_dict.rs");

#[cfg(test)]
mod tests {
    use super::*;

    // NOTE: one test function instead of three — `set_lang` flips a
    // process-wide atomic, so parallel #[test] functions racing on it
    // made the EN assertions fail intermittently.
    #[test]
    fn translations_ru_identity_en_lookup_fallback() {
        set_lang("ru");
        assert_eq!(t("Название"), "Название");
        set_lang("en");
        assert_eq!(t("Название"), "Title");
        assert!(!t("Файл").is_empty());
        assert_eq!(
            t("такой строки нет в словаре 123"),
            "такой строки нет в словаре 123"
        );
        set_lang("ru");
    }
}
