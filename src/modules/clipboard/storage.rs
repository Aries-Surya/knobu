//! Clipboard SQLite storage, URL cleaner, system clipboard I/O, and paste simulation.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode};
use rusqlite::{params, Connection};

use crate::config::data_dir;

pub const TRACKING_PARAMS: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_id",
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "msclkid",
    "mc_eid",
    "si",
    "igshid",
    "srsltid",
    "yclid",
    "zanpid",
    "ref_src",
];

const PASSWORD_HINT_TYPES: &[&str] = &[
    "x-kde-passwordmanagerhint",
    "application/x-keepassxc-metadata",
    "text/x-password",
    "application/x-secret",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub id: i64,
    pub kind: String,
    pub content: String,
    pub preview: String,
    pub timestamp: f64,
    pub pinned: bool,
}

impl Clip {
    pub fn formatted_time(&self) -> String {
        let secs = self.timestamp as i64;
        DateTime::from_timestamp(secs, 0)
            .map(|dt| dt.with_timezone(&Local).format("%-I:%M %p").to_string())
            .unwrap_or_default()
    }
}

pub fn clean_url(url: &str) -> String {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return trimmed.to_string();
    }
    let (without_frag, frag) = match trimmed.split_once('#') {
        Some((a, b)) => (a, Some(b)),
        None => (trimmed, None),
    };
    let Some((base, query)) = without_frag.split_once('?') else {
        return trimmed.to_string();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let key = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair).to_lowercase();
            !key.is_empty() && !key.starts_with("utm_") && !TRACKING_PARAMS.contains(&key.as_str())
        })
        .collect();
    let mut out = if kept.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", kept.join("&"))
    };
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

pub fn parse_png_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() >= 24 && data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
        let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
        return Some((w, h));
    }
    None
}

pub fn is_sensitive_clipboard(types: &[String]) -> bool {
    types.iter().any(|t| {
        let lower = t.trim().to_lowercase();
        PASSWORD_HINT_TYPES.contains(&lower.as_str())
    })
}

