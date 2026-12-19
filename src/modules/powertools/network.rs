//! Network & IP inspection helpers: active Wi-Fi/Ethernet/VPN, private IP, and gateway.

use std::collections::BTreeMap;
use std::process::Command;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkStatus {
    pub connection_name: String,
    pub connection_type: String,
    pub device: String,
    pub private_ip: String,
    pub gateway: String,
    pub vpn_active: bool,
    pub vpn_name: String,
    pub vpn_ip: String,
    pub vpn_device: String,
}

fn infer_vpn_name(dev: &str, conn: &str) -> String {
    let lower = format!("{dev} {conn}").to_lowercase();
    if lower.contains("tailscale") {
        "Tailscale".into()
    } else if lower.contains("wireguard") || dev.starts_with("wg") {
        "WireGuard".into()
    } else if lower.contains("openvpn") {
        "OpenVPN".into()
    } else if lower.contains("forti") {
        "FortiClient VPN".into()
    } else if lower.contains("cisco") || lower.contains("anyconnect") {
        "Cisco AnyConnect".into()
    } else if lower.contains("globalprotect") {
        "GlobalProtect".into()
    } else if lower.contains("zerotier") || dev.starts_with("zt") {
        "ZeroTier".into()
    } else if !conn.is_empty() && conn != dev && !conn.starts_with("connected") {
        conn.into()
    } else if dev.starts_with("tun") {
        format!("VPN Tunnel ({dev})")
    } else if !conn.is_empty() {
        conn.into()
    } else if !dev.is_empty() {
        dev.into()
    } else {
        "VPN".into()
    }
}

pub fn parse_network_info(nmcli_out: &str, route_json: &str, addr_json: &str) -> NetworkStatus {
    let mut dev_map: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut vpn_devs: Vec<(String, String)> = Vec::new();

    for line in nmcli_out.lines() {
        let mut parts = line.splitn(4, ':');
        let (Some(dev), Some(kind), Some(state), Some(conn)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (dev, kind, state, conn) = (dev.trim(), kind.trim(), state.trim(), conn.trim());
        if state.starts_with("connected") {
            let label = if conn.is_empty() { dev } else { conn };
            dev_map.insert(dev.to_string(), (kind.to_string(), label.to_string()));
            if matches!(kind, "tun" | "wireguard" | "vpn")
                || dev.starts_with("tun")
                || dev.starts_with("wg")
                || dev.starts_with("tailscale")
                || dev.starts_with("zt")
            {
                vpn_devs.push((dev.to_string(), label.to_string()));
            }
        }
    }

    let mut outbound_dev = String::new();
    let mut private_ip = String::new();
    let mut gateway = String::new();
    if let Ok(Value::Array(routes)) = serde_json::from_str::<Value>(route_json) {
        if let Some(r) = routes.first() {
            outbound_dev = r.get("dev").and_then(Value::as_str).unwrap_or("").to_string();
            private_ip = r.get("prefsrc").and_then(Value::as_str).unwrap_or("").to_string();
            gateway = r.get("gateway").and_then(Value::as_str).unwrap_or("").to_string();
        }
    }

    let mut ip_by_dev: BTreeMap<String, String> = BTreeMap::new();
    let mut all_ifaces = Vec::new();
    if let Ok(Value::Array(ifaces)) = serde_json::from_str::<Value>(addr_json) {
        for iface in &ifaces {
            let ifname = iface.get("ifname").and_then(Value::as_str).unwrap_or("");
            all_ifaces.push(ifname.to_string());
            if let Some(Value::Array(infos)) = iface.get("addr_info") {
                for info in infos {
                    if info.get("family").and_then(Value::as_str) == Some("inet") {
                        if let Some(local) = info.get("local").and_then(Value::as_str) {
                            ip_by_dev.entry(ifname.to_string()).or_insert_with(|| local.to_string());
                        }
                    }
                }
            }
        }
    }

    if vpn_devs.is_empty() {
        for ifname in all_ifaces {
            if ifname.starts_with("tun")
                || ifname.starts_with("tailscale")
                || ifname.starts_with("wg")
                || ifname.starts_with("zt")
            {
                vpn_devs.push((ifname.clone(), ifname));
            }
        }
    }

    if private_ip.is_empty() && !outbound_dev.is_empty() {
        private_ip = ip_by_dev.get(&outbound_dev).cloned().unwrap_or_default();
    }
    if outbound_dev.is_empty() {
        for (d, (k, _)) in &dev_map {
            if k == "wifi" || k == "ethernet" {
                outbound_dev = d.clone();
                if private_ip.is_empty() {
                    private_ip = ip_by_dev.get(d).cloned().unwrap_or_default();
                }
                break;
            }
        }
    }

    let (mut conn_type, mut conn_name) = dev_map
        .get(&outbound_dev)
        .cloned()
        .unwrap_or_else(|| (String::new(), String::new()));
    if conn_name.is_empty() {
        conn_name = if !outbound_dev.is_empty() {
            outbound_dev.clone()
        } else if !private_ip.is_empty() {
            "Connected".into()
        } else {
            "Offline".into()
        };
        if conn_type.is_empty() {
            conn_type = if !private_ip.is_empty() { "network" } else { "offline" }.into();
        }
    }

    let (mut vpn_active, mut vpn_name, mut vpn_ip, mut vpn_device) =
        (false, String::new(), String::new(), String::new());
    for (vdev, vconn) in vpn_devs {
        if let Some(vip) = ip_by_dev.get(&vdev) {
            vpn_active = true;
            vpn_name = infer_vpn_name(&vdev, &vconn);
            vpn_ip = vip.clone();
            vpn_device = vdev;
            break;
        }
    }

    NetworkStatus {
        connection_name: conn_name,
        connection_type: conn_type,
        device: outbound_dev,
        private_ip: if private_ip.is_empty() { "Unavailable".into() } else { private_ip },
        gateway,
        vpn_active,
        vpn_name,
        vpn_ip,
        vpn_device,
    }
}

fn run_out(prog: &str, args: &[&str]) -> String {
    Command::new(prog)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
}

pub fn get_network_status() -> NetworkStatus {
    let nmcli = run_out("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "dev"]);
    let route = run_out("ip", &["-j", "route", "get", "1.1.1.1"]);
    let addr = run_out("ip", &["-j", "-4", "addr", "show"]);
    parse_network_info(&nmcli, &route, &addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wifi_and_vpn() {
        let nmcli = "wlp2s0:wifi:connected:HomeNet\ntun0:tun:connected:corp-vpn\n";
        let route = r#"[{"dev":"wlp2s0","prefsrc":"192.168.1.50","gateway":"192.168.1.1"}]"#;
        let addr = r#"[{"ifname":"tun0","addr_info":[{"family":"inet","local":"10.8.0.2"}]}]"#;
        let st = parse_network_info(nmcli, route, addr);
        assert_eq!(st.connection_name, "HomeNet");
        assert_eq!(st.private_ip, "192.168.1.50");
        assert!(st.vpn_active);
        assert_eq!(st.vpn_ip, "10.8.0.2");
    }
}
