//! Clipboard history, transforms, URL cleaner, SQLite persistence, and passive capture (Milestone 3 & 12).

pub mod storage;
pub mod transforms;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use toml::{Table, Value as TomlValue};

use crate::config;
use crate::daemon::KnobuModule;
use storage::{
    clean_url, get_clipboard_image, get_clipboard_text, get_clipboard_types,
    is_sensitive_clipboard, set_clipboard_text, ClipboardStorage,
};

pub fn defaults() -> Table {
    let mut t = Table::new();
    t.insert("enabled".into(), TomlValue::Boolean(true));
    t.insert("bypass".into(), TomlValue::Boolean(false));
    t.insert("hotkey".into(), TomlValue::String("super+v".into()));
    t.insert("plain_hotkey".into(), TomlValue::String("super+shift+v".into()));
    t.insert("clean_urls".into(), TomlValue::Boolean(true));
    t.insert("strip_whitespace".into(), TomlValue::Boolean(true));
    t.insert("ignore_passwords".into(), TomlValue::Boolean(true));
    t.insert("store_text".into(), TomlValue::Boolean(true));
    t.insert("store_images".into(), TomlValue::Boolean(true));
    t.insert("direct_paste".into(), TomlValue::Boolean(true));
    t.insert("exclusive".into(), TomlValue::Boolean(true));
    t.insert("max_items".into(), TomlValue::Integer(50));
    t
}

/// Passively capture current clipboard contents (called after Ctrl+C / Ctrl+X or on popup open).
/// Never runs in a background polling loop, avoiding Wayland ghost-window focus flashes from `wl-paste`.
pub fn capture_current_clipboard() {
    let data = config::load(None);
    let tbl = data.get("clipboard").and_then(|v| v.as_table());
    let enabled = tbl.map(|t| config::get_bool(t, "enabled", true) && !config::get_bool(t, "bypass", false)).unwrap_or(true);
    if !enabled {
        return;
    }
    let clean_urls = tbl.map(|t| config::get_bool(t, "clean_urls", true)).unwrap_or(true);
    let strip_whitespace = tbl.map(|t| config::get_bool(t, "strip_whitespace", true)).unwrap_or(true);
    let ignore_passwords = tbl.map(|t| config::get_bool(t, "ignore_passwords", true)).unwrap_or(true);
    let store_text = tbl.map(|t| config::get_bool(t, "store_text", true)).unwrap_or(true);
    let store_images = tbl.map(|t| config::get_bool(t, "store_images", true)).unwrap_or(true);
    let max_items = tbl.map(|t| config::get_i64(t, "max_items", 50).clamp(1, 500) as usize).unwrap_or(50);

    let Ok(db) = ClipboardStorage::open(None) else {
        return;
    };
    let types = get_clipboard_types();
    if ignore_passwords && is_sensitive_clipboard(&types) {
        return;
    }
    if store_images && types.iter().any(|t| t == "image/png") {
        if let Some(bytes) = get_clipboard_image() {
            let _ = db.add_image_clip(&bytes, max_items);
            return;
        }
    }
    if store_text {
        if let Some(raw) = get_clipboard_text() {
            let mut text = if strip_whitespace { raw.trim().to_string() } else { raw };
            if text.is_empty() {
                return;
            }
            if clean_urls && (text.starts_with("http://") || text.starts_with("https://")) {
                let cleaned = clean_url(&text);
                if cleaned != text {
                    set_clipboard_text(&cleaned);
                    text = cleaned;
                }
            }
            let _ = db.add_clip(&text, "text", max_items);
        }
    }
}

pub struct ClipboardModule;

impl ClipboardModule {
    pub fn from_settings(_settings: &Table) -> Self {
        Self
    }
}

impl KnobuModule for ClipboardModule {
    fn id(&self) -> &'static str {
        "clipboard"
    }

    fn run(&self, stop: Arc<AtomicBool>) {
        // Passive mode: `HotkeysModule` invokes `capture_current_clipboard()` on Ctrl+C / Ctrl+X.
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(500));
        }
    }
}
