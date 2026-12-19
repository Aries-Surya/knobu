//! Command-line entry point matching the Python `knobu` CLI.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local};
use clap::{Parser, Subcommand, ValueEnum};
use regex::Regex;
use toml::Value as TomlValue;

use crate::{config, daemon, service, VERSION};

#[derive(Parser, Debug)]
#[command(name = "knobu", version = VERSION, about = "PowerToys-style utilities for Ubuntu")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Clone, Debug, ValueEnum)]
pub enum ToggleState {
    On,
    Off,
    Toggle,
    Status,
}

#[derive(Clone, Debug, ValueEnum)]
pub enum GistAction {
    Status,
    Push,
    Pull,
}

#[derive(Clone, Debug, ValueEnum)]
pub enum ThemeMode {
    Light,
    Dark,
    Toggle,
    Status,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Open the settings app (default)
    Settings,
    /// Run the background service in the foreground
    Daemon,
    /// Show whether the background service is running
    Status,
    /// Start the background service now and at every login
    Enable,
    /// Stop the background service and remove it from login
    Disable,
    /// Keep the computer awake: on, off, or a duration (30m, 2h)
    Awake { state: String },
    /// Temporarily bypass all hardware grabs and customizations
    Bypass {
        #[arg(value_enum, default_value_t = ToggleState::Status)]
        state: ToggleState,
    },
    /// Export all Knobu configurations to a JSON backup file
    Backup { file: Option<PathBuf> },
    /// Restore Knobu configurations from a JSON backup file
    Restore { file: PathBuf },
    /// Pick a colour from the screen
    PickColor,
    /// Select a screen area and copy its text
    ExtractText,
    /// Open the clipboard history popup
    Clipboard,
    /// Paste current clipboard content as plain text
    PastePlain,
    /// Open the Command Bar quick launcher
    #[command(alias = "run")]
    CommandBar,
    /// Lock keyboard, mouse, and touchpad inputs for cleaning
    CleaningMode,
    /// Measure pixel dimensions and spacing on screen
    ScreenRuler,
    /// Spotlight pointer location on screen
    FindMouse,
    /// Open Notification Center or toast
    Notifications {
        #[arg(long, hide = true)]
        toast: Option<i64>,
    },
    /// List listening TCP/UDP ports
    Ports,
    /// Restore default OS shortcuts overridden by Knobu
    RestoreOsShortcuts,
    /// Query DNS records (A, AAAA, CNAME, MX, TXT)
    Dns {
        domain: String,
        #[arg(default_value = "A")]
        record_type: String,
        #[arg(long, default_value = "")]
        server: String,
    },
    /// Inspect SSL/TLS certificate expiry, issuer, and SANs
    SslCheck {
        host: String,
        #[arg(default_value_t = 443)]
        port: u16,
    },
    /// Calculate IPv4/IPv6 CIDR network range and usable hosts
    Cidr { prefix: String },
    /// Display active AWS caller identity (Account ID, ARN, UserId)
    AwsWhoami,
    /// List or switch the active AWS CLI profile
    AwsProfile { name: Option<String> },
    /// List or switch the active Kubernetes context
    KubeContext { name: Option<String> },
    /// Push or pull Knobu config backup to/from GitHub Gist
    GistSync {
        #[arg(value_enum, default_value_t = GistAction::Status)]
        action: GistAction,
    },
    /// List Docker containers status and ports
    Containers,
    /// Open the interactive Shortcut Guide overlay
    ShortcutGuide,
    /// Freeze screen for zoom & pen/arrow/box annotation
    Zoomit,
    /// Open the Quick Accent character picker popup
    QuickAccent,
    /// Switch or inspect desktop light/dark theme
    Theme {
        #[arg(value_enum, default_value_t = ThemeMode::Status)]
        mode: ThemeMode,
    },
    /// Launch a saved workspace app group (or list groups)
    Workspace { name: Option<String> },
    /// List configured automation rules
    Automations,
    /// Manually run an automation rule by name or ID
    RunAutomation { rule: String },
    /// Show local cron service status and list user cron jobs
    Cron,
    /// Add a new user cron job
    CronAdd {
        schedule: String,
        cmd: String,
        #[arg(long, default_value = "")]
        comment: String,
    },
    /// Toggle global default microphone mute
    MicMute,
    /// Cycle default audio output device
    AudioSwitch,
    /// List active application audio streams and volumes
    Streams,
    /// Pin/unpin the active window above others
    AlwaysOnTop,
    /// Open interactive FancyZones layout overlay
    Fancyzones,
    /// Snap active window to a FancyZones zone index
    Snap { zone: usize },
    /// Display live CPU, RAM, thermal, and network metrics
    Sysmon,
}

