//! User environment variable manager backed by `~/.config/environment.d/90-knobu.conf`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::config::home_dir;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvEntry {
    pub key: String,
    pub value: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EnvStore {
    #[serde(default = "default_profile")]
    active: String,
    #[serde(default)]
    profiles: BTreeMap<String, Vec<EnvEntry>>,
}

fn default_profile() -> String {
    "Default".to_string()
}

pub fn profiles_path() -> PathBuf {
    home_dir().join(".config").join(crate::profile_name()).join("env_profiles.json")
}

pub fn env_d_path() -> PathBuf {
    home_dir().join(".config").join("environment.d").join("90-knobu.conf")
}

pub fn load_profiles() -> (String, BTreeMap<String, Vec<EnvEntry>>) {
    if let Ok(text) = fs::read_to_string(profiles_path()) {
        if let Ok(store) = serde_json::from_str::<EnvStore>(&text) {
            return (store.active, store.profiles);
        }
    }
    let mut profiles = BTreeMap::new();
    profiles.insert(default_profile(), Vec::new());
    (default_profile(), profiles)
}

pub fn save_profiles(
    active: &str,
    profiles: &BTreeMap<String, Vec<EnvEntry>>,
    apply_live: bool,
) -> Result<String, String> {
    let store = EnvStore {
        active: active.to_string(),
        profiles: profiles.clone(),
    };
    let path = profiles_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&store).map_err(|e| e.to_string())?;
    fs::write(&path, format!("{json}\n")).map_err(|e| e.to_string())?;

    let entries = profiles.get(active).cloned().unwrap_or_default();
    let conf_path = env_d_path();
    if let Some(parent) = conf_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut lines = vec!["# Managed by Knobu Environment Variables Manager".to_string()];
    for item in &entries {
        if item.enabled && !item.key.trim().is_empty() {
            lines.push(format!("{}={}", item.key.trim(), item.value));
        }
    }
    fs::write(&conf_path, format!("{}\n", lines.join("\n"))).map_err(|e| e.to_string())?;

    if apply_live {
        for item in &entries {
            if item.enabled && !item.key.trim().is_empty() {
                let pair = format!("{}={}", item.key.trim(), item.value);
                let _ = Command::new("systemctl")
                    .args(["--user", "set-environment", &pair])
                    .output();
                let _ = Command::new("dbus-update-activation-environment")
                    .args(["--systemd", &pair])
                    .output();
            }
        }
    }
    Ok(format!("Saved profile '{active}' ({} variable(s)).", entries.len()))
}
