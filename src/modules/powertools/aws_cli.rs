//! AWS CLI configuration reader & active profile switcher (never exposes secrets).

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::home_dir;
use crate::modules::powertools::envvars::{load_profiles, save_profiles, EnvEntry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwsProfile {
    pub name: String,
    pub region: String,
    pub output: String,
    pub has_sso: bool,
    pub role_arn: String,
    pub has_keys: bool,
}

fn parse_ini(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current = line[1..line.len() - 1].trim().to_string();
            sections.entry(current.clone()).or_default();
        } else if let Some((k, v)) = line.split_once('=') {
            if !current.is_empty() {
                sections
                    .entry(current.clone())
                    .or_default()
                    .insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    sections
}

pub fn parse_aws_files(config_text: &str, creds_text: &str) -> Vec<AwsProfile> {
    let cfg = parse_ini(config_text);
    let creds = parse_ini(creds_text);
    let mut names = Vec::new();
    let mut seen = HashSet::new();

    for sec in cfg.keys() {
        if sec.starts_with("sso-session ") {
            continue;
        }
        let name = sec.strip_prefix("profile ").unwrap_or(sec).trim();
        if !name.is_empty() && seen.insert(name.to_string()) {
            names.push(name.to_string());
        }
    }
    for sec in creds.keys() {
        let name = sec.trim();
        if !name.is_empty() && seen.insert(name.to_string()) {
            names.push(name.to_string());
        }
    }

    names
        .into_iter()
        .map(|name| {
            let cfg_sec = if name == "default" {
                "default".to_string()
            } else {
                format!("profile {name}")
            };
            let sec_data = cfg.get(&cfg_sec).or_else(|| cfg.get(&name));
            let cred_data = creds.get(&name);
            let get = |m: Option<&BTreeMap<String, String>>, k: &str| {
                m.and_then(|s| s.get(k)).cloned().unwrap_or_default()
            };
            AwsProfile {
                region: get(sec_data, "region"),
                output: get(sec_data, "output"),
                has_sso: !get(sec_data, "sso_start_url").is_empty()
                    || !get(sec_data, "sso_session").is_empty(),
                role_arn: get(sec_data, "role_arn"),
                has_keys: !get(cred_data, "aws_access_key_id").is_empty(),
                name,
            }
        })
        .collect()
}

pub fn aws_dir() -> PathBuf {
    home_dir().join(".aws")
}

pub fn load_aws_profiles(dir: Option<&Path>) -> Vec<AwsProfile> {
    let base = dir.map(Path::to_path_buf).unwrap_or_else(aws_dir);
    let cfg_txt = fs::read_to_string(base.join("config")).unwrap_or_default();
    let creds_txt = fs::read_to_string(base.join("credentials")).unwrap_or_default();
    parse_aws_files(&cfg_txt, &creds_txt)
}

pub fn get_active_aws_profile() -> String {
    if let Ok(out) = Command::new("systemctl")
        .args(["--user", "show-environment"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for key in ["AWS_PROFILE", "AWS_DEFAULT_PROFILE"] {
                for line in text.lines() {
                    if let Some((k, v)) = line.split_once('=') {
                        if k == key && !v.is_empty() {
                            return v.to_string();
                        }
                    }
                }
            }
        }
    }
    let (active_prof, profs) = load_profiles();
    if let Some(entries) = profs.get(&active_prof) {
        for item in entries {
            if item.enabled
                && (item.key == "AWS_PROFILE" || item.key == "AWS_DEFAULT_PROFILE")
                && !item.value.is_empty()
            {
                return item.value.clone();
            }
        }
    }
    env::var("AWS_PROFILE")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| env::var("AWS_DEFAULT_PROFILE").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "default".into())
}

pub fn set_active_aws_profile(profile: &str, region: &str) -> Result<String, String> {
    let (active_name, mut profs) = load_profiles();
    let entries = profs.entry(active_name.clone()).or_default();

    let upsert = |entries: &mut Vec<EnvEntry>, key: &str, val: &str| {
        if let Some(item) = entries.iter_mut().find(|e| e.key == key) {
            item.value = val.to_string();
            item.enabled = true;
        } else {
            entries.push(EnvEntry {
                key: key.to_string(),
                value: val.to_string(),
                enabled: true,
            });
        }
    };
    upsert(entries, "AWS_PROFILE", profile);
    if !region.is_empty() {
        upsert(entries, "AWS_DEFAULT_REGION", region);
    }
    save_profiles(&active_name, &profs, true)?;
    Ok(format!("Switched active AWS profile to '{profile}'."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_aws_profiles_without_leaking_secrets() {
        let cfg = "\
[default]
region = us-east-1
output = json

[profile dev]
region = ap-south-1
sso_start_url = https://example.awsapps.com/start

[sso-session corp]
sso_region = us-east-1
";
        let creds = "\
[default]
aws_access_key_id = AKIAEXAMPLE
aws_secret_access_key = SUPERSECRET
";
        let profiles = parse_aws_files(cfg, creds);
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].name, "default");
        assert!(profiles[0].has_keys);
        assert_eq!(profiles[1].name, "dev");
        assert!(profiles[1].has_sso);
        assert_eq!(profiles[1].region, "ap-south-1");
    }
}
