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
    set_lang_runtime(lang);
    crate::config::set("lang", if is_english() { "en" } else { "ru" });
}

/// Switch the language for this run only (W57-4: test/screenshot
/// modes must not overwrite the saved setting).
pub fn set_lang_runtime(lang: &str) {
    let en = lang.eq_ignore_ascii_case("en") || lang.eq_ignore_ascii_case("english");
    ENGLISH.store(en, Ordering::Relaxed);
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
    // W57-5: the template is split on its placeholders — the former
    // whole-string `replacen` swallowed the NEXT placeholder when an
    // argument itself contained "{}" (a file path, an entry title)
    let template = t(template);
    let mut parts = template.split("{}");
    let mut out = String::new();
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for (i, part) in parts.enumerate() {
        if let Some(a) = args.get(i) {
            out.push_str(&a.to_string());
        } else {
            out.push_str("{}");
        }
        out.push_str(part);
    }
    out
}

/// W57-5: translate an ENGLISH source literal (the C++ port kept a
/// few: "Books", "New Field", "General"…). In the Russian UI it is
/// looked up by its English value in the dictionary; the English UI
/// shows it as is.
pub fn te(s: &str) -> String {
    if is_english() {
        return s.to_string();
    }
    dict()
        .iter()
        .find(|(_, en)| **en == s)
        .map(|(ru, _)| (*ru).to_string())
        .unwrap_or_else(|| s.to_string())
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