/// Parse `'90'` / `'90m'` -> 90, `'2h'` -> 120, `'1h30m'` -> 90 minutes.
pub fn parse_duration(text: &str) -> Result<u64, String> {
    let re = Regex::new(r"^(?:(\d+)h)?(?:(\d+)m?)?$").unwrap();
    let trimmed = text.trim().to_lowercase();
    let caps = re
        .captures(&trimmed)
        .ok_or_else(|| format!("not a duration: '{text}' (try 30m, 2h or 1h30m)"))?;
    if caps.get(1).is_none() && caps.get(2).is_none() {
        return Err(format!("not a duration: '{text}' (try 30m, 2h or 1h30m)"));
    }
    let hours: u64 = caps
        .get(1)
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(0);
    let mins: u64 = caps
        .get(2)
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(0);
    Ok(hours * 60 + mins)
}

fn cmd_awake(arg: &str) -> i32 {
    let mut data = config::load(None);
    let s = config::ensure_table(&mut data, "awake");
    let mut msg = match arg {
        "off" => {
            s.insert("enabled".into(), TomlValue::Boolean(false));
            "Awake is off.".to_string()
        }
        "on" => {
            s.insert("enabled".into(), TomlValue::Boolean(true));
            s.insert("mode".into(), TomlValue::String("indefinite".into()));
            "Keeping awake until you run `knobu awake off`.".to_string()
        }
        other => {
            let minutes = match parse_duration(other) {
                Ok(m) => m,
                Err(err) => {
                    eprintln!("error: {err}");
                    return 2;
                }
            };
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64();
            let until = now + (minutes as f64) * 60.0;
            s.insert("enabled".into(), TomlValue::Boolean(true));
            s.insert("mode".into(), TomlValue::String("timed".into()));
            s.insert("minutes".into(), TomlValue::Integer(minutes as i64));
            s.insert("until".into(), TomlValue::Float(until));
            let dt: DateTime<Local> = (UNIX_EPOCH + std::time::Duration::from_secs_f64(until)).into();
            format!("Keeping awake until {}.", dt.format("%-I:%M %p"))
        }
    };
    if let Err(err) = config::save(&data, None) {
        eprintln!("Failed to save config: {err}");
        return 1;
    }
    if !service::is_active() {
        msg.push_str(" (The Knobu service isn't running; start it with `knobu enable`.)");
    }
    service::reload();
    println!("{msg}");
    0
}

fn cmd_bypass(state: ToggleState) -> i32 {
    let mut data = config::load(None);
    let general = config::ensure_table(&mut data, "general");
    let current = config::get_bool(general, "bypass", false);
    let target = match state {
        ToggleState::On => true,
        ToggleState::Off => false,
        ToggleState::Toggle => !current,
        ToggleState::Status => {
            println!(
                "Bypass Mode: {}",
                if current {
                    "ON (hardware grabs and customizations bypassed)"
                } else {
                    "OFF (Knobu active)"
                }
            );
            return 0;
        }
    };
    general.insert("bypass".into(), TomlValue::Boolean(target));
    if let Err(err) = config::save(&data, None) {
        eprintln!("Failed to save config: {err}");
        return 1;
    }
    service::reload();
    println!(
        "Bypass Mode is now {}.",
        if target {
            "ON (hardware grabs and customizations bypassed)"
        } else {
            "OFF (Knobu active)"
        }
    );
    0
}

