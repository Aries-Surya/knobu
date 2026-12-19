//! Per-App Volume Mixer & Sound Suite (Milestone 2): PipeWire/`wpctl` helpers and daemon monitor.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use regex::Regex;
use toml::{Table, Value as TomlValue};

use crate::config;
use crate::daemon::KnobuModule;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: i32,
    pub name: String,
    pub volume: i32,
    pub muted: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioStream {
    pub id: i32,
    pub app_name: String,
    pub volume: i32,
    pub muted: bool,
}

pub fn defaults() -> Table {
    let mut t = Table::new();
    t.insert("enabled".into(), TomlValue::Boolean(true));
    t.insert("bypass".into(), TomlValue::Boolean(false));
    t.insert("mic_mute_hotkey".into(), TomlValue::String("super+shift+a".into()));
    t.insert("switch_output_hotkey".into(), TomlValue::String("super+shift+o".into()));
    t.insert("auto_lower_on_disconnect".into(), TomlValue::Boolean(true));
    t.insert("safe_speaker_volume".into(), TomlValue::Integer(35));
    t.insert("block_bt_music_autostart".into(), TomlValue::Boolean(false));
    t.insert(
        "blocked_music_apps".into(),
        TomlValue::Array(
            ["spotify", "rhythmbox", "vlc"]
                .into_iter()
                .map(|s| TomlValue::String(s.into()))
                .collect(),
        ),
    );
    t
}

fn run_wpctl(args: &[&str]) -> Option<String> {
    let out = Command::new("wpctl").args(args).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        None
    }
}

fn vol_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[vol:\s*([\d.]+)(\s+MUTED)?\]").unwrap())
}

fn dev_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(\*)?\s*(\d+)\.\s+(.+?)\s*(\[vol:.*\])?$").unwrap())
}

fn stream_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(\d+)\.\s+(.+)$").unwrap())
}

fn num_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"([\d.]+)").unwrap())
}

fn parse_vol(rest: &str) -> (i32, bool) {
    if let Some(cap) = vol_regex().captures(rest) {
        let v = cap[1].parse::<f64>().unwrap_or(1.0);
        return ((v * 100.0).round() as i32, cap.get(2).is_some());
    }
    (100, false)
}

pub fn clamp_volume(percent: i32) -> i32 {
    percent.clamp(0, 150)
}

pub fn parse_wpctl_status(text: &str) -> (Vec<AudioDevice>, Vec<AudioDevice>, Vec<AudioStream>) {
    let dev_re = dev_regex();
    let stream_re = stream_regex();

    let mut sinks = Vec::new();
    let mut sources = Vec::new();
    let mut streams = Vec::new();
    let mut section = "";
    let mut subsection = "";

    for raw in text.lines() {
        let clean = raw
            .replace("├─", "")
            .replace('│', "")
            .replace("└─", "");
        let clean = clean.trim();
        if matches!(clean, "Audio" | "Video" | "Settings") {
            section = if clean == "Audio" { "Audio" } else { "" };
            subsection = "";
            continue;
        }
        if section != "Audio" {
            continue;
        }
        if clean.starts_with("Sinks:") {
            subsection = "Sinks";
            continue;
        }
        if clean.starts_with("Sources:") {
            subsection = "Sources";
            continue;
        }
        if clean.starts_with("Streams:") {
            subsection = "Streams";
            continue;
        }
        if clean.starts_with("Devices:") || clean.starts_with("Filters:") {
            subsection = "";
            continue;
        }

        match subsection {
            "Sinks" | "Sources" => {
                if let Some(cap) = dev_re.captures(clean) {
                    let is_default = cap.get(1).is_some();
                    let id = cap[2].parse().unwrap_or(0);
                    let name = cap[3].trim().to_string();
                    let (volume, muted) = parse_vol(cap.get(4).map(|m| m.as_str()).unwrap_or(""));
                    let dev = AudioDevice {
                        id,
                        name,
                        volume,
                        muted,
                        is_default,
                    };
                    if subsection == "Sinks" {
                        sinks.push(dev);
                    } else {
                        sources.push(dev);
                    }
                }
            }
            "Streams" if !clean.contains('>') => {
                if let Some(cap) = stream_re.captures(clean) {
                    streams.push(AudioStream {
                        id: cap[1].parse().unwrap_or(0),
                        app_name: cap[2].trim().to_string(),
                        volume: 100,
                        muted: false,
                    });
                }
            }
            _ => {}
        }
    }
    (sinks, sources, streams)
}

