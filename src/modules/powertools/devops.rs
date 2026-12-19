//! Cloud, DevOps and Network Diagnostics utilities (Milestone 10).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpStream, ToSocketAddrs};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DnsRecord {
    pub record_type: String,
    pub name: String,
    pub value: String,
    pub ttl: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubnetCalculation {
    pub cidr: String,
    pub network_address: String,
    pub broadcast_address: String,
    pub netmask: String,
    pub total_ips: u128,
    pub usable_hosts: u128,
    pub first_host: String,
    pub last_host: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerInfo {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    pub ports: String,
}

pub fn query_dns(domain: &str, record_type: &str, resolver: &str) -> Result<Vec<DnsRecord>, String> {
    let domain = domain.trim().to_lowercase();
    let rtype = {
        let r = record_type.trim().to_uppercase();
        if r.is_empty() { "A".to_string() } else { r }
    };
    if domain.is_empty() {
        return Err("Domain cannot be empty".into());
    }

    let mut args = vec!["+noall", "+answer", "+nocomments", &domain, &rtype];
    let srv_owned;
    let srv = resolver.trim();
    if !srv.is_empty() {
        srv_owned = if srv.starts_with('@') { srv.to_string() } else { format!("@{srv}") };
        args.push(&srv_owned);
    }

    if let Ok(out) = Command::new("dig").args(&args).output() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut records = Vec::new();
        for line in stdout.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 5 {
                let name = parts[0].trim_end_matches('.').to_string();
                let ttl = parts[1].parse::<u64>().unwrap_or(0);
                let rt = parts[3].to_uppercase();
                let value = parts[4..].join(" ");
                records.push(DnsRecord {
                    record_type: rt,
                    name,
                    value,
                    ttl,
                });
            }
        }
        return Ok(records);
    }

    // Fallback to OS resolver for A/AAAA records when `dig` is absent.
    let mut seen = std::collections::HashSet::new();
    let mut records = Vec::new();
    let addrs = format!("{domain}:0")
        .to_socket_addrs()
        .map_err(|e| e.to_string())?;
    for sock in addrs {
        let ip = sock.ip();
        if seen.insert(ip) {
            records.push(DnsRecord {
                record_type: if ip.is_ipv4() { "A".into() } else { "AAAA".into() },
                name: domain.clone(),
                value: ip.to_string(),
                ttl: 0,
            });
        }
    }
    Ok(records)
}

pub fn tcp_ping(host: &str, port: u16, timeout_ms: u64) -> Result<f64, String> {
    let addr = format!("{host}:{port}")
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or_else(|| format!("could not resolve {host}"))?;
    let t0 = Instant::now();
    TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms))
        .map_err(|e| e.to_string())?;
    Ok((t0.elapsed().as_secs_f64() * 100_000.0).round() / 100.0)
}

pub fn calculate_cidr(cidr_str: &str) -> Result<SubnetCalculation, String> {
    let s = cidr_str.trim();
    let (ip_str, prefix_str) = s
        .split_once('/')
        .ok_or_else(|| format!("invalid CIDR '{s}' (expected addr/prefix)"))?;
    let ip: IpAddr = ip_str
        .parse()
        .map_err(|_| format!("invalid IP address '{ip_str}'"))?;
    let prefix: u32 = prefix_str
        .parse()
        .map_err(|_| format!("invalid prefix length '{prefix_str}'"))?;

    match ip {
        IpAddr::V4(v4) => {
            if prefix > 32 {
                return Err(format!("IPv4 prefix /{prefix} out of range 0..=32"));
            }
            let mask_bits: u32 = if prefix == 0 { 0 } else { !0u32 << (32 - prefix) };
            let net_bits = u32::from(v4) & mask_bits;
            let bcast_bits = net_bits | !mask_bits;
            let total = 1u128 << (32 - prefix);
            let usable = if total > 2 { total - 2 } else { total };
            let (first, last) = if total > 2 {
                (Ipv4Addr::from(net_bits + 1), Ipv4Addr::from(bcast_bits - 1))
            } else {
                (Ipv4Addr::from(net_bits), Ipv4Addr::from(bcast_bits))
            };
            let net_addr = Ipv4Addr::from(net_bits);
            Ok(SubnetCalculation {
                cidr: format!("{net_addr}/{prefix}"),
                network_address: net_addr.to_string(),
                broadcast_address: Ipv4Addr::from(bcast_bits).to_string(),
                netmask: Ipv4Addr::from(mask_bits).to_string(),
                total_ips: total,
                usable_hosts: usable,
                first_host: first.to_string(),
                last_host: last.to_string(),
            })
        }
        IpAddr::V6(v6) => {
            if prefix > 128 {
                return Err(format!("IPv6 prefix /{prefix} out of range 0..=128"));
            }
            let mask_bits: u128 = if prefix == 0 { 0 } else { !0u128 << (128 - prefix) };
            let net_bits = u128::from(v6) & mask_bits;
            let bcast_bits = net_bits | !mask_bits;
            let total = if prefix == 0 { u128::MAX } else { 1u128 << (128 - prefix) };
            let net_addr = Ipv6Addr::from(net_bits);
            let bcast_addr = Ipv6Addr::from(bcast_bits);
            Ok(SubnetCalculation {
                cidr: format!("{net_addr}/{prefix}"),
                network_address: net_addr.to_string(),
                broadcast_address: bcast_addr.to_string(),
                netmask: Ipv6Addr::from(mask_bits).to_string(),
                total_ips: total,
                usable_hosts: total,
                first_host: net_addr.to_string(),
                last_host: bcast_addr.to_string(),
            })
        }
    }
}

