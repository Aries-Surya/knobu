//! System Monitor & Hardware Alerts (Milestone 7): CPU, RAM, thermals, net speed, and battery.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use toml::{Table, Value as TomlValue};

use crate::config;
use crate::daemon::KnobuModule;

pub fn defaults() -> Table {
    let mut t = Table::new();
    t.insert("enabled".into(), TomlValue::Boolean(true));
    t.insert("bypass".into(), TomlValue::Boolean(false));
    t.insert("alerts_enabled".into(), TomlValue::Boolean(true));
    t.insert("cpu_alert_percent".into(), TomlValue::Float(90.0));
    t.insert("mem_alert_percent".into(), TomlValue::Float(95.0));
    t.insert("battery_alert_percent".into(), TomlValue::Integer(15));
    t.insert("poll_seconds".into(), TomlValue::Integer(10));
    t
}

pub struct SysmonModule {
    alerts_enabled: bool,
    cpu_thresh: f64,
    mem_thresh: f64,
    bat_thresh: i64,
    poll_secs: u64,
}

impl SysmonModule {
    pub fn from_settings(settings: &Table) -> Self {
        Self {
            alerts_enabled: config::get_bool(settings, "alerts_enabled", true),
            cpu_thresh: config::get_f64(settings, "cpu_alert_percent", 90.0),
            mem_thresh: config::get_f64(settings, "mem_alert_percent", 95.0),
            bat_thresh: config::get_i64(settings, "battery_alert_percent", 15),
            poll_secs: config::get_i64(settings, "poll_seconds", 10).max(3) as u64,
        }
    }
}

