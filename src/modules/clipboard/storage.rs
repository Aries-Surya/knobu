//! Clipboard SQLite storage and URL tracking-parameter cleaner.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::config::data_dir;

const TRACKING_PARAMS: &[&str] = &[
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

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub id: i64,
    pub kind: String,
    pub content: String,
    pub preview: String,
    pub timestamp: f64,
    pub pinned: bool,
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

pub struct ClipboardStorage {
    conn: Connection,
}

impl ClipboardStorage {
    pub fn open(db_path: Option<&Path>) -> rusqlite::Result<Self> {
        let path: PathBuf = match db_path {
            Some(p) => p.to_path_buf(),
            None => {
                let d = data_dir();
                let _ = fs::create_dir_all(&d);
                d.join("clipboard.db")
            }
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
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
        Ok(Self { conn })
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
        assert_eq!(clean_url("not a url"), "not a url");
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