pub fn get_docker_containers() -> Vec<ContainerInfo> {
    let Ok(out) = Command::new("docker")
        .args([
            "ps",
            "-a",
            "--format",
            "{{.ID}}|{{.Names}}|{{.Image}}|{{.Status}}|{{.Ports}}",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(5, '|');
            Some(ContainerInfo {
                id: parts.next()?.trim().to_string(),
                name: parts.next()?.trim().to_string(),
                image: parts.next()?.trim().to_string(),
                status: parts.next()?.trim().to_string(),
                ports: parts.next()?.trim().to_string(),
            })
        })
        .collect()
}

pub fn stop_docker_container(id_or_name: &str) -> Result<String, String> {
    let out = Command::new("docker")
        .args(["stop", id_or_name])
        .output()
        .map_err(|e| format!("docker command not found: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn get_kube_contexts() -> (String, Vec<String>) {
    let contexts = Command::new("kubectl")
        .args(["config", "get-contexts", "-o", "name"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let current = Command::new("kubectl")
        .args(["config", "current-context"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    (current, contexts)
}

pub fn switch_kube_context(context_name: &str) -> Result<String, String> {
    let out = Command::new("kubectl")
        .args(["config", "use-context", context_name])
        .output()
        .map_err(|e| format!("kubectl command not found: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn get_aws_caller_identity() -> Result<serde_json::Value, String> {
    let out = Command::new("aws")
        .args(["sts", "get-caller-identity", "--output", "json"])
        .output()
        .map_err(|_| "AWS CLI not installed".to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Failed to query STS identity".into()
        } else {
            err
        });
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cidr_ipv4_slash_24() {
        let c = calculate_cidr("192.168.1.42/24").unwrap();
        assert_eq!(c.cidr, "192.168.1.0/24");
        assert_eq!(c.network_address, "192.168.1.0");
        assert_eq!(c.broadcast_address, "192.168.1.255");
        assert_eq!(c.netmask, "255.255.255.0");
        assert_eq!(c.total_ips, 256);
        assert_eq!(c.usable_hosts, 254);
        assert_eq!(c.first_host, "192.168.1.1");
        assert_eq!(c.last_host, "192.168.1.254");
    }

    #[test]
    fn cidr_ipv4_slash_32() {
        let c = calculate_cidr("10.0.0.5/32").unwrap();
        assert_eq!(c.total_ips, 1);
        assert_eq!(c.usable_hosts, 1);
    }

    #[test]
    fn cidr_ipv6_slash_64() {
        let c = calculate_cidr("2001:db8::1/64").unwrap();
        assert_eq!(c.network_address, "2001:db8::");
        assert_eq!(c.total_ips, 1u128 << 64);
    }

    #[test]
    fn cidr_rejects_invalid() {
        assert!(calculate_cidr("not-a-cidr").is_err());
        assert!(calculate_cidr("10.0.0.0/33").is_err());
    }
}
