//! Workspaces Launcher: save and launch named groups of apps/commands.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::config;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceGroup {
    pub name: String,
    #[serde(default)]
    pub commands: Vec<String>,
}

pub fn workspaces_path() -> PathBuf {
    config::config_path()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("workspaces.json")
}

pub fn load_workspaces(path: Option<&Path>) -> Vec<WorkspaceGroup> {
    let owned;
    let p = match path {
        Some(p) => p,
        None => {
            owned = workspaces_path();
            &owned
        }
    };
    let Ok(text) = fs::read_to_string(p) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<WorkspaceGroup>>(&text)
        .unwrap_or_default()
        .into_iter()
        .filter(|g| !g.name.trim().is_empty())
        .collect()
}

pub fn save_workspaces(groups: &[WorkspaceGroup], path: Option<&Path>) -> std::io::Result<()> {
    let owned;
    let p = match path {
        Some(p) => p,
        None => {
            owned = workspaces_path();
            &owned
        }
    };
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(groups)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(p, format!("{json}\n"))
}

pub fn launch_workspace(name: &str, path: Option<&Path>) -> Result<String, String> {
    let groups = load_workspaces(path);
    let q = name.trim().to_lowercase();
    let target = groups
        .into_iter()
        .find(|g| g.name.to_lowercase() == q)
        .ok_or_else(|| format!("Workspace '{name}' not found"))?;
    if target.commands.is_empty() {
        return Err(format!("Workspace '{}' has no commands", target.name));
    }

    let mut launched = 0usize;
    let mut errors = Vec::new();
    for cmd in &target.commands {
        let parts: Vec<&str> = cmd.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        match Command::new(parts[0])
            .args(&parts[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => launched += 1,
            Err(err) => errors.push(format!("{cmd}: {err}")),
        }
    }

    if !errors.is_empty() && launched == 0 {
        return Err(errors.join("; "));
    }
    let mut msg = format!("Launched {launched} app(s) for '{}'", target.name);
    if !errors.is_empty() {
        msg.push_str(&format!(" ({} failed)", errors.len()));
    }
    Ok(msg)
}
