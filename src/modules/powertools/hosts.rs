//! Safe visual editor and parser for `/etc/hosts`.

use std::fs;
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use regex::Regex;

use crate::config::data_dir;

pub const HOSTS_PATH: &str = "/etc/hosts";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEntry {
    pub ip: String,
    pub hosts: Vec<String>,
    pub comment: String,
    pub enabled: bool,
}

pub fn backup_path() -> PathBuf {
    data_dir().join("hosts.bak")
}

pub fn validate_host_entry(ip: &str, hosts: &[String]) -> Option<String> {
    if ip.trim().parse::<IpAddr>().is_err() {
        return Some(format!("Invalid IP address: '{ip}'"));
    }
    let clean: Vec<&str> = hosts.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if clean.is_empty() {
        return Some("At least one hostname is required.".into());
    }
    let re = Regex::new(r"^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?$").unwrap();
    for h in clean {
        if !re.is_match(h) {
            return Some(format!("Invalid hostname: '{h}'"));
        }
    }
    None
}

fn try_parse_mapping(body: &str) -> Option<(String, Vec<String>, String)> {
    let (main, comment) = match body.split_once('#') {
        Some((m, c)) => (m, c.trim().to_string()),
        None => (body, String::new()),
    };
    let tokens: Vec<String> = main.split_whitespace().map(String::from).collect();
    if tokens.len() < 2 {
        return None;
    }
    if validate_host_entry(&tokens[0], &tokens[1..]).is_some() {
        return None;
    }
    Some((tokens[0].clone(), tokens[1..].to_vec(), comment))
}

pub fn parse_hosts(text: &str) -> (Vec<HostEntry>, Vec<String>) {
    let mut entries = Vec::new();
    let mut preserved = Vec::new();

    for raw in text.lines() {
        let stripped = raw.trim();
        if stripped.is_empty() {
            continue;
        }
        if let Some(rest) = stripped.strip_prefix('#') {
            if let Some((ip, hosts, comment)) = try_parse_mapping(rest.trim()) {
                entries.push(HostEntry {
                    ip,
                    hosts,
                    comment,
                    enabled: false,
                });
            } else {
                preserved.push(raw.to_string());
            }
            continue;
        }
        if let Some((ip, hosts, comment)) = try_parse_mapping(stripped) {
            entries.push(HostEntry {
                ip,
                hosts,
                comment,
                enabled: true,
            });
        } else {
            preserved.push(raw.to_string());
        }
    }
    (entries, preserved)
}

pub fn render_hosts(entries: &[HostEntry], preserved: &[String]) -> String {
    let mut lines = preserved.to_vec();
    if lines.last().map(|l| !l.trim().is_empty()).unwrap_or(false) {
        lines.push(String::new());
    }
    for e in entries {
        if validate_host_entry(&e.ip, &e.hosts).is_some() {
            continue;
        }
        let prefix = if e.enabled { "" } else { "# " };
        let comment = if e.comment.is_empty() {
            String::new()
        } else {
            format!("  # {}", e.comment)
        };
        lines.push(format!("{prefix}{}\t{}{comment}", e.ip, e.hosts.join(" ")));
    }
    format!("{}\n", lines.join("\n"))
}

pub fn load_hosts(path: Option<&Path>) -> (Vec<HostEntry>, Vec<String>) {
    let p = path.unwrap_or_else(|| Path::new(HOSTS_PATH));
    let Ok(text) = fs::read_to_string(p) else {
        return (Vec::new(), Vec::new());
    };
    parse_hosts(&text)
}

pub fn save_hosts(entries: &[HostEntry], preserved: &[String], path: Option<&Path>) -> Result<String, String> {
    for e in entries {
        if let Some(err) = validate_host_entry(&e.ip, &e.hosts) {
            return Err(err);
        }
    }
    let p = path.unwrap_or_else(|| Path::new(HOSTS_PATH));
    let rendered = render_hosts(entries, preserved);
    if p.is_file() {
        let bak = backup_path();
        if let Some(parent) = bak.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(existing) = fs::read_to_string(p) {
            let _ = fs::write(bak, existing);
        }
    }
    match fs::write(p, &rendered) {
        Ok(()) => Ok(format!("Saved {} entry/entries to {}.", entries.len(), p.display())),
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
            let mut child = Command::new("pkexec")
                .args(["tee", &p.to_string_lossy()])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|_| format!("Permission denied writing {} (pkexec not found).", p.display()))?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(rendered.as_bytes());
            }
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(format!("Saved {} entry/entries to {}.", entries.len(), p.display()))
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        }
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_renders_hosts() {
        let sample = "\
# Header comment
127.0.0.1 localhost
# 10.0.0.5 api.local # disabled entry
";
        let (entries, preserved) = parse_hosts(sample);
        assert_eq!(preserved, vec!["# Header comment"]);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].enabled);
        assert!(!entries[1].enabled);
        assert_eq!(entries[1].comment, "disabled entry");
        let rendered = render_hosts(&entries, &preserved);
        assert!(rendered.contains("127.0.0.1\tlocalhost"));
        assert!(rendered.contains("# 10.0.0.5\tapi.local  # disabled entry"));
    }
}
