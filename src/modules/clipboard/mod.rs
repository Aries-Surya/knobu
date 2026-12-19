//! Clipboard history, transforms, URL cleaner, SQLite persistence, and daemon monitor (Milestone 3 & 12).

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
    clean_url, content_hash, get_clipboard_image, get_clipboard_text, get_clipboard_types,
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

pub struct ClipboardModule {
    clean_urls: bool,
    strip_whitespace: bool,
    ignore_passwords: bool,
    store_text: bool,
    store_images: bool,
    max_items: usize,
}

impl ClipboardModule {
    pub fn from_settings(settings: &Table) -> Self {
        Self {
            clean_urls: config::get_bool(settings, "clean_urls", true),
            strip_whitespace: config::get_bool(settings, "strip_whitespace", true),
            ignore_passwords: config::get_bool(settings, "ignore_passwords", true),
            store_text: config::get_bool(settings, "store_text", true),
            store_images: config::get_bool(settings, "store_images", true),
            max_items: config::get_i64(settings, "max_items", 50).clamp(1, 500) as usize,
        }
    }
}

impl KnobuModule for ClipboardModule {
    fn id(&self) -> &'static str {
        "clipboard"
    }

    fn run(&self, stop: Arc<AtomicBool>) {
        let Ok(db) = ClipboardStorage::open(None) else {
            tracing::error!(module = "clipboard", "failed to open clipboard SQLite database");
            return;
        };

        // Seed last-seen hash so daemon startup doesn't re-record whatever was already copied.
        let mut last_hash: u64 = get_clipboard_text()
            .map(|t| content_hash(t.as_bytes()))
            .unwrap_or(0);

        while !stop.load(Ordering::SeqCst) {
            for _ in 0..3 {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                thread::sleep(Duration::from_millis(200));
            }

            let types = get_clipboard_types();
            if self.ignore_passwords && is_sensitive_clipboard(&types) {
                continue;
            }

            let has_image = types.iter().any(|t| t == "image/png");
            if self.store_images && has_image {
                if let Some(bytes) = get_clipboard_image() {
                    let h = content_hash(&bytes);
                    if h != last_hash {
                        last_hash = h;
                        let _ = db.add_image_clip(&bytes, self.max_items);
                    }
                    continue;
                }
            }

            if self.store_text {
                if let Some(raw) = get_clipboard_text() {
                    let mut text = if self.strip_whitespace {
                        raw.trim().to_string()
                    } else {
                        raw
                    };
                    if text.is_empty() {
                        continue;
                    }
                    let h = content_hash(text.as_bytes());
                    if h == last_hash {
                        continue;
                    }
                    if self.clean_urls
                        && (text.starts_with("http://") || text.starts_with("https://"))
                    {
                        let cleaned = clean_url(&text);
                        if cleaned != text {
                            set_clipboard_text(&cleaned);
                            text = cleaned;
                        }
                    }
                    last_hash = content_hash(text.as_bytes());
                    let _ = db.add_clip(&text, "text", self.max_items);
                }
            }
        }
    }
}
