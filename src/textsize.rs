// SPDX-License-Identifier: GPL-2.0-or-later
//! Text size settings — three independently adjustable text sizes
//! (Settings dialog): the BUTTON text, the text in the panels and
//! windows, and the ENTRY-FIELD text. All three live in atomic statics
//! (read by the style application on every frame), persist in the
//! config ("text_button", "text_panel", "text_field") and default to
//! 15.0 pt — the egui Body default.

use std::sync::atomic::{AtomicU32, Ordering};

/// The three sizes as raw f32 bits in atomics (f32 has no atomic).
static BUTTON: AtomicU32 = AtomicU32::new(15.0f32.to_bits());
static PANEL: AtomicU32 = AtomicU32::new(15.0f32.to_bits());
static FIELD: AtomicU32 = AtomicU32::new(15.0f32.to_bits());

fn read(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

fn write(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

/// Load the persisted sizes into the atomics (startup).
pub fn init_from_config() {
    for (key, slot) in [("text_button", &BUTTON), ("text_panel", &PANEL), ("text_field", &FIELD)] {
        let raw = crate::config::get(key);
        if let Ok(v) = raw.parse::<f32>() {
            if (9.0..=24.0).contains(&v) {
                write(slot, v);
            }
        }
    }
}

/// Persist the current sizes (Settings → Сохранить).
pub fn save_to_config() {
    crate::config::set("text_button", &format!("{}", button()));
    crate::config::set("text_panel", &format!("{}", panel()));
    crate::config::set("text_field", &format!("{}", field()));
}

/// The BUTTON text size (buttons of the toolbar and dialogs).
pub fn button() -> f32 {
    read(&BUTTON)
}
/// The PANEL text size (labels in the panels and windows).
pub fn panel() -> f32 {
    read(&PANEL)
}
/// The ENTRY-FIELD text size (the editable values of the records).
pub fn field() -> f32 {
    read(&FIELD)
}

/// Set the three sizes (clamped to a sane 9–24 pt range).
pub fn set_all(btn: f32, pnl: f32, fld: f32) {
    let clamp = |v: f32| v.clamp(9.0, 24.0);
    write(&BUTTON, clamp(btn));
    write(&PANEL, clamp(pnl));
    write(&FIELD, clamp(fld));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_roundtrip_and_clamp() {
        set_all(16.0, 14.0, 12.5);
        assert_eq!((button(), panel(), field()), (16.0, 14.0, 12.5));
        // out-of-range values clamp to the sane band
        set_all(4.0, 100.0, 0.0);
        assert_eq!(button(), 9.0);
        assert_eq!(panel(), 24.0);
        assert_eq!(field(), 9.0);
        // restore the defaults
        set_all(15.0, 15.0, 15.0);
    }
}
