//! Local cron daemon status and user crontab list/add/toggle/remove helpers.

use std::io::Write;
use std::process::{Command, Stdio};

use regex::Regex;

const SPECIAL_SCHEDULES: &[&str] = &[
    "@reboot",
    "@yearly",
    "@annually",
    "@monthly",
    "@weekly",
    "@daily",
    "@midnight",
    "@hourly",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronJob {
    pub schedule: String,
    pub command: String,
    pub comment: String,
    pub enabled: bool,
    pub raw_line: String,
}

pub fn is_valid_schedule(schedule: &str) -> bool {
    let s = schedule.trim();
    if SPECIAL_SCHEDULES.contains(&s.to_lowercase().as_str()) {
        return true;
    }
    s.split_whitespace().count() == 5
}

pub fn cron_service_status() -> (bool, String) {
    for unit in ["cron", "crond"] {
        if let Ok(out) = Command::new("systemctl").args(["is-active", unit]).output() {
            if String::from_utf8_lossy(&out.stdout).trim() == "active" {
                return (true, format!("{unit}.service active"));
            }
        }
    }
    if let Ok(out) = Command::new("pgrep").args(["-x", "cron"]).output() {
        if out.status.success() {
            return (true, "cron process running".into());
        }
    }
    (false, "cron service inactive".into())
}

pub fn parse_crontab(text: &str) -> Vec<CronJob> {
    let line_re = Regex::new(r"^(@\w+|\S+\s+\S+\s+\S+\s+\S+\s+\S+)\s+(.+)$").unwrap();
    let mut jobs = Vec::new();
    let mut pending_comment = String::new();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            pending_comment.clear();
            continue;
        }
        if let Some(rest) = line.strip_prefix("#DISABLED# ") {
            if let Some(cap) = line_re.captures(rest.trim()) {
                jobs.push(CronJob {
                    schedule: cap[1].to_string(),
                    command: cap[2].trim().to_string(),
                    comment: std::mem::take(&mut pending_comment),
                    enabled: false,
                    raw_line: raw.to_string(),
                });
                continue;
            }
        }
        if line.starts_with('#') {
            pending_comment = line.trim_start_matches(['#', ' ']).trim().to_string();
            continue;
        }
        if line.contains('=') && !line.starts_with('@') && !line_re.is_match(line) {
            pending_comment.clear();
            continue;
        }
        if let Some(cap) = line_re.captures(line) {
            jobs.push(CronJob {
                schedule: cap[1].to_string(),
                command: cap[2].trim().to_string(),
                comment: std::mem::take(&mut pending_comment),
                enabled: true,
                raw_line: raw.to_string(),
            });
        }
    }
    jobs
}

pub fn read_raw_crontab() -> String {
    Command::new("crontab")
        .arg("-l")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
}

pub fn write_raw_crontab(text: &str) -> Result<String, String> {
    let content = if text.trim().is_empty() {
        String::new()
    } else {
        format!("{}\n", text.trim_end_matches('\n'))
    };
    let mut child = Command::new("crontab")
        .arg("-")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "crontab command not found".to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(content.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok("Crontab updated".into())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "Failed to update crontab".into()
        } else {
            err
        })
    }
}

pub fn list_cron_jobs() -> Vec<CronJob> {
    parse_crontab(&read_raw_crontab())
}

pub fn add_cron_job(schedule: &str, command: &str, comment: &str) -> Result<String, String> {
    let sched = schedule.trim();
    let cmd = command.trim();
    if !is_valid_schedule(sched) {
        return Err("Invalid schedule (use 5 fields like '0 12 * * *' or '@daily')".into());
    }
    if cmd.is_empty() {
        return Err("Command cannot be empty".into());
    }
    let raw = read_raw_crontab();
    let mut lines: Vec<String> = raw.trim_end_matches('\n').lines().map(String::from).collect();
    if !comment.trim().is_empty() {
        lines.push(format!("# {}", comment.trim()));
    }
    lines.push(format!("{sched} {cmd}"));
    write_raw_crontab(&lines.join("\n"))
}

pub fn toggle_cron_job(index: usize) -> Result<String, String> {
    let raw = read_raw_crontab();
    let jobs = parse_crontab(&raw);
    let target = jobs.get(index).ok_or_else(|| "Cron job not found".to_string())?;
    let mut lines: Vec<String> = raw.lines().map(String::from).collect();
    for ln in &mut lines {
        if *ln == target.raw_line {
            if target.enabled {
                *ln = format!("#DISABLED# {}", ln.trim());
            } else if let Some(rest) = ln.trim().strip_prefix("#DISABLED# ") {
                *ln = rest.trim().to_string();
            }
            return write_raw_crontab(&lines.join("\n"));
        }
    }
    Err("Matching crontab line not found".into())
}

pub fn remove_cron_job(index: usize) -> Result<String, String> {
    let raw = read_raw_crontab();
    let jobs = parse_crontab(&raw);
    let target = jobs.get(index).ok_or_else(|| "Cron job not found".to_string())?;
    let mut lines: Vec<String> = raw.lines().map(String::from).collect();
    if let Some(pos) = lines.iter().position(|ln| *ln == target.raw_line) {
        lines.remove(pos);
        return write_raw_crontab(&lines.join("\n"));
    }
    Err("Matching crontab line not found".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_parses_crontab() {
        assert!(is_valid_schedule("@daily"));
        assert!(is_valid_schedule("0 12 * * *"));
        assert!(!is_valid_schedule("0 12 *"));

        let sample = "\
SHELL=/bin/bash
# Daily backup
0 2 * * * /usr/local/bin/backup.sh
#DISABLED# @hourly echo hi
";
        let jobs = parse_crontab(sample);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].comment, "Daily backup");
        assert!(jobs[0].enabled);
        assert!(!jobs[1].enabled);
        assert_eq!(jobs[1].schedule, "@hourly");
    }
}
