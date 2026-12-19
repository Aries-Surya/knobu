//! Desktop Customization, Appearance & System Preferences backend (Milestone 14).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::home_dir;

pub const IFACE_SCHEMA: &str = "org.gnome.desktop.interface";
pub const BG_SCHEMA: &str = "org.gnome.desktop.background";
pub const SOUND_SCHEMA: &str = "org.gnome.desktop.sound";
pub const NOTIF_SCHEMA: &str = "org.gnome.desktop.notifications";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupApp {
    pub desktop_id: String,
    pub name: String,
    pub exec_cmd: String,
    pub comment: String,
    pub icon: String,
    pub enabled: bool,
    pub is_user: bool,
    pub path: PathBuf,
}

pub fn gsettings_get(schema: &str, key: &str, default: &str) -> String {
    Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .trim_matches(['\'', '"'])
                .to_string()
        })
        .unwrap_or_else(|| default.to_string())
}

pub fn gsettings_set(schema: &str, key: &str, value: &str) -> Result<String, String> {
    let out = Command::new("gsettings")
        .args(["set", schema, key, value])
        .output()
        .map_err(|_| "gsettings not installed".to_string())?;
    if out.status.success() {
        Ok(format!("Set {key} = {value}"))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn parse_desktop_entry(text: &str) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    let mut in_entry = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if in_entry {
            if let Some((k, v)) = line.split_once('=') {
                fields
                    .entry(k.trim().to_string())
                    .or_insert_with(|| v.trim().to_string());
            }
        }
    }
    fields
}

pub fn list_startup_apps(user_dir: Option<&Path>, system_dirs: Option<&[PathBuf]>) -> Vec<StartupApp> {
    let owned_user = home_dir().join(".config").join("autostart");
    let u_dir = user_dir.unwrap_or(&owned_user);
    let default_sys = [PathBuf::from("/etc/xdg/autostart")];
    let s_dirs: &[PathBuf] = system_dirs.unwrap_or(&default_sys);

    let mut by_id: BTreeMap<String, StartupApp> = BTreeMap::new();
    for (dir, is_user) in s_dirs
        .iter()
        .map(|p| (p.as_path(), false))
        .chain(std::iter::once((u_dir, true)))
    {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let fields = parse_desktop_entry(&text);
            let desktop_id = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let hidden = fields.get("Hidden").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false);
            let gnome_enabled = fields
                .get("X-GNOME-Autostart-enabled")
                .map(|v| !v.eq_ignore_ascii_case("false"))
                .unwrap_or(true);
            by_id.insert(
                desktop_id.clone(),
                StartupApp {
                    name: fields.get("Name").cloned().unwrap_or_else(|| desktop_id.clone()),
                    exec_cmd: fields.get("Exec").cloned().unwrap_or_default(),
                    comment: fields.get("Comment").cloned().unwrap_or_default(),
                    icon: fields
                        .get("Icon")
                        .cloned()
                        .unwrap_or_else(|| "application-x-executable-symbolic".into()),
                    enabled: !hidden && gnome_enabled,
                    is_user,
                    path,
                    desktop_id,
                },
            );
        }
    }
    let mut list: Vec<StartupApp> = by_id.into_values().collect();
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_entry_ignoring_other_sections() {
        let sample = "\
[Desktop Entry]
Name=Knobu
Exec=/usr/bin/knobu daemon
Hidden=false

[Desktop Action Quit]
Name=Quit
";
        let fields = parse_desktop_entry(sample);
        assert_eq!(fields.get("Name").map(String::as_str), Some("Knobu"));
        assert_eq!(fields.get("Exec").map(String::as_str), Some("/usr/bin/knobu daemon"));
    }
}
