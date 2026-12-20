//! Native StatusNotifierItem system tray via `ksni 0.3` (1-to-1 with original Python tray).

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu};
use ksni::Tray;
use toml::Value as TomlValue;

use crate::modules::notifications::NotificationHistory;
use crate::modules::powertools::{aws_cli, network};
use crate::modules::sysmon;
use crate::{config, service, APP_ID};

pub struct KnobuTray;

fn cached_public_ip() -> &'static Mutex<String> {
    static IP: OnceLock<Mutex<String>> = OnceLock::new();
    IP.get_or_init(|| Mutex::new("Fetching…".to_string()))
}

fn fetch_public_ip() -> String {
    Command::new("curl")
        .args(["-fsS", "--max-time", "3", "https://api.ipify.org"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty() && s.len() <= 45 && s.contains('.'))
        .unwrap_or_else(|| "Offline".to_string())
}

fn copy_with_toast(label: &str, value: &str) {
    if value.is_empty() || matches!(value, "Unavailable" | "Offline" | "Click Refresh") {
        return;
    }
    for (bin, args) in [("wl-copy", &[][..]), ("xclip", &["-selection", "clipboard"][..])] {
        if let Ok(mut child) = Command::new(bin).args(args).stdin(Stdio::piped()).spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(value.as_bytes());
            }
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                break;
            }
        }
    }
    let _ = Command::new("notify-send")
        .args(["Copied to Clipboard", &format!("{label}: {value}")])
        .output();
}

fn spawn_self(args: &[&str]) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn set_flag(table: &str, key: &str, val: bool) {
    let mut cfg = config::load(None);
    config::ensure_table(&mut cfg, table).insert(key.into(), TomlValue::Boolean(val));
    let _ = config::save(&cfg, None);
    service::reload();
}

fn set_awake(mode: &str, minutes: u64) {
    let mut cfg = config::load(None);
    let t = config::ensure_table(&mut cfg, "awake");
    match mode {
        "off" => {
            t.insert("enabled".into(), TomlValue::Boolean(false));
        }
        "indefinite" => {
            t.insert("enabled".into(), TomlValue::Boolean(true));
            t.insert("mode".into(), TomlValue::String("indefinite".into()));
        }
        _ => {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64();
            t.insert("enabled".into(), TomlValue::Boolean(true));
            t.insert("mode".into(), TomlValue::String("timed".into()));
            t.insert("minutes".into(), TomlValue::Integer(minutes as i64));
            t.insert("until".into(), TomlValue::Float(now + (minutes as f64) * 60.0));
        }
    }
    let _ = config::save(&cfg, None);
    service::reload();
}

impl Tray for KnobuTray {
    fn id(&self) -> String {
        format!("{}.Tray", crate::app_id())
    }

    fn icon_name(&self) -> String {
        APP_ID.to_string()
    }

    fn icon_theme_path(&self) -> String {
        let user = crate::config::data_dir().join("icons");
        if user.is_dir() {
            return user.to_string_lossy().to_string();
        }
        "/usr/share/knobu/icons".to_string()
    }

