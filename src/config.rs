// SPDX-License-Identifier: GPL-2.0-or-later
//! Configuration — replaces KConfig with a JSON file in the config
//! directory (~/.config/tellico-plus/config.json), like
//! src/config/tellico_config.kcfg but simplified to the keys we use.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// All settings with their defaults (like the KConfig defaults).
pub fn defaults() -> HashMap<String, String> {
    [
        ("fetch_auto_add", "false"),
        ("quote_style", "braces"),
        ("bibtex_expand_macros", "false"),
        ("bibtex_package_url", "true"),
        ("bibtex_skip_empty", "false"),
        ("html_grouped", "true"),
        ("text_grouped", "true"),
        ("max_recent_files", "6"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn config_path() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(&format!("{}/.config", home_dir())));
    base.join("tellico-plus").join("config.json")
}

fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())
}

fn store() -> &'static Mutex<HashMap<String, String>> {
    static S: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    S.get_or_init(|| {
        let mut m = defaults();
        // load the file if present
        if let Ok(text) = std::fs::read_to_string(config_path()) {
            if let Ok(serde_json::Value::Object(obj)) = serde_json::from_str(&text) {
                for (k, v) in obj {
                    if let Some(s) = v.as_str() {
                        m.insert(k, s.to_string());
                    }
                }
            }
        }
        Mutex::new(m)
    })
}

/// Read a setting (empty string if unset).
pub fn get(key: &str) -> String {
    store()
        .lock()
        .unwrap()
        .get(key)
        .cloned()
        .unwrap_or_default()
}

/// Read a bool setting.
pub fn get_bool(key: &str) -> bool {
    get(key) == "true" || get(key) == "1"
}

/// Write a setting and save the file.
pub fn set(key: &str, value: &str) {
    let mut s = store().lock().unwrap();
    // W57-4: an unchanged value does not touch the disk
    if s.get(key).map(|v| v == value).unwrap_or(false) {
        return;
    }
    s.insert(key.to_string(), value.to_string());
    let json: HashMap<String, String> = s.clone();
    let path = config_path();
    let _ = std::fs::create_dir_all(config_path().parent().unwrap());
    // W57-4: written through a temp file + rename — a crash in the
    // middle of the write used to truncate the whole config
    let tmp = path.with_extension("json.tmp");
    let ok = std::fs::write(&tmp, serde_json::to_string_pretty(&json).unwrap_or_default()).is_ok()
        && std::fs::rename(&tmp, &path).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The recent files list (paths), newest first.
pub fn recent_files() -> Vec<PathBuf> {
    get("recent_files")
        .split('\n')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}
pub fn push_recent_file(path: &std::path::Path) {
    let mut files = recent_files();
    files.retain(|p| p != path);
    files.insert(0, path.to_path_buf());
    files.truncate(6);
    let joined = files
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    set("recent_files", &joined);
}

/// Does the settings file exist?
pub fn config_file_exists() -> bool {
    config_path().exists()
}

/// The settings file path (shown in the Settings dialog).
pub fn config_file_path() -> std::path::PathBuf {
    config_path()
}

/// Delete the settings file and reset every setting to its default —
/// the «Удалить настройки» action. The directory itself stays (it may
/// hold other files); the next `set` recreates the file.
pub fn delete_config() {
    let _ = std::fs::remove_file(config_path());
    let mut s = store().lock().unwrap();
    *s = defaults();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_set() {
        // set/get roundtrip (writes into HOME, use a temp HOME)
        std::env::set_var("HOME", "/tmp/tellico-config-test");
        assert_eq!(get("quote_style"), "braces");
        set("quote_style", "quotes");
        assert_eq!(get("quote_style"), "quotes");
        // restore
        set("quote_style", "braces");
    }
}