pub fn get_node_volume(target: &str) -> (i32, bool) {
    let Some(out) = run_wpctl(&["get-volume", target]) else {
        return (100, false);
    };
    let vol = num_regex()
        .captures(&out)
        .and_then(|c| c[1].parse::<f64>().ok())
        .map(|v| (v * 100.0).round() as i32)
        .unwrap_or(100);
    (vol, out.contains("MUTED"))
}

pub fn get_mic_status() -> (i32, bool) {
    get_node_volume("@DEFAULT_AUDIO_SOURCE@")
}

pub fn list_sinks() -> Vec<AudioDevice> {
    let Some(out) = run_wpctl(&["status"]) else {
        return Vec::new();
    };
    parse_wpctl_status(&out).0
}

pub fn list_audio_state() -> (Vec<AudioDevice>, Vec<AudioDevice>, Vec<AudioStream>) {
    let Some(out) = run_wpctl(&["status"]) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let (sinks, sources, raw_streams) = parse_wpctl_status(&out);
    let streams = raw_streams
        .into_iter()
        .map(|st| {
            let id = st.id.to_string();
            let (volume, muted) = get_node_volume(&id);
            AudioStream { volume, muted, ..st }
        })
        .collect();
    (sinks, sources, streams)
}

pub fn set_stream_volume(node_id: i32, percent: i32) -> Result<String, String> {
    let pct = clamp_volume(percent);
    let id = node_id.to_string();
    let vol = format!("{pct}%");
    run_wpctl(&["set-volume", "-l", "1.5", &id, &vol])
        .ok_or_else(|| format!("wpctl failed to set stream {node_id} volume"))?;
    Ok(format!("Set stream {node_id} volume to {pct}%"))
}

pub fn set_sink_volume(target: &str, percent: i32) -> Result<String, String> {
    let pct = clamp_volume(percent);
    let vol = format!("{pct}%");
    run_wpctl(&["set-volume", "-l", "1.5", target, &vol])
        .ok_or_else(|| format!("wpctl failed to set volume for {target}"))?;
    Ok(format!("Set {target} volume to {pct}%"))
}

pub fn toggle_stream_mute(node_id: i32) -> Result<String, String> {
    let id = node_id.to_string();
    run_wpctl(&["set-mute", &id, "toggle"])
        .ok_or_else(|| format!("wpctl failed to toggle mute for stream {node_id}"))?;
    Ok(format!("Toggled mute for stream {node_id}"))
}

pub fn toggle_mic_mute() -> Result<String, String> {
    run_wpctl(&["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
        .ok_or_else(|| "wpctl failed to toggle microphone mute".to_string())?;
    let (_vol, muted) = get_mic_status();
    Ok(if muted {
        "Microphone Muted".into()
    } else {
        "Microphone Unmuted".into()
    })
}

pub fn set_default_sink(sink_id: i32) -> Result<String, String> {
    let id = sink_id.to_string();
    run_wpctl(&["set-default", &id])
        .ok_or_else(|| format!("wpctl failed to switch default output to sink {sink_id}"))?;
    Ok(format!("Switched default output to sink {sink_id}"))
}

fn next_sink_index(sinks: &[AudioDevice]) -> Option<usize> {
    if sinks.len() < 2 {
        return None;
    }
    let cur = sinks.iter().position(|s| s.is_default).unwrap_or(0);
    Some((cur + 1) % sinks.len())
}

pub fn cycle_output_sink() -> Result<String, String> {
    let sinks = list_sinks();
    let Some(idx) = next_sink_index(&sinks) else {
        let name = sinks.first().map(|s| s.name.as_str()).unwrap_or("None");
        return Err(format!("Only one output device available ({name})."));
    };
    let next = &sinks[idx];
    set_default_sink(next.id)?;
    Ok(format!("Output switched to {}.", next.name))
}

fn is_headphone_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["headphone", "bluetooth", "bluez", "buds", "airpods"]
        .iter()
        .any(|k| lower.contains(k))
}

fn is_speaker_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["speaker", "built-in", "analog"]
        .iter()
        .any(|k| lower.contains(k))
}

fn is_headphone_to_speaker(prev: &str, cur: &str) -> bool {
    !prev.is_empty() && !cur.is_empty() && prev != cur && is_headphone_name(prev) && is_speaker_name(cur)
}

fn notify(title: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["-a", "Knobu", "-t", "2500", title, body])
        .output();
}

pub struct SoundSuiteModule {
    auto_lower_on_disconnect: bool,
    safe_speaker_volume: i32,
    block_bt_music_autostart: bool,
    blocked_music_apps: Vec<String>,
}

