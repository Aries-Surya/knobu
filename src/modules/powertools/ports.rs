//! Listening TCP/UDP port inspection via `ss` and safe process termination.

use std::collections::HashSet;
use std::process::Command;

use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortEntry {
    pub proto: String,
    pub address: String,
    pub port: u16,
    pub process: String,
    pub pid: Option<i32>,
}

fn split_addr_port(endpoint: &str) -> (&str, Option<u16>) {
    let Some(idx) = endpoint.rfind(':') else {
        return (endpoint, None);
    };
    let mut addr = &endpoint[..idx];
    if addr.starts_with('[') && addr.ends_with(']') {
        addr = &addr[1..addr.len() - 1];
    }
    let port = endpoint[idx + 1..].parse::<u16>().ok();
    (addr, port)
}

pub fn parse_ss_output(text: &str) -> Vec<PortEntry> {
    let users_re = Regex::new(r#"\("([^"]+)",pid=(\d+)"#).unwrap();
    let mut entries = Vec::new();
    let mut seen: HashSet<(String, String, u16, Option<i32>)> = HashSet::new();

    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 5 || parts[0].eq_ignore_ascii_case("netid") {
            continue;
        }
        let proto = parts[0].to_lowercase();
        let (addr, Some(port)) = split_addr_port(parts[4]) else {
            continue;
        };
        let proc_col = if parts.len() > 6 {
            parts[6..].join(" ")
        } else {
            String::new()
        };
        let mut matched = false;
        for cap in users_re.captures_iter(&proc_col) {
            matched = true;
            let name = cap[1].to_string();
            let pid = cap[2].parse::<i32>().ok();
            let key = (proto.clone(), addr.to_string(), port, pid);
            if seen.insert(key) {
                entries.push(PortEntry {
                    proto: proto.clone(),
                    address: addr.to_string(),
                    port,
                    process: name,
                    pid,
                });
            }
        }
        if !matched {
            let key = (proto.clone(), addr.to_string(), port, None);
            if seen.insert(key) {
                entries.push(PortEntry {
                    proto,
                    address: addr.to_string(),
                    port,
                    process: "system".to_string(),
                    pid: None,
                });
            }
        }
    }

    entries.sort_by(|a, b| {
        a.port
            .cmp(&b.port)
            .then_with(|| a.proto.cmp(&b.proto))
            .then_with(|| a.process.cmp(&b.process))
    });
    entries
}

pub fn list_listening_ports() -> Vec<PortEntry> {
    let Ok(out) = Command::new("ss").arg("-tulpnH").output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_ss_output(&String::from_utf8_lossy(&out.stdout))
}

pub fn kill_process(pid: i32, force: bool) -> Result<String, String> {
    if pid <= 1 {
        return Err("Refusing to terminate system PID.".into());
    }
    let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
    let sig_name = if force { "SIGKILL" } else { "SIGTERM" };
    let rc = unsafe { libc::kill(pid, sig) };
    if rc == 0 {
        return Ok(format!("Sent {sig_name} to PID {pid}."));
    }
    let err = std::io::Error::last_os_error();
    match err.raw_os_error() {
        Some(libc::ESRCH) => Ok(format!("PID {pid} has already exited.")),
        Some(libc::EPERM) => {
            let out = Command::new("pkexec")
                .args(["kill", &format!("-{sig}"), &pid.to_string()])
                .output()
                .map_err(|_| format!("Permission denied terminating PID {pid}."))?;
            if out.status.success() {
                Ok(format!("Terminated PID {pid} as administrator."))
            } else {
                let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
                Err(if msg.is_empty() {
                    format!("Failed to terminate PID {pid}.")
                } else {
                    msg
                })
            }
        }
        _ => Err(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ss_lines() {
        let sample = "\
tcp LISTEN 0 4096 127.0.0.1:8080 0.0.0.0:* users:((\"python3\",pid=1234,fd=3))
tcp LISTEN 0 128 [::]:22 [::]:*
udp UNCONN 0 0 0.0.0.0:5353 0.0.0.0:* users:((\"avahi-daemon\",pid=567,fd=12))
";
        let ports = parse_ss_output(sample);
        assert_eq!(ports.len(), 3);
        assert_eq!(ports[0].port, 22);
        assert_eq!(ports[0].process, "system");
        assert_eq!(ports[1].port, 5353);
        assert_eq!(ports[1].pid, Some(567));
        assert_eq!(ports[2].port, 8080);
        assert_eq!(ports[2].process, "python3");
    }

    #[test]
    fn refuses_system_pid() {
        assert!(kill_process(1, false).is_err());
        assert!(kill_process(0, false).is_err());
    }
}
