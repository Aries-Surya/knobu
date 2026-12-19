//! SQLite notification history store for Knobu's Notification Center.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::config::data_dir;

pub const MAX_NOTIFICATIONS: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct NotificationRecord {
    pub id: i64,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub icon: String,
    pub timestamp: f64,
}

pub struct NotificationHistory {
    conn: Connection,
}

impl NotificationHistory {
    pub fn open(db_path: Option<&Path>) -> rusqlite::Result<Self> {
        let path: PathBuf = match db_path {
            Some(p) => p.to_path_buf(),
            None => {
                let d = data_dir();
                let _ = fs::create_dir_all(&d);
                d.join("notifications.db")
            }
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS notifications (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                app_name TEXT NOT NULL,
                summary TEXT NOT NULL,
                body TEXT NOT NULL,
                icon TEXT NOT NULL,
                timestamp REAL NOT NULL
            );",
        )?;
        Ok(Self { conn })
    }

    pub fn add(
        &self,
        app_name: &str,
        summary: &str,
        body: &str,
        icon: &str,
        ts: Option<f64>,
    ) -> rusqlite::Result<NotificationRecord> {
        let now = ts.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64()
        });
        self.conn.execute(
            "INSERT INTO notifications (app_name, summary, body, icon, timestamp) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![app_name, summary, body, icon, now],
        )?;
        let id = self.conn.last_insert_rowid();
        self.conn.execute(
            "DELETE FROM notifications WHERE id NOT IN (SELECT id FROM notifications ORDER BY id DESC LIMIT ?1)",
            params![MAX_NOTIFICATIONS as i64],
        )?;
        Ok(NotificationRecord {
            id,
            app_name: app_name.to_string(),
            summary: summary.to_string(),
            body: body.to_string(),
            icon: icon.to_string(),
            timestamp: now,
        })
    }

    pub fn list_recent(&self, limit: usize) -> rusqlite::Result<Vec<NotificationRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, app_name, summary, body, icon, timestamp FROM notifications ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(NotificationRecord {
                id: r.get(0)?,
                app_name: r.get(1)?,
                summary: r.get(2)?,
                body: r.get(3)?,
                icon: r.get(4)?,
                timestamp: r.get(5)?,
            })
        })?;
        rows.collect()
    }

    pub fn count(&self) -> rusqlite::Result<i64> {
        self.conn
            .query_row("SELECT COUNT(*) FROM notifications", [], |r| r.get(0))
    }

    pub fn clear(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM notifications", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_lists_and_clears_notifications() {
        let hist = NotificationHistory::open(Some(Path::new(":memory:"))).unwrap();
        hist.add("Slack", "Ping", "Hello", "slack", Some(100.0)).unwrap();
        hist.add("Mail", "New", "Body", "mail", Some(200.0)).unwrap();
        assert_eq!(hist.count().unwrap(), 2);
        let recent = hist.list_recent(10).unwrap();
        assert_eq!(recent[0].app_name, "Mail");
        hist.clear().unwrap();
        assert_eq!(hist.count().unwrap(), 0);
    }
}