impl SoundSuiteModule {
    pub fn from_settings(settings: &Table) -> Self {
        let blocked_music_apps = settings
            .get("blocked_music_apps")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim().to_lowercase()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_else(|| vec!["spotify".into(), "rhythmbox".into(), "vlc".into()]);

        Self {
            auto_lower_on_disconnect: config::get_bool(settings, "auto_lower_on_disconnect", true),
            safe_speaker_volume: clamp_volume(config::get_i64(settings, "safe_speaker_volume", 35) as i32),
            block_bt_music_autostart: config::get_bool(settings, "block_bt_music_autostart", false),
            blocked_music_apps,
        }
    }
}

impl KnobuModule for SoundSuiteModule {
    fn id(&self) -> &'static str {
        "sound"
    }

    fn run(&self, stop: Arc<AtomicBool>) {
        let mut prev_default = list_sinks()
            .into_iter()
            .find(|s| s.is_default)
            .map(|s| s.name)
            .unwrap_or_default();

        while !stop.load(Ordering::SeqCst) {
            for _ in 0..16 {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                thread::sleep(Duration::from_millis(250));
            }
            let cur_default = list_sinks()
                .into_iter()
                .find(|s| s.is_default)
                .map(|s| s.name)
                .unwrap_or_default();
            if cur_default.is_empty() || cur_default == prev_default {
                continue;
            }

            if self.auto_lower_on_disconnect && is_headphone_to_speaker(&prev_default, &cur_default) {
                let _ = set_sink_volume("@DEFAULT_AUDIO_SINK@", self.safe_speaker_volume);
                tracing::info!(
                    module = "sound",
                    safe_vol = self.safe_speaker_volume,
                    "headphones disconnected; lowered speaker volume"
                );
                notify(
                    "Sound Safety",
                    &format!(
                        "Headphones disconnected; speaker volume lowered to {}%",
                        self.safe_speaker_volume
                    ),
                );
            }

            if self.block_bt_music_autostart
                && !is_headphone_name(&prev_default)
                && is_headphone_name(&cur_default)
            {
                for app in &self.blocked_music_apps {
                    if let Ok(st) = Command::new("pkill").args(["-x", app]).status() {
                        if st.success() {
                            tracing::info!(module = "sound", app = %app, "blocked BT music autostart");
                            notify("Music App Blocker", &format!("Stopped {app} on Bluetooth reconnect"));
                        }
                    }
                }
            }

            prev_default = cur_default;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
PipeWire 'pipewire-0' [1.6.2]
Audio
 ├─ Devices:
 │      52. Built-in Audio                      [alsa]
 ├─ Sinks:
 │  *   57. Built-in Audio Analog Stereo        [vol: 0.75]
 │      61. WH-1000XM5 Bluetooth                [vol: 0.50 MUTED]
 ├─ Sources:
 │  *   58. Built-in Audio Analog Stereo        [vol: 0.32]
 ├─ Filters:
 └─ Streams:
        84. Chromium
             78. output_FR       > ALC3204 Analog:playback_FR [active]
        92. Spotify
             93. output_FL       > ALC3204 Analog:playback_FL [active]
Video
";

    #[test]
    fn parses_wpctl_status_output() {
        let (sinks, sources, streams) = parse_wpctl_status(SAMPLE);
        assert_eq!(sinks.len(), 2);
        assert!(sinks[0].is_default);
        assert_eq!(sinks[0].id, 57);
        assert_eq!(sinks[0].volume, 75);
        assert!(!sinks[0].muted);
        assert_eq!(sinks[1].id, 61);
        assert!(sinks[1].muted);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].volume, 32);
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].app_name, "Chromium");
        assert_eq!(streams[1].app_name, "Spotify");
    }

    #[test]
    fn clamps_stream_volume_boost() {
        assert_eq!(clamp_volume(-10), 0);
        assert_eq!(clamp_volume(85), 85);
        assert_eq!(clamp_volume(150), 150);
        assert_eq!(clamp_volume(250), 150);
    }

    #[test]
    fn detects_headphone_to_speaker_transition() {
        assert!(is_headphone_to_speaker(
            "WH-1000XM5 Bluetooth",
            "Built-in Audio Speaker"
        ));
        assert!(!is_headphone_to_speaker(
            "Built-in Audio Speaker",
            "WH-1000XM5 Bluetooth"
        ));
        assert!(!is_headphone_to_speaker(
            "Built-in Audio Speaker",
            "Built-in Audio Speaker"
        ));
    }

    #[test]
    fn cycles_output_sink_index() {
        let (sinks, _, _) = parse_wpctl_status(SAMPLE);
        assert_eq!(next_sink_index(&sinks), Some(1));
        assert_eq!(next_sink_index(&sinks[..1]), None);
    }
}
