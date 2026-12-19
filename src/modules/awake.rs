//! Awake daemon module: keeps the system awake via `systemd-inhibit`.

use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use toml::{Table, Value as TomlValue};

use crate::config;
use crate::daemon::KnobuModule;

pub const REASON: &str = "Knobu Awake is keeping this computer awake";

pub fn defaults() -> Table {
    let mut t = Table::new();
    t.insert("enabled".into(), TomlValue::Boolean(false));
    t.insert("bypass".into(), TomlValue::Boolean(false));
    t.insert("mode".into(), TomlValue::String("indefinite".into()));
    t.insert("minutes".into(), TomlValue::Integer(60));
    t.insert("until".into(), TomlValue::Float(0.0));
    t.insert("keep_screen_on".into(), TomlValue::Boolean(true));
    t
}

pub struct AwakeModule {
    timed: bool,
    until: f64,
}

impl AwakeModule {
    pub fn from_settings(settings: &Table) -> Self {
        Self {
            timed: config::get_str(settings, "mode", "indefinite") == "timed",
            until: config::get_f64(settings, "until", 0.0),
        }
    }
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

impl KnobuModule for AwakeModule {
    fn id(&self) -> &'static str {
        "awake"
    }

    fn run(&self, stop: Arc<AtomicBool>) {
        if self.timed && now_secs() >= self.until {
            return;
        }
        let mut child: Option<Child> = Command::new("systemd-inhibit")
            .args([
                "--what=sleep",
                "--who=Knobu",
                &format!("--why={REASON}"),
                "--mode=block",
                "sleep",
                "infinity",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();

        while !stop.load(Ordering::SeqCst) {
            if self.timed && now_secs() >= self.until {
                tracing::info!(module = "awake", "timer ended");
                break;
            }
            thread::sleep(Duration::from_millis(500));
        }

        if let Some(mut c) = child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
