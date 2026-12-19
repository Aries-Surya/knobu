//! GitHub Gist Cloud Backup & Sync config and bundle builder.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{config, VERSION};

pub const BACKUP_FILENAME: &str = "knobu-config-backup.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CloudSyncConfig {
    #[serde(default)]
    pub github_token: String,
    #[serde(default)]
    pub github_user: String,
    #[serde(default)]
    pub gist_id: String,
    #[serde(default)]
    pub auto_sync_on_change: bool,
    #[serde(default)]
    pub sync_interval_minutes: u64,
    #[serde(default)]
    pub last_sync_at: f64,
}

pub fn sync_config_path() -> PathBuf {
    config::config_path()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("cloud_sync.json")
}

pub fn load_sync_config(path: Option<&Path>) -> CloudSyncConfig {
    let owned;
    let p = match path {
        Some(p) => p,
        None => {
            owned = sync_config_path();
            &owned
        }
    };
    fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save_sync_config(cfg: &CloudSyncConfig, path: Option<&Path>) -> std::io::Result<()> {
    let owned;
    let p = match path {
        Some(p) => p,
        None => {
            owned = sync_config_path();
            &owned
        }
    };
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = p.with_extension("tmp");
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(&tmp, format!("{json}\n"))?;
    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    fs::rename(&tmp, p)
}

pub fn build_backup_bundle(cfg_dir: Option<&Path>) -> Value {
    let owned;
    let base = match cfg_dir {
        Some(p) => p,
        None => {
            owned = config::config_path().parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
            &owned
        }
    };
    let exported_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    let cfg_data = config::load(Some(&base.join("config.toml")));
    let mut bundle = json!({
        "schema": "knobu-backup-v1",
        "version": VERSION,
        "exported_at": exported_at,
        "config": cfg_data,
    });
    for (key, fname) in [("automations", "automations.json"), ("workspaces", "workspaces.json")] {
        if let Ok(text) = fs::read_to_string(base.join(fname)) {
            if let Ok(val) = serde_json::from_str::<Value>(&text) {
                bundle[key] = val;
            }
        }
    }
    bundle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_sync_config_with_0600_mode() {
        let dir = std::env::temp_dir().join(format!("knobu-sync-{}", std::process::id()));
        let p = dir.join("cloud_sync.json");
        let cfg = CloudSyncConfig {
            github_user: "octocat".into(),
            gist_id: "abc123".into(),
            auto_sync_on_change: true,
            sync_interval_minutes: 30,
            ..Default::default()
        };
        save_sync_config(&cfg, Some(&p)).unwrap();
        let mode = fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(load_sync_config(Some(&p)), cfg);
        let _ = fs::remove_dir_all(dir);
    }
}
