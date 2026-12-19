//! Native StatusNotifierItem system tray via `ksni` (GNOME AppIndicator & KDE Plasma).

use std::process::{Command, Stdio};

use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu};
use ksni::Tray;
use toml::Value as TomlValue;

use crate::{config, service, APP_ID};

pub struct KnobuTray;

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

fn is_bypass_on() -> bool {
    config::load(None)
        .get("general")
        .and_then(|v| v.as_table())
        .map(|t| config::get_bool(t, "bypass", false))
        .unwrap_or(false)
}

fn is_awake_on() -> bool {
    config::load(None)
        .get("awake")
        .and_then(|v| v.as_table())
        .map(|t| config::get_bool(t, "enabled", false))
        .unwrap_or(false)
}

fn set_flag(table: &str, key: &str, val: bool) {
    let mut cfg = config::load(None);
    config::ensure_table(&mut cfg, table).insert(key.into(), TomlValue::Boolean(val));
    let _ = config::save(&cfg, None);
    service::reload();
}

impl Tray for KnobuTray {
    fn id(&self) -> String {
        format!("{APP_ID}.Tray")
    }

    fn icon_name(&self) -> String {
        APP_ID.to_string()
    }

    fn title(&self) -> String {
        "Knobu".to_string()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let net = crate::modules::powertools::network::get_network_status();
        let aws = crate::modules::powertools::aws_cli::get_active_aws_profile();
        ksni::ToolTip {
            title: "Knobu".into(),
            description: format!("{} · {} · AWS: {}", net.connection_name, net.private_ip, aws),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let net = crate::modules::powertools::network::get_network_status();
        let aws = crate::modules::powertools::aws_cli::get_active_aws_profile();
        let bypass = is_bypass_on();
        let awake = is_awake_on();

        vec![
            MenuItem::Standard(StandardItem {
                label: format!("Network: {} ({})", net.connection_name, net.private_ip),
                enabled: false,
                ..Default::default()
            }),
            MenuItem::Standard(StandardItem {
                label: format!("AWS Profile: {aws}"),
                enabled: false,
                ..Default::default()
            }),
            MenuItem::Separator,
            MenuItem::Checkmark(CheckmarkItem {
                label: "Master Bypass".into(),
                checked: bypass,
                activate: Box::new(|_| set_flag("general", "bypass", !is_bypass_on())),
                ..Default::default()
            }),
            MenuItem::SubMenu(SubMenu {
                label: "Awake".into(),
                submenu: vec![
                    MenuItem::Standard(StandardItem {
                        label: if awake { "Turn Off" } else { "Off" }.into(),
                        activate: Box::new(|_| set_flag("awake", "enabled", false)),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "Keep Awake (Indefinite)".into(),
                        activate: Box::new(|_| {
                            let mut cfg = config::load(None);
                            let t = config::ensure_table(&mut cfg, "awake");
                            t.insert("enabled".into(), TomlValue::Boolean(true));
                            t.insert("mode".into(), TomlValue::String("indefinite".into()));
                            let _ = config::save(&cfg, None);
                            service::reload();
                        }),
                        ..Default::default()
                    }),
                ],
                ..Default::default()
            }),
            MenuItem::Separator,
            MenuItem::Standard(StandardItem {
                label: "Command Bar".into(),
                activate: Box::new(|_| spawn_self(&["command-bar"])),
                ..Default::default()
            }),
            MenuItem::Standard(StandardItem {
                label: "Clipboard History".into(),
                activate: Box::new(|_| spawn_self(&["clipboard"])),
                ..Default::default()
            }),
            MenuItem::Standard(StandardItem {
                label: "Notifications".into(),
                activate: Box::new(|_| spawn_self(&["notifications"])),
                ..Default::default()
            }),
            MenuItem::Standard(StandardItem {
                label: "FancyZones".into(),
                activate: Box::new(|_| spawn_self(&["fancyzones"])),
                ..Default::default()
            }),
            MenuItem::Standard(StandardItem {
                label: "Cleaning Mode".into(),
                activate: Box::new(|_| spawn_self(&["cleaning-mode"])),
                ..Default::default()
            }),
            MenuItem::Separator,
            MenuItem::Standard(StandardItem {
                label: "Open Settings".into(),
                activate: Box::new(|_| spawn_self(&["settings"])),
                ..Default::default()
            }),
            MenuItem::Standard(StandardItem {
                label: "Reload Service".into(),
                activate: Box::new(|_| service::reload()),
                ..Default::default()
            }),
        ]
    }
}

/// Spawn the system tray on a detached background thread.
pub fn spawn() {
    use ksni::blocking::TrayMethods;
    if let Err(err) = KnobuTray.spawn() {
        tracing::warn!(error = %err, "failed to start system tray");
    }
}