    fn title(&self) -> String {
        "Knobu".to_string()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let net = network::get_network_status();
        let aws = aws_cli::get_active_aws_profile();
        ksni::ToolTip {
            title: "Knobu".into(),
            description: format!("{} · Private {} · AWS: {}", net.connection_name, net.private_ip, aws),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let cfg = config::load(None);
        let bypassed = cfg.get("general").and_then(|v| v.as_table()).map(|t| config::get_bool(t, "bypass", false)).unwrap_or(false);
        let dnd = cfg.get("notifications").and_then(|v| v.as_table()).map(|t| config::get_bool(t, "dnd", false)).unwrap_or(false);
        let show_pub = cfg.get("notifications").and_then(|v| v.as_table()).map(|t| config::get_bool(t, "show_public_ip", true)).unwrap_or(true);
        let awake_tbl = cfg.get("awake").and_then(|v| v.as_table());
        let awake_on = awake_tbl.map(|t| config::get_bool(t, "enabled", false)).unwrap_or(false);
        let awake_mode = awake_tbl.map(|t| config::get_str(t, "mode", "indefinite")).unwrap_or("indefinite");
        let show_ram = cfg.get("sysmon").and_then(|v| v.as_table()).map(|t| config::get_bool(t, "top_bar_metrics", true)).unwrap_or(true);

        let mut status_lbl = format!("Knobu · {}", if bypassed { "Bypassed" } else { "Active" });
        if awake_on {
            status_lbl.push_str(" · Awake");
        }
        if show_ram {
            if let Ok(mem) = std::fs::read_to_string("/proc/meminfo") {
                let (_, _, pct) = sysmon::parse_meminfo(&mem);
                status_lbl.push_str(&format!(" · RAM {pct:.0}%"));
            }
        }

        let net = network::get_network_status();
        let conn_prefix = match net.connection_type.as_str() {
            "wifi" => "Wi-Fi",
            "ethernet" => "Ethernet",
            "tun" | "wireguard" | "vpn" => "VPN",
            _ => "Network",
        };
        let pub_ip = cached_public_ip().lock().map(|g| g.clone()).unwrap_or_default();

        let priv_copy = net.private_ip.clone();
        let vpn_copy = net.vpn_ip.clone();
        let vpn_label = net.vpn_name.clone();
        let pub_copy = pub_ip.clone();

        let mut items: Vec<MenuItem<Self>> = vec![
            MenuItem::Standard(StandardItem {
                label: status_lbl,
                enabled: false,
                ..Default::default()
            }),
            MenuItem::Separator,
            MenuItem::Standard(StandardItem {
                label: format!("Connection: {conn_prefix} ({})", net.connection_name),
                enabled: false,
                ..Default::default()
            }),
            MenuItem::Standard(StandardItem {
                label: format!("Copy Private IP: {}", net.private_ip),
                activate: Box::new(move |_| copy_with_toast("Private IP", &priv_copy)),
                ..Default::default()
            }),
        ];

        if show_pub {
            items.push(MenuItem::Standard(StandardItem {
                label: format!("Copy Public IP: {pub_ip}"),
                activate: Box::new(move |_| copy_with_toast("Public IP", &pub_copy)),
                ..Default::default()
            }));
        }
        if net.vpn_active && !net.vpn_ip.is_empty() {
            items.push(MenuItem::Standard(StandardItem {
                label: format!("VPN: {} ({})", net.vpn_name, net.vpn_device),
                enabled: false,
                ..Default::default()
            }));
            items.push(MenuItem::Standard(StandardItem {
                label: format!("Copy VPN IP: {}", net.vpn_ip),
                activate: Box::new(move |_| copy_with_toast(&format!("VPN IP ({vpn_label})"), &vpn_copy)),
                ..Default::default()
            }));
        }
        items.push(MenuItem::Standard(StandardItem {
            label: "Refresh All IP Addresses".into(),
            activate: Box::new(|_| {
                let ip = fetch_public_ip();
                if let Ok(mut g) = cached_public_ip().lock() {
                    *g = ip.clone();
                }
                let n = network::get_network_status();
                let _ = Command::new("notify-send")
                    .args(["Network Refreshed", &format!("Private: {} · Public: {ip}", n.private_ip)])
                    .output();
            }),
            ..Default::default()
        }));

        // AWS Profile submenu
        let aws_active = aws_cli::get_active_aws_profile();
        let aws_profiles = aws_cli::load_aws_profiles(None);
        let aws_items: Vec<MenuItem<Self>> = if aws_profiles.is_empty() {
            vec![MenuItem::Standard(StandardItem {
                label: "No ~/.aws/config profiles found".into(),
                enabled: false,
                ..Default::default()
            })]
        } else {
            aws_profiles
                .into_iter()
                .take(40)
                .map(|p| {
                    let lbl = if p.region.is_empty() { p.name.clone() } else { format!("{} ({})", p.name, p.region) };
                    let (name, region) = (p.name.clone(), p.region.clone());
                    let checked = p.name == aws_active;
                    MenuItem::Checkmark(CheckmarkItem {
                        label: lbl,
                        checked,
                        activate: Box::new(move |_| {
                            let res = aws_cli::set_active_aws_profile(&name, &region);
                            let msg = res.unwrap_or_else(|e| e);
                            let _ = Command::new("notify-send").args(["AWS CLI Profile", &msg]).output();
                        }),
                        ..Default::default()
                    })
                })
                .collect()
        };

        // Recent notifications submenu
        let recent = NotificationHistory::open(None)
            .and_then(|h| h.list_recent(6))
            .unwrap_or_default();
        let mut notif_items: Vec<MenuItem<Self>> = vec![
            MenuItem::Standard(StandardItem {
                label: "Open Notification Center".into(),
                activate: Box::new(|_| spawn_self(&["notifications"])),
                ..Default::default()
            }),
            MenuItem::Standard(StandardItem {
                label: "Clear All Notifications".into(),
                activate: Box::new(|_| {
                    if let Ok(h) = NotificationHistory::open(None) {
                        let _ = h.clear();
                    }
                }),
                ..Default::default()
            }),
            MenuItem::Separator,
        ];
        if recent.is_empty() {
            notif_items.push(MenuItem::Standard(StandardItem {
                label: "No recent notifications".into(),
                enabled: false,
                ..Default::default()
            }));
        } else {
            for n in &recent {
                let summary: String = n.summary.chars().take(42).collect();
                notif_items.push(MenuItem::Standard(StandardItem {
                    label: format!("{}: {summary}", n.app_name),
                    enabled: false,
                    ..Default::default()
                }));
            }
        }

        items.extend([
            MenuItem::Separator,
            MenuItem::SubMenu(SubMenu {
                label: format!("AWS Profile: {aws_active}"),
                submenu: aws_items,
                ..Default::default()
            }),
            MenuItem::Separator,
            MenuItem::Checkmark(CheckmarkItem {
                label: "Master Bypass Mode".into(),
                checked: bypassed,
                activate: Box::new(move |_| set_flag("general", "bypass", !bypassed)),
                ..Default::default()
            }),
            MenuItem::SubMenu(SubMenu {
                label: "Awake".into(),
                submenu: vec![
                    MenuItem::Checkmark(CheckmarkItem {
                        label: "Off".into(),
                        checked: !awake_on,
                        activate: Box::new(|_| set_awake("off", 0)),
                        ..Default::default()
                    }),
                    MenuItem::Checkmark(CheckmarkItem {
                        label: "Indefinite".into(),
                        checked: awake_on && awake_mode == "indefinite",
                        activate: Box::new(|_| set_awake("indefinite", 0)),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "30 Minutes".into(),
                        activate: Box::new(|_| set_awake("timed", 30)),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "1 Hour".into(),
                        activate: Box::new(|_| set_awake("timed", 60)),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "2 Hours".into(),
                        activate: Box::new(|_| set_awake("timed", 120)),
                        ..Default::default()
                    }),
                ],
                ..Default::default()
            }),
            MenuItem::Checkmark(CheckmarkItem {
                label: "Do Not Disturb (HUD)".into(),
                checked: dnd,
                activate: Box::new(move |_| set_flag("notifications", "dnd", !dnd)),
                ..Default::default()
            }),
            MenuItem::Separator,
            MenuItem::SubMenu(SubMenu {
                label: "Quick Tools".into(),
                submenu: vec![
                    MenuItem::Standard(StandardItem { label: "Command Bar (Alt+Space)".into(), activate: Box::new(|_| spawn_self(&["command-bar"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "Clipboard History (Super+V)".into(), activate: Box::new(|_| spawn_self(&["clipboard"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "Cleaning Mode (Super+Alt+K)".into(), activate: Box::new(|_| spawn_self(&["cleaning-mode"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "Screen Ruler (Super+Shift+M)".into(), activate: Box::new(|_| spawn_self(&["screen-ruler"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "Find My Mouse (Super+Alt+F)".into(), activate: Box::new(|_| spawn_self(&["find-mouse"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "Color Picker".into(), activate: Box::new(|_| spawn_self(&["pick-color"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "Text Extractor".into(), activate: Box::new(|_| spawn_self(&["extract-text"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "Shortcut Guide (Super+Shift+?)".into(), activate: Box::new(|_| spawn_self(&["shortcut-guide"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "ZoomIt Annotate (Super+Alt+Z)".into(), activate: Box::new(|_| spawn_self(&["zoomit"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "Quick Accent".into(), activate: Box::new(|_| spawn_self(&["quick-accent"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "FancyZones Overlay (Super+Shift+`)".into(), activate: Box::new(|_| spawn_self(&["fancyzones"])), ..Default::default() }),
                    MenuItem::Standard(StandardItem { label: "Always on Top (Super+Alt+T)".into(), activate: Box::new(|_| spawn_self(&["always-on-top"])), ..Default::default() }),
                ],
                ..Default::default()
            }),
            MenuItem::SubMenu(SubMenu {
                label: format!("Notifications ({})", recent.len()),
                submenu: notif_items,
                ..Default::default()
            }),
            MenuItem::Separator,
            MenuItem::Standard(StandardItem {
                label: "Open Knobu Settings".into(),
                activate: Box::new(|_| spawn_self(&["settings"])),
                ..Default::default()
            }),
            MenuItem::Standard(StandardItem {
                label: "Reload Knobu Service".into(),
                activate: Box::new(|_| service::reload()),
                ..Default::default()
            }),
        ]);

        items
    }
}

/// Spawn the system tray on a detached background thread and warm up the cached Public IP.
pub fn spawn() {
    use ksni::blocking::TrayMethods;
    match KnobuTray.spawn() {
        Ok(handle) => {
            std::thread::spawn(move || {
                let ip = fetch_public_ip();
                if let Ok(mut g) = cached_public_ip().lock() {
                    *g = ip;
                }
                handle.update(|_| {});
            });
        }
        Err(err) => tracing::warn!(error = %err, "failed to start system tray"),
    }
}