pub fn run() -> i32 {
    let cli = Cli::parse();
    match cli.command.unwrap_or(Command::Settings) {
        #[cfg(feature = "gui")]
        Command::Settings => crate::ui::run(),
        #[cfg(feature = "gui")]
        Command::CommandBar => crate::ui::run_command_bar(),
        #[cfg(feature = "gui")]
        Command::Clipboard => crate::ui::run_clipboard(),
        #[cfg(feature = "gui")]
        Command::Notifications { .. } => crate::ui::run_notifications(),
        #[cfg(feature = "gui")]
        Command::Fancyzones => crate::ui::run_fancyzones(),
        #[cfg(feature = "gui")]
        Command::ShortcutGuide => crate::ui::run_shortcut_guide(),
        #[cfg(feature = "gui")]
        Command::CleaningMode => crate::ui::run_cleaning_mode(),
        #[cfg(feature = "gui")]
        Command::QuickAccent => crate::ui::run_quick_accent(),
        #[cfg(feature = "gui")]
        Command::ScreenRuler => crate::ui::run_screen_ruler(),
        #[cfg(feature = "gui")]
        Command::Zoomit => crate::ui::run_zoomit(),
        Command::Daemon => {
            daemon::run_default();
            0
        }
        Command::Status => {
            println!(
                "service: {}, start at login: {}",
                if service::is_active() { "running" } else { "stopped" },
                if service::is_enabled() { "yes" } else { "no" }
            );
            0
        }
        Command::Enable => {
            service::set_autostart(true);
            service::start();
            println!("Knobu is running and will start at login.");
            0
        }
        Command::Disable => {
            service::uninstall_unit();
            println!("Knobu is stopped and removed from login.");
            0
        }
        Command::Awake { state } => cmd_awake(&state.to_lowercase()),
        Command::Bypass { state } => cmd_bypass(state),
        Command::Backup { file } => match config::export_json(file.as_deref(), None) {
            Ok(out) => {
                println!("Configuration backed up successfully to: {}", out.display());
                0
            }
            Err(err) => {
                eprintln!("Failed to backup configuration: {err}");
                1
            }
        },
        Command::Restore { file } => {
            if !file.exists() {
                eprintln!("Error: backup file not found: {}", file.display());
                return 1;
            }
            match config::import_json(&file, None) {
                Ok(_) => {
                    service::reload();
                    println!("Configuration successfully restored from: {}", file.display());
                    0
                }
                Err(err) => {
                    eprintln!("Failed to restore configuration: {err}");
                    1
                }
            }
        }
        Command::Ports => {
            for p in crate::modules::powertools::ports::list_listening_ports() {
                let pid_s = p.pid.map(|n| n.to_string()).unwrap_or_else(|| "-".into());
                println!("{:<4} {:<6} {:<24} {} (pid={pid_s})", p.proto, p.port, p.address, p.process);
            }
            0
        }
        Command::Dns {
            domain,
            record_type,
            server,
        } => match crate::modules::powertools::devops::query_dns(&domain, &record_type, &server) {
            Ok(records) => {
                println!("DNS {} records for {domain}:", record_type.to_uppercase());
                for r in records {
                    println!("  {:<32} {:<6} {:<32} (TTL {}s)", r.name, r.record_type, r.value, r.ttl);
                }
                0
            }
            Err(err) => {
                eprintln!("DNS lookup error: {err}");
                1
            }
        },
        Command::Cidr { prefix } => match crate::modules::powertools::devops::calculate_cidr(&prefix) {
            Ok(c) => {
                println!("CIDR Network: {}", c.cidr);
                println!("  Network Address:   {}", c.network_address);
                println!("  Netmask:           {}", c.netmask);
                println!("  Broadcast Address: {}", c.broadcast_address);
                println!("  Total IPs:         {}", c.total_ips);
                println!("  Usable Hosts:      {}", c.usable_hosts);
                println!("  Host Range:        {} -> {}", c.first_host, c.last_host);
                0
            }
            Err(err) => {
                eprintln!("CIDR calculation error: {err}");
                1
            }
        },
        Command::AwsWhoami => match crate::modules::powertools::devops::get_aws_caller_identity() {
            Ok(ident) => {
                println!("Active AWS Identity:");
                println!("  Account ID: {}", ident.get("Account").and_then(|v| v.as_str()).unwrap_or("-"));
                println!("  ARN:        {}", ident.get("Arn").and_then(|v| v.as_str()).unwrap_or("-"));
                println!("  UserId:     {}", ident.get("UserId").and_then(|v| v.as_str()).unwrap_or("-"));
                0
            }
            Err(err) => {
                eprintln!("AWS identity error: {err}");
                1
            }
        },
        Command::AwsProfile { name } => {
            use crate::modules::powertools::aws_cli;
            match name {
                None => {
                    let active = aws_cli::get_active_aws_profile();
                    for prof in aws_cli::load_aws_profiles(None) {
                        let mark = if prof.name == active { "*" } else { " " };
                        let reg = if prof.region.is_empty() {
                            String::new()
                        } else {
                            format!(" ({})", prof.region)
                        };
                        println!("{mark} {}{reg}", prof.name);
                    }
                    0
                }
                Some(target) => {
                    let reg = aws_cli::load_aws_profiles(None)
                        .into_iter()
                        .find(|p| p.name == target)
                        .map(|p| p.region)
                        .unwrap_or_default();
                    match aws_cli::set_active_aws_profile(&target, &reg) {
                        Ok(msg) => {
                            println!("{msg}");
                            0
                        }
                        Err(err) => {
                            eprintln!("{err}");
                            1
                        }
                    }
                }
            }
        }
        Command::KubeContext { name } => {
            use crate::modules::powertools::devops;
            match name {
                None => {
                    let (cur, all) = devops::get_kube_contexts();
                    if all.is_empty() {
                        println!("No kubectl contexts configured.");
                    }
                    for ctx in all {
                        println!("{} {ctx}", if ctx == cur { "*" } else { " " });
                    }
                    0
                }
                Some(target) => match devops::switch_kube_context(&target) {
                    Ok(msg) => {
                        println!("{msg}");
                        0
                    }
                    Err(err) => {
                        eprintln!("{err}");
                        1
                    }
                },
            }
        }
        Command::Containers => {
            let conts = crate::modules::powertools::devops::get_docker_containers();
            if conts.is_empty() {
                println!("No active Docker containers found (or Docker daemon not running).");
            } else {
                println!("{:<14} {:<20} {:<24} {:<16} PORTS", "CONTAINER ID", "NAME", "IMAGE", "STATUS");
                for c in conts {
                    println!(
                        "{:<14} {:<20} {:<24} {:<16} {}",
                        c.id,
                        &c.name[..c.name.len().min(19)],
                        &c.image[..c.image.len().min(23)],
                        &c.status[..c.status.len().min(15)],
                        c.ports
                    );
                }
            }
            0
        }
        Command::Cron => {
            use crate::modules::powertools::cron;
            let (active, msg) = cron::cron_service_status();
            println!("Cron service: {} ({msg})", if active { "running" } else { "inactive" });
            let jobs = cron::list_cron_jobs();
            if jobs.is_empty() {
                println!("No user cron jobs configured.");
            }
            for (idx, j) in jobs.iter().enumerate() {
                let st = if j.enabled { "ON " } else { "OFF" };
                let desc = if j.comment.is_empty() {
                    String::new()
                } else {
                    format!(" # {}", j.comment)
                };
                println!("  {}. [{st}] {:<15} {}{desc}", idx + 1, j.schedule, j.command);
            }
            0
        }
        Command::CronAdd {
            schedule,
            cmd,
            comment,
        } => match crate::modules::powertools::cron::add_cron_job(&schedule, &cmd, &comment) {
            Ok(msg) => {
                println!("{msg}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        Command::Sysmon => {
            let m = crate::modules::sysmon::collect_metrics(250);
            println!("CPU:     {:.1}% ({} cores)", m.cpu_percent, m.per_core.len());
            println!("Memory:  {:.2} / {:.2} GB ({:.1}%)", m.mem_used_gb, m.mem_total_gb, m.mem_percent);
            println!("Thermal: {:.1}°C", m.max_temp_c);
            println!("Network: ↓ {:.1} KB/s  ↑ {:.1} KB/s", m.net_rx_kbps, m.net_tx_kbps);
            println!("Power:   {}% ({})", m.battery_percent, if m.ac_online { "AC" } else { "Battery" });
            0
        }
        Command::Theme { mode } => {
            use crate::modules::powertools::theme;
            match mode {
                ThemeMode::Status => {
                    println!("Current desktop theme: {}", theme::get_theme());
                    0
                }
                m => {
                    let s = match m {
                        ThemeMode::Light => "light",
                        ThemeMode::Dark => "dark",
                        ThemeMode::Toggle => "toggle",
                        ThemeMode::Status => "status",
                    };
                    match theme::set_theme(s) {
                        Ok(msg) => {
                            println!("{msg}");
                            0
                        }
                        Err(err) => {
                            eprintln!("{err}");
                            1
                        }
                    }
                }
            }
        }
        Command::Workspace { name } => {
            use crate::modules::powertools::workspaces;
            match name {
                None => {
                    let groups = workspaces::load_workspaces(None);
                    if groups.is_empty() {
                        println!("No workspaces configured.");
                    }
                    for g in groups {
                        println!("{}: {}", g.name, g.commands.join(", "));
                    }
                    0
                }
                Some(n) => match workspaces::launch_workspace(&n, None) {
                    Ok(msg) => {
                        println!("{msg}");
                        0
                    }
                    Err(err) => {
                        eprintln!("{err}");
                        1
                    }
                },
            }
        }
        Command::MicMute => match crate::modules::sound::toggle_mic_mute() {
            Ok(msg) => {
                let _ = std::process::Command::new("notify-send")
                    .args(["-a", "Knobu", "-t", "2000", "Microphone", &msg])
                    .output();
                println!("{msg}");
                0
            }
            Err(err) => {
                eprintln!("{err}");
                1
            }
        },
        Command::AudioSwitch => match crate::modules::sound::cycle_output_sink() {
            Ok(msg) => {
                let _ = std::process::Command::new("notify-send")
                    .args(["-a", "Knobu", "-t", "2000", "Audio Output", &msg])
                    .output();
                println!("{msg}");
                0
            }
            Err(err) => {
                let _ = std::process::Command::new("notify-send")
                    .args(["-a", "Knobu", "-t", "2000", "Audio Output", &err])
                    .output();
                eprintln!("{err}");
                1
            }
        },
        Command::Streams => {
            let (sinks, _sources, streams) = crate::modules::sound::list_audio_state();
            println!("Output Devices:");
            for s in sinks {
                let mark = if s.is_default { "*" } else { " " };
                let muted = if s.muted { " MUTED" } else { "" };
                println!("  {mark} [{}] {} ({}%{muted})", s.id, s.name, s.volume);
            }
            println!("Application Streams:");
            if streams.is_empty() {
                println!("  (no active playback streams)");
            }
            for st in streams {
                let muted = if st.muted { " MUTED" } else { "" };
                println!("  [{}] {} — {}%{muted}", st.id, st.app_name, st.volume);
            }
            0
        }
        Command::GistSync { action } => {
            use crate::modules::cloud_backup;
            use std::io::Write;
            use std::process::{Command as Proc, Stdio};
            let cfg = cloud_backup::load_sync_config(None);
            match action {
                GistAction::Status => {
                    println!(
                        "GitHub User: {}",
                        if cfg.github_user.is_empty() { "(not verified)" } else { &cfg.github_user }
                    );
                    println!(
                        "Gist ID:     {}",
                        if cfg.gist_id.is_empty() { "(not set)" } else { &cfg.gist_id }
                    );
                    println!(
                        "Auto-sync:   {} (interval: {}m)",
                        if cfg.auto_sync_on_change { "ON" } else { "OFF" },
                        cfg.sync_interval_minutes
                    );
                    0
                }
                GistAction::Push => {
                    if cfg.github_token.is_empty() {
                        eprintln!("GitHub token not configured in cloud_sync.json.");
                        return 1;
                    }
                    let bundle = cloud_backup::build_backup_bundle(None);
                    let content = serde_json::to_string_pretty(&bundle).unwrap_or_default();
                    let payload = serde_json::json!({
                        "description": "Knobu configuration backup",
                        "public": false,
                        "files": {
                            cloud_backup::BACKUP_FILENAME: { "content": content }
                        }
                    });
                    let (method, url) = if cfg.gist_id.is_empty() {
                        ("POST", "https://api.github.com/gists".to_string())
                    } else {
                        ("PATCH", format!("https://api.github.com/gists/{}", cfg.gist_id))
                    };
                    // Pass auth header via curl config on stdin so token never appears in argv.
                    let curl_cfg = format!(
                        "header = \"Authorization: Bearer {}\"\nheader = \"Accept: application/vnd.github+json\"\nurl = \"{}\"\n",
                        cfg.github_token, url
                    );
                    let body_str = payload.to_string();
                    let tmp_body = std::env::temp_dir().join(format!("knobu-gist-{}.json", std::process::id()));
                    let _ = std::fs::write(&tmp_body, body_str);
                    let out = Proc::new("curl")
                        .args(["-sS", "-X", method, "-K", "-", "--data-binary", &format!("@{}", tmp_body.display())])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped())
                        .spawn()
                        .and_then(|mut child| {
                            if let Some(mut stdin) = child.stdin.take() {
                                let _ = stdin.write_all(curl_cfg.as_bytes());
                            }
                            child.wait_with_output()
                        });
                    let _ = std::fs::remove_file(&tmp_body);
                    match out {
                        Ok(o) if o.status.success() => {
                            println!("Pushed backup bundle to GitHub Gist.");
                            0
                        }
                        _ => {
                            eprintln!("Failed to push backup to GitHub Gist.");
                            1
                        }
                    }
                }
                GistAction::Pull => {
                    if cfg.github_token.is_empty() || cfg.gist_id.is_empty() {
                        eprintln!("GitHub token or Gist ID not configured in cloud_sync.json.");
                        return 1;
                    }
                    let curl_cfg = format!(
                        "header = \"Authorization: Bearer {}\"\nheader = \"Accept: application/vnd.github+json\"\nurl = \"https://api.github.com/gists/{}\"\n",
                        cfg.github_token, cfg.gist_id
                    );
                    let out = Proc::new("curl")
                        .args(["-sS", "-K", "-"])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped())
                        .spawn()
                        .and_then(|mut child| {
                            if let Some(mut stdin) = child.stdin.take() {
                                let _ = stdin.write_all(curl_cfg.as_bytes());
                            }
                            child.wait_with_output()
                        });
                    match out {
                        Ok(o) if o.status.success() => {
                            let ok_parse = serde_json::from_slice::<serde_json::Value>(&o.stdout)
                                .ok()
                                .and_then(|v| {
                                    v["files"][cloud_backup::BACKUP_FILENAME]["content"]
                                        .as_str()
                                        .map(String::from)
                                })
                                .and_then(|txt| serde_json::from_str::<serde_json::Value>(&txt).ok());
                            if let Some(bundle) = ok_parse {
                                let tmp = std::env::temp_dir().join(format!("knobu-restore-{}.json", std::process::id()));
                                if std::fs::write(&tmp, serde_json::to_string_pretty(&bundle["config"]).unwrap_or_default()).is_ok() {
                                    let res = config::import_json(&tmp, None);
                                    let _ = std::fs::remove_file(&tmp);
                                    if res.is_ok() {
                                        service::reload();
                                        println!("Pulled and restored config from GitHub Gist.");
                                        return 0;
                                    }
                                }
                            }
                            eprintln!("Backup payload missing or invalid in Gist.");
                            1
                        }
                        _ => {
                            eprintln!("Failed to pull backup from GitHub Gist.");
                            1
                        }
                    }
                }
            }
        }
        Command::Automations => {
            let rules = crate::modules::automation::load_rules(None);
            if rules.is_empty() {
                println!("No automation rules configured.");
            }
            for r in rules {
                let st = if r.enabled { "ON" } else { "OFF" };
                println!("[{st}] {} | {} | When {}={}", r.id, r.name, r.trigger_type, r.trigger_value);
            }
            0
        }
        Command::RunAutomation { rule } => {
            let rules = crate::modules::automation::load_rules(None);
            let q = rule.trim().to_lowercase();
            let Some(target) = rules
                .into_iter()
                .find(|r| r.id.to_lowercase() == q || r.name.to_lowercase() == q)
            else {
                eprintln!("Automation rule not found: {rule}");
                return 1;
            };
            match crate::modules::automation::run_rule_now(&target) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(err) => {
                    eprintln!("{err}");
                    1
                }
            }
        }
        Command::SslCheck { host, port } => {
            use std::process::{Command as Proc, Stdio};
            let (target_host, target_port) = match host.split_once(':') {
                Some((h, p)) if !host.starts_with('[') => {
                    (h.to_string(), p.parse::<u16>().unwrap_or(port))
                }
                _ => (host, port),
            };
            let connect = format!("{target_host}:{target_port}");
            let s_client = Proc::new("openssl")
                .args(["s_client", "-servername", &target_host, "-connect", &connect])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            let result = match s_client {
                Ok(mut child) => {
                    let stdout = child.stdout.take();
                    let out = stdout.and_then(|pipe| {
                        Proc::new("openssl")
                            .args(["x509", "-noout", "-issuer", "-dates"])
                            .stdin(Stdio::from(pipe))
                            .output()
                            .ok()
                    });
                    let _ = child.wait();
                    out
                }
                Err(_) => None,
            };
            match result {
                Some(o) if o.status.success() && !o.stdout.is_empty() => {
                    println!("SSL Certificate for {connect}:");
                    for line in String::from_utf8_lossy(&o.stdout).lines() {
                        println!("  {line}");
                    }
                    0
                }
                _ => {
                    eprintln!("SSL certificate check failed for {connect} (requires openssl).");
                    1
                }
            }
        }
        Command::PickColor => {
            let out = std::process::Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "org.gnome.Shell.Screenshot",
                    "--object-path",
                    "/org/gnome/Shell/Screenshot",
                    "--method",
                    "org.gnome.Shell.Screenshot.PickColor",
                ])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    println!("{}", String::from_utf8_lossy(&o.stdout).trim());
                    0
                }
                _ => {
                    eprintln!("Native color picker unavailable (requires GNOME Shell Screenshot D-Bus).");
                    1
                }
            }
        }
        Command::ExtractText => {
            use std::io::Write;
            use std::process::{Command as Proc, Stdio};
            let tmp = std::env::temp_dir().join(format!("knobu-ocr-{}.png", std::process::id()));
            let ok_cap = Proc::new("grim").arg(&tmp).status().map(|s| s.success()).unwrap_or(false);
            if !ok_cap {
                eprintln!("Screen capture failed (requires grim on Wayland).");
                return 1;
            }
            let ocr = Proc::new("tesseract").arg(&tmp).arg("stdout").output();
            let _ = std::fs::remove_file(&tmp);
            let Ok(out) = ocr else {
                eprintln!("OCR failed (requires tesseract).");
                return 1;
            };
            if !out.status.success() {
                eprintln!("{}", String::from_utf8_lossy(&out.stderr).trim());
                return 1;
            }
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            for (bin, args) in [("wl-copy", &[][..]), ("xclip", &["-selection", "clipboard"][..])] {
                if let Ok(mut child) = Proc::new(bin).args(args).stdin(Stdio::piped()).spawn() {
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(text.as_bytes());
                    }
                    if child.wait().map(|s| s.success()).unwrap_or(false) {
                        break;
                    }
                }
            }
            println!("{text}");
            0
        }
        Command::FindMouse => {
            let _ = std::process::Command::new("gsettings")
                .args(["set", "org.gnome.desktop.interface", "locate-pointer", "true"])
                .output();
            println!("Find My Mouse enabled — press Ctrl to spotlight pointer.");
            0
        }
        Command::PastePlain => {
            use std::io::Write;
            use std::process::{Command as Proc, Stdio};
            let raw = Proc::new("wl-paste")
                .arg("--no-newline")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .or_else(|| {
                    Proc::new("xclip")
                        .args(["-o", "-selection", "clipboard"])
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                })
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string());
            let Some(text) = raw else {
                eprintln!("No clipboard text found (requires wl-paste or xclip).");
                return 1;
            };
            let plain = crate::modules::clipboard::transforms::strip_html(&text);
            let mut copied = false;
            for (bin, args) in [("wl-copy", &[][..]), ("xclip", &["-selection", "clipboard"][..])] {
                if let Ok(mut child) = Proc::new(bin)
                    .args(args)
                    .stdin(Stdio::piped())
                    .spawn()
                {
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(plain.as_bytes());
                    }
                    if child.wait().map(|s| s.success()).unwrap_or(false) {
                        copied = true;
                        break;
                    }
                }
            }
            if copied {
                println!("Copied plain text to clipboard.");
                0
            } else {
                eprintln!("Failed to write plain text to clipboard (requires wl-copy or xclip).");
                1
            }
        }
        Command::AlwaysOnTop => {
            let out = std::process::Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "org.knobu.WindowBridge",
                    "--object-path",
                    "/org/knobu/WindowBridge",
                    "--method",
                    "org.knobu.WindowBridge.ToggleAlwaysOnTop",
                ])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    println!("Toggled Always on Top.");
                    0
                }
                _ => {
                    eprintln!("GNOME Window Bridge D-Bus service (org.knobu.WindowBridge) is not active.");
                    1
                }
            }
        }
        Command::Snap { zone } => {
            let data = config::load(None);
            let win_tbl = data.get("windows").and_then(|v| v.as_table());
            let preset = win_tbl
                .map(|t| config::get_str(t, "zone_preset", "2col"))
                .unwrap_or("2col");
            let gap = win_tbl.map(|t| config::get_i64(t, "zone_gap", 8) as i32).unwrap_or(8);
            let zones = crate::modules::windows::compute_zones(preset, 1920, 1080, gap, 0, 0);
            let Some(rect) = zones.get(zone) else {
                eprintln!("Zone index {zone} out of range for preset '{preset}' (0..{}).", zones.len());
                return 1;
            };
            let out = std::process::Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "org.knobu.WindowBridge",
                    "--object-path",
                    "/org/knobu/WindowBridge",
                    "--method",
                    "org.knobu.WindowBridge.MoveResizeActive",
                    &rect.x.to_string(),
                    &rect.y.to_string(),
                    &rect.width.to_string(),
                    &rect.height.to_string(),
                ])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    println!("Snapped active window to zone {zone} ({}x{} at {},{}).", rect.width, rect.height, rect.x, rect.y);
                    0
                }
                _ => {
                    eprintln!("GNOME Window Bridge D-Bus service (org.knobu.WindowBridge) is not active.");
                    1
                }
            }
        }
        Command::RestoreOsShortcuts => {
            let out = std::process::Command::new("gsettings")
                .args(["reset", "org.gnome.desktop.wm.keybindings", "activate-window-menu"])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    println!("Restored default OS shortcuts (GNOME activate-window-menu).");
                    0
                }
                _ => {
                    eprintln!("No supported desktop shortcut backend succeeded.");
                    1
                }
            }
        }
        #[cfg(not(feature = "gui"))]
        cmd => {
            eprintln!("GUI subcommand {cmd:?} requires building with --features gui.");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_durations() {
        assert_eq!(parse_duration("90").unwrap(), 90);
        assert_eq!(parse_duration("90m").unwrap(), 90);
        assert_eq!(parse_duration("2h").unwrap(), 120);
        assert_eq!(parse_duration("1h30m").unwrap(), 90);
        assert_eq!(parse_duration(" 1H15M ").unwrap(), 75);
        assert!(parse_duration("").is_err());
        assert!(parse_duration("abc").is_err());
    }
}