pub fn get_clipboard_types() -> Vec<String> {
    if let Ok(out) = Command::new("wl-paste").arg("--list-types").output() {
        if out.status.success() {
            return String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    if let Ok(out) = Command::new("xclip")
        .args(["-o", "-selection", "clipboard", "-t", "TARGETS"])
        .output()
    {
        if out.status.success() {
            return String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    Vec::new()
}

pub fn get_clipboard_text() -> Option<String> {
    for (bin, args) in [
        ("wl-paste", &["--no-newline"][..]),
        ("xclip", &["-o", "-selection", "clipboard"][..]),
        ("xsel", &["--clipboard", "--output"][..]),
    ] {
        if let Ok(out) = Command::new(bin).args(args).output() {
            if out.status.success() {
                return Some(String::from_utf8_lossy(&out.stdout).to_string());
            }
        }
    }
    None
}

pub fn set_clipboard_text(text: &str) -> bool {
    for (bin, args) in [
        ("wl-copy", &[][..]),
        ("xclip", &["-selection", "clipboard"][..]),
        ("xsel", &["--clipboard", "--input"][..]),
    ] {
        if let Ok(mut child) = Command::new(bin)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

pub fn get_clipboard_image() -> Option<Vec<u8>> {
    for (bin, args) in [
        ("wl-paste", &["--type", "image/png"][..]),
        ("xclip", &["-o", "-selection", "clipboard", "-t", "image/png"][..]),
    ] {
        if let Ok(out) = Command::new(bin).args(args).output() {
            if out.status.success() && out.stdout.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Some(out.stdout);
            }
        }
    }
    None
}

pub fn set_clipboard_image(path: &str) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    for (bin, args) in [
        ("wl-copy", &["--type", "image/png"][..]),
        ("xclip", &["-selection", "clipboard", "-t", "image/png"][..]),
    ] {
        if let Ok(mut child) = Command::new(bin)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(&bytes);
            }
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

/// Simulate `Ctrl+V` into the previously focused window via `uinput`.
pub fn simulate_paste() -> bool {
    thread::sleep(Duration::from_millis(120));
    let mut keys = AttributeSet::<KeyCode>::new();
    keys.insert(KeyCode::KEY_LEFTCTRL);
    keys.insert(KeyCode::KEY_V);
    let Ok(mut dev) = VirtualDevice::builder()
        .and_then(|b| b.name("knobu-clipboard-paste").with_keys(&keys)?.build())
    else {
        return false;
    };
    thread::sleep(Duration::from_millis(30));
    let events = [
        InputEvent::new(EventType::KEY.0, KeyCode::KEY_LEFTCTRL.0, 1),
        InputEvent::new(EventType::SYNCHRONIZATION.0, 0, 0),
        InputEvent::new(EventType::KEY.0, KeyCode::KEY_V.0, 1),
        InputEvent::new(EventType::SYNCHRONIZATION.0, 0, 0),
        InputEvent::new(EventType::KEY.0, KeyCode::KEY_V.0, 0),
        InputEvent::new(EventType::SYNCHRONIZATION.0, 0, 0),
        InputEvent::new(EventType::KEY.0, KeyCode::KEY_LEFTCTRL.0, 0),
        InputEvent::new(EventType::SYNCHRONIZATION.0, 0, 0),
    ];
    dev.emit(&events).is_ok()
}

pub fn content_hash(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

pub struct ClipboardStorage {
    conn: Connection,
    images_dir: PathBuf,
}

impl ClipboardStorage {
    pub fn open(db_path: Option<&Path>) -> rusqlite::Result<Self> {
        let base = data_dir();
        let path: PathBuf = match db_path {
            Some(p) => p.to_path_buf(),
            None => {
                let _ = fs::create_dir_all(&base);
                base.join("clipboard.db")
            }
        };
        let images_dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(&base)
            .join("images");
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = fs::create_dir_all(parent);
        }
        let conn = Connection::open(&path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS clips (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                content TEXT NOT NULL,
                preview TEXT NOT NULL,
                timestamp REAL NOT NULL,
                pinned INTEGER DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_clips_ts ON clips(timestamp DESC);",
        )?;
        Ok(Self { conn, images_dir })
    }

    pub fn add_clip(&self, content: &str, kind: &str, max_items: usize) -> rusqlite::Result<Option<Clip>> {
        let content = if kind == "text" { content.trim() } else { content };
        if content.is_empty() {
            return Ok(None);
        }
        let preview: String = if kind == "text" {
            content.replace('\n', " ").chars().take(120).collect()
        } else {
            content.to_string()
        };
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();

        self.conn.execute(
            "DELETE FROM clips WHERE kind = ?1 AND content = ?2 AND pinned = 0",
            params![kind, content],
        )?;
        self.conn.execute(
            "INSERT INTO clips (kind, content, preview, timestamp, pinned) VALUES (?1, ?2, ?3, ?4, 0)",
            params![kind, content, preview, ts],
        )?;
        let id = self.conn.last_insert_rowid();

        self.conn.execute(
            "DELETE FROM clips WHERE pinned = 0 AND id NOT IN (
                SELECT id FROM clips WHERE pinned = 0 ORDER BY timestamp DESC LIMIT ?1
            )",
            params![max_items as i64],
        )?;

        Ok(Some(Clip {
            id,
            kind: kind.to_string(),
            content: content.to_string(),
            preview,
            timestamp: ts,
            pinned: false,
        }))
    }

    pub fn add_image_clip(&self, image_bytes: &[u8], max_items: usize) -> rusqlite::Result<Option<Clip>> {
        if image_bytes.is_empty() {
            return Ok(None);
        }
        let _ = fs::create_dir_all(&self.images_dir);
        let hash = content_hash(image_bytes);
        let file_path = self.images_dir.join(format!("clip_{hash:016x}.png"));
        if !file_path.exists() {
            let _ = fs::write(&file_path, image_bytes);
        }
        let path_str = file_path.to_string_lossy().to_string();
        let preview = match parse_png_dimensions(image_bytes) {
            Some((w, h)) => format!("Image ({w}×{h})"),
            None => "Image (PNG)".to_string(),
        };
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();

        self.conn.execute(
            "DELETE FROM clips WHERE kind = 'image' AND content = ?1 AND pinned = 0",
            params![path_str],
        )?;
        self.conn.execute(
            "INSERT INTO clips (kind, content, preview, timestamp, pinned) VALUES ('image', ?1, ?2, ?3, 0)",
            params![path_str, preview, ts],
        )?;
        let id = self.conn.last_insert_rowid();
        self.conn.execute(
            "DELETE FROM clips WHERE pinned = 0 AND id NOT IN (
                SELECT id FROM clips WHERE pinned = 0 ORDER BY timestamp DESC LIMIT ?1
            )",
            params![max_items as i64],
        )?;
        Ok(Some(Clip {
            id,
            kind: "image".to_string(),
            content: path_str,
            preview,
            timestamp: ts,
            pinned: false,
        }))
    }

    pub fn list_clips(&self, query: &str, limit: usize) -> rusqlite::Result<Vec<Clip>> {
        let q = format!("%{}%", query.trim());
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, content, preview, timestamp, pinned
             FROM clips
             WHERE (?1 = '%%' OR content LIKE ?1)
             ORDER BY pinned DESC, timestamp DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![q, limit as i64], |r| {
            Ok(Clip {
                id: r.get(0)?,
                kind: r.get(1)?,
                content: r.get(2)?,
                preview: r.get(3)?,
                timestamp: r.get(4)?,
                pinned: r.get::<_, i64>(5)? != 0,
            })
        })?;
        rows.collect()
    }

    pub fn toggle_pin(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE clips SET pinned = CASE WHEN pinned = 0 THEN 1 ELSE 0 END WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM clips WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_unpinned(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM clips WHERE pinned = 0", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_tracking_params() {
        assert_eq!(
            clean_url("https://example.com/p?id=1&utm_source=x&fbclid=abc#top"),
            "https://example.com/p?id=1#top"
        );
        assert_eq!(clean_url("https://example.com/?utm_campaign=z&gclid=1"), "https://example.com/");
        assert_eq!(clean_url("not a url"), "not a url");
    }

    #[test]
    fn detects_password_manager_hints() {
        assert!(is_sensitive_clipboard(&["text/plain".into(), "x-kde-passwordManagerHint".into()]));
        assert!(is_sensitive_clipboard(&["application/x-keepassxc-metadata".into()]));
        assert!(!is_sensitive_clipboard(&["text/plain".into(), "text/html".into()]));
    }

    #[test]
    fn sqlite_crud_and_pin() {
        let db = ClipboardStorage::open(Some(Path::new(":memory:"))).unwrap();
        let c1 = db.add_clip("first", "text", 10).unwrap().unwrap();
        let _c2 = db.add_clip("second", "text", 10).unwrap().unwrap();
        db.toggle_pin(c1.id).unwrap();
        let items = db.list_clips("", 10).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].content, "first");
        assert!(items[0].pinned);
        db.clear_unpinned().unwrap();
        assert_eq!(db.list_clips("", 10).unwrap().len(), 1);
    }
}