impl KnobuModule for SysmonModule {
    fn id(&self) -> &'static str {
        "sysmon"
    }

    fn run(&self, stop: Arc<AtomicBool>) {
        if !self.alerts_enabled {
            return;
        }
        let mut last_alert: BTreeMap<&'static str, Instant> = BTreeMap::new();
        let mut high_cpu_streak = 0u32;

        while !stop.load(Ordering::SeqCst) {
            for _ in 0..(self.poll_secs * 2) {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                thread::sleep(Duration::from_millis(500));
            }
            let m = collect_metrics(200);
            high_cpu_streak = if m.cpu_percent >= self.cpu_thresh {
                high_cpu_streak + 1
            } else {
                0
            };
            let now = Instant::now();
            for (title, body) in evaluate_health_alerts(&m, self.cpu_thresh, self.mem_thresh, self.bat_thresh) {
                if title == "High CPU Load" && high_cpu_streak < 2 {
                    continue;
                }
                let cooled = last_alert
                    .get(title)
                    .map(|prev| now.duration_since(*prev) >= Duration::from_secs(300))
                    .unwrap_or(true);
                if cooled {
                    let _ = Command::new("notify-send").args([title, &body]).output();
                    last_alert.insert(title, now);
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SystemMetrics {
    pub cpu_percent: f64,
    pub per_core: Vec<f64>,
    pub mem_used_gb: f64,
    pub mem_total_gb: f64,
    pub mem_percent: f64,
    pub max_temp_c: f64,
    pub net_rx_kbps: f64,
    pub net_tx_kbps: f64,
    pub battery_percent: i64,
    pub ac_online: bool,
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn parse_proc_stat(text: &str) -> BTreeMap<String, (u64, u64)> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if !line.starts_with("cpu") {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(label) = parts.next() else { continue };
        let vals: Vec<u64> = parts.filter_map(|p| p.parse().ok()).collect();
        if vals.len() >= 4 {
            let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
            let total: u64 = vals.iter().sum();
            out.insert(label.to_string(), (total, idle));
        }
    }
    out
}

pub fn compute_cpu_usage(
    prev: &BTreeMap<String, (u64, u64)>,
    cur: &BTreeMap<String, (u64, u64)>,
) -> (f64, Vec<f64>) {
    let pct = |lbl: &str| -> f64 {
        let (Some(&(pt, pi)), Some(&(ct, ci))) = (prev.get(lbl), cur.get(lbl)) else {
            return 0.0;
        };
        if ct <= pt {
            return 0.0;
        }
        let dt = (ct - pt) as f64;
        let di = ct.saturating_sub(pt).min(ci.saturating_sub(pi)) as f64;
        round1((100.0 * (dt - di) / dt).clamp(0.0, 100.0))
    };

    let overall = pct("cpu");
    let mut core_keys: Vec<&String> = cur.keys().filter(|k| k.as_str() != "cpu").collect();
    core_keys.sort_by_key(|k| k[3..].parse::<usize>().unwrap_or(usize::MAX));
    let cores = core_keys.into_iter().map(|k| pct(k)).collect();
    (overall, cores)
}

pub fn parse_meminfo(text: &str) -> (f64, f64, f64) {
    let mut vals: BTreeMap<&str, u64> = BTreeMap::new();
    for line in text.lines() {
        if let Some((k, rest)) = line.split_once(':') {
            if let Some(num) = rest.split_whitespace().next().and_then(|s| s.parse::<u64>().ok()) {
                vals.insert(k.trim(), num);
            }
        }
    }
    let total_kb = vals.get("MemTotal").copied().unwrap_or(0);
    if total_kb == 0 {
        return (0.0, 0.0, 0.0);
    }
    let avail_kb = vals
        .get("MemAvailable")
        .or_else(|| vals.get("MemFree"))
        .copied()
        .unwrap_or(0);
    let used_kb = total_kb.saturating_sub(avail_kb);
    let total_gb = round2(total_kb as f64 / (1024.0 * 1024.0));
    let used_gb = round2(used_kb as f64 / (1024.0 * 1024.0));
    let pct = round1(100.0 * used_kb as f64 / total_kb as f64);
    (used_gb, total_gb, pct)
}

pub fn read_max_temp_c(hwmon_root: &Path) -> f64 {
    let mut max_c = 0.0;
    let Ok(entries) = fs::read_dir(hwmon_root) else {
        return max_c;
    };
    for entry in entries.flatten() {
        let Ok(files) = fs::read_dir(entry.path()) else {
            continue;
        };
        for f in files.flatten() {
            let name = f.file_name();
            let s = name.to_string_lossy();
            if s.starts_with("temp") && s.ends_with("_input") {
                if let Ok(raw) = fs::read_to_string(f.path()) {
                    if let Ok(milli) = raw.trim().parse::<i64>() {
                        let c = round1(milli as f64 / 1000.0);
                        if c > 0.0 && c < 130.0 && c > max_c {
                            max_c = c;
                        }
                    }
                }
            }
        }
    }
    max_c
}

pub fn parse_net_dev_bytes(text: &str) -> (u64, u64) {
    let (mut rx, mut tx) = (0u64, 0u64);
    for line in text.lines().skip(2) {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        if iface.trim() == "lo" {
            continue;
        }
        let cols: Vec<&str> = rest.split_whitespace().collect();
        if cols.len() >= 9 {
            rx += cols[0].parse::<u64>().unwrap_or(0);
            tx += cols[8].parse::<u64>().unwrap_or(0);
        }
    }
    (rx, tx)
}

pub fn read_power_supply() -> (i64, bool) {
    let root = Path::new("/sys/class/power_supply");
    let mut battery = 100i64;
    let mut ac_online = true;
    let Ok(entries) = fs::read_dir(root) else {
        return (battery, ac_online);
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let kind = fs::read_to_string(p.join("type")).unwrap_or_default();
        match kind.trim() {
            "Battery" => {
                if let Ok(cap) = fs::read_to_string(p.join("capacity")) {
                    if let Ok(v) = cap.trim().parse::<i64>() {
                        battery = v;
                    }
                }
            }
            "Mains" => {
                if let Ok(online) = fs::read_to_string(p.join("online")) {
                    ac_online = online.trim() == "1";
                }
            }
            _ => {}
        }
    }
    (battery, ac_online)
}

/// Read root filesystem (`/`) disk usage via `statvfs` -> `(used_gb, total_gb, used_percent)`.
pub fn read_root_disk_usage() -> (f64, f64, f64) {
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let path = std::ffi::CString::new("/").unwrap();
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return (0.0, 0.0, 0.0);
    }
    let frsize = stat.f_frsize as f64;
    let total_bytes = (stat.f_blocks as f64) * frsize;
    let avail_bytes = (stat.f_bavail as f64) * frsize;
    if total_bytes <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let used_bytes = (total_bytes - avail_bytes).max(0.0);
    let gb = 1024.0 * 1024.0 * 1024.0;
    (
        round2(used_bytes / gb),
        round2(total_bytes / gb),
        round1(100.0 * used_bytes / total_bytes),
    )
}

pub fn collect_metrics(sample_ms: u64) -> SystemMetrics {
    let s1 = fs::read_to_string("/proc/stat")
        .map(|t| parse_proc_stat(&t))
        .unwrap_or_default();
    let (rx1, tx1) = fs::read_to_string("/proc/net/dev")
        .map(|t| parse_net_dev_bytes(&t))
        .unwrap_or((0, 0));

    thread::sleep(Duration::from_millis(sample_ms));

    let s2 = fs::read_to_string("/proc/stat")
        .map(|t| parse_proc_stat(&t))
        .unwrap_or_default();
    let (rx2, tx2) = fs::read_to_string("/proc/net/dev")
        .map(|t| parse_net_dev_bytes(&t))
        .unwrap_or((0, 0));

    let (cpu_percent, per_core) = compute_cpu_usage(&s1, &s2);
    let (mem_used_gb, mem_total_gb, mem_percent) = fs::read_to_string("/proc/meminfo")
        .map(|t| parse_meminfo(&t))
        .unwrap_or((0.0, 0.0, 0.0));
    let secs = (sample_ms as f64 / 1000.0).max(0.05);
    let (battery_percent, ac_online) = read_power_supply();

    SystemMetrics {
        cpu_percent,
        per_core,
        mem_used_gb,
        mem_total_gb,
        mem_percent,
        max_temp_c: read_max_temp_c(Path::new("/sys/class/hwmon")),
        net_rx_kbps: round1(rx2.saturating_sub(rx1) as f64 / secs / 1024.0),
        net_tx_kbps: round1(tx2.saturating_sub(tx1) as f64 / secs / 1024.0),
        battery_percent,
        ac_online,
    }
}

pub fn evaluate_health_alerts(
    m: &SystemMetrics,
    cpu_thresh: f64,
    mem_thresh: f64,
    bat_thresh: i64,
) -> Vec<(&'static str, String)> {
    let mut alerts = Vec::new();
    if m.cpu_percent >= cpu_thresh {
        alerts.push((
            "High CPU Load",
            format!("CPU usage is at {:.0}% (threshold {:.0}%)", m.cpu_percent, cpu_thresh),
        ));
    }
    if m.mem_percent >= mem_thresh {
        alerts.push((
            "Memory Pressure",
            format!(
                "RAM usage is at {:.0}% ({}/{} GB)",
                m.mem_percent, m.mem_used_gb, m.mem_total_gb
            ),
        ));
    }
    if !m.ac_online && m.battery_percent <= bat_thresh {
        alerts.push((
            "Low Battery",
            format!("Battery is at {}% — plug in power adapter", m.battery_percent),
        ));
    }
    alerts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_and_mem_parsing() {
        let s1 = parse_proc_stat("cpu  100 0 50 850 0 0 0 0\ncpu0 50 0 25 425 0 0 0 0\n");
        let s2 = parse_proc_stat("cpu  200 0 50 950 0 0 0 0\ncpu0 100 0 25 475 0 0 0 0\n");
        let (overall, cores) = compute_cpu_usage(&s1, &s2);
        assert_eq!(overall, 50.0);
        assert_eq!(cores, vec![50.0]);

        let (used, total, pct) = parse_meminfo("MemTotal: 16777216 kB\nMemAvailable: 8388608 kB\n");
        assert_eq!(total, 16.0);
        assert_eq!(used, 8.0);
        assert_eq!(pct, 50.0);
    }

    #[test]
    fn net_dev_skips_loopback() {
        let txt = "\
Inter-|   Receive | Transmit
 face |bytes packets errs drop fifo frame compressed multicast|bytes
    lo: 9999 1 0 0 0 0 0 0 8888 1 0 0 0 0 0 0
  eth0: 1000 1 0 0 0 0 0 0 2000 1 0 0 0 0 0 0
";
        assert_eq!(parse_net_dev_bytes(txt), (1000, 2000));
    }

    #[test]
    fn triggers_health_alerts() {
        let m = SystemMetrics {
            cpu_percent: 95.0,
            per_core: vec![95.0],
            mem_used_gb: 15.5,
            mem_total_gb: 16.0,
            mem_percent: 96.9,
            max_temp_c: 82.0,
            net_rx_kbps: 0.0,
            net_tx_kbps: 0.0,
            battery_percent: 10,
            ac_online: false,
        };
        let alerts = evaluate_health_alerts(&m, 90.0, 95.0, 15);
        assert_eq!(alerts.len(), 3);
    }

    #[test]
    fn reads_root_disk_usage() {
        let (used, total, pct) = read_root_disk_usage();
        assert!(total > 0.0);
        assert!(used >= 0.0 && used <= total);
        assert!(pct >= 0.0 && pct <= 100.0);
    }
}
