//! Rule-Based Automation Engine (Milestone 11 & 13).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::config;
use crate::modules::powertools::{aws_cli, devops, theme, workspaces};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationAction {
    #[serde(rename = "type")]
    pub action_type: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationRule {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub trigger_type: String,
    #[serde(default)]
    pub trigger_value: String,
    #[serde(default = "default_always")]
    pub condition_type: String,
    #[serde(default)]
    pub condition_value: String,
    #[serde(default)]
    pub actions: Vec<AutomationAction>,
}

fn default_true() -> bool {
    true
}

fn default_always() -> String {
    "always".to_string()
}

pub fn rules_path() -> PathBuf {
    config::config_path()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("automations.json")
}

pub fn load_rules(path: Option<&Path>) -> Vec<AutomationRule> {
    let owned;
    let p = match path {
        Some(p) => p,
        None => {
            owned = rules_path();
            &owned
        }
    };
    let Ok(text) = fs::read_to_string(p) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<AutomationRule>>(&text).unwrap_or_default()
}

pub fn run_rule_now(rule: &AutomationRule) -> Result<String, String> {
    let mut results = Vec::new();
    for action in &rule.actions {
        let res = match action.action_type.as_str() {
            "notify" => {
                let _ = Command::new("notify-send")
                    .args(["Knobu Automation", &action.value])
                    .output();
                Ok(format!("notified: {}", action.value))
            }
            "set_theme" => theme::set_theme(&action.value),
            "switch_aws" => aws_cli::set_active_aws_profile(&action.value, ""),
            "switch_kube" => devops::switch_kube_context(&action.value),
            "launch_workspace" => workspaces::launch_workspace(&action.value, None),
            "run_command" => {
                let out = Command::new("sh").args(["-c", &action.value]).output();
                match out {
                    Ok(o) if o.status.success() => Ok(format!("ran `{}`", action.value)),
                    Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
                    Err(e) => Err(e.to_string()),
                }
            }
            other => Ok(format!("skipped unsupported action '{other}'")),
        };
        results.push(res?);
    }
    Ok(format!("Executed '{}': {}", rule.name, results.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_automation_rule() {
        let json = r#"[{
            "id": "low_bat",
            "name": "Low Battery Saver",
            "enabled": true,
            "trigger_type": "battery_below",
            "trigger_value": "20",
            "actions": [{"type": "notify", "value": "Low battery!"}]
        }]"#;
        let rules: Vec<AutomationRule> = serde_json::from_str(json).unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].condition_type, "always");
        assert_eq!(rules[0].actions[0].action_type, "notify");
    }
}
