//! Per-App Volume Mixer & Sound Suite (Milestone 2): PipeWire/`wpctl` helpers.

use std::process::Command;

use regex::Regex;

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

fn run_wpctl(args: &[&str]) -> Option<String> {
    let out = Command::new("wpctl").args(args).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        None
    }
}

fn parse_vol(rest: &str) -> (i32, bool) {
    let re = Regex::new(r"\[vol:\s*([\d.]+)(\s+MUTED)?\]").unwrap();
    if let Some(cap) = re.captures(rest) {
        let v = cap[1].parse::<f64>().unwrap_or(1.0);
        return ((v * 100.0).round() as i32, cap.get(2).is_some());
    }
    (100, false)
}

pub fn parse_wpctl_status(text: &str) -> (Vec<AudioDevice>, Vec<AudioDevice>, Vec<AudioStream>) {
    let dev_re = Regex::new(r"^(\*)?\s*(\d+)\.\s+(.+?)\s*(\[vol:.*\])?$").unwrap();
    let stream_re = Regex::new(r"^(\d+)\.\s+(.+)$").unwrap();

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

pub fn get_node_volume(node_id: i32) -> (i32, bool) {
    let id = node_id.to_string();
    let Some(out) = run_wpctl(&["get-volume", &id]) else {
        return (100, false);
    };
    let re = Regex::new(r"([\d.]+)").unwrap();
    let vol = re
        .captures(&out)
        .and_then(|c| c[1].parse::<f64>().ok())
        .map(|v| (v * 100.0).round() as i32)
        .unwrap_or(100);
    (vol, out.contains("MUTED"))
}

pub fn list_audio_state() -> (Vec<AudioDevice>, Vec<AudioDevice>, Vec<AudioStream>) {
    let Some(out) = run_wpctl(&["status"]) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let (sinks, sources, raw_streams) = parse_wpctl_status(&out);
    let streams = raw_streams
        .into_iter()
        .map(|st| {
            let (volume, muted) = get_node_volume(st.id);
            AudioStream { volume, muted, ..st }
        })
        .collect();
    (sinks, sources, streams)
}

pub fn toggle_mic_mute() -> Result<String, String> {
    run_wpctl(&["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
        .ok_or_else(|| "wpctl failed to toggle microphone mute".to_string())?;
    Ok("Toggled microphone mute.".into())
}

pub fn cycle_output_sink() -> Result<String, String> {
    let (sinks, _, _) = list_audio_state();
    if sinks.len() < 2 {
        return Err("Need at least 2 audio output devices to cycle.".into());
    }
    let cur = sinks.iter().position(|s| s.is_default).unwrap_or(0);
    let next = &sinks[(cur + 1) % sinks.len()];
    let id = next.id.to_string();
    run_wpctl(&["set-default", &id])
        .ok_or_else(|| "wpctl failed to switch output sink".to_string())?;
    Ok(format!("Switched audio output to {}.", next.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_status_output() {
        let sample = "\
Audio
 ├─ Sinks:
 │  *   47. Built-in Audio Analog Stereo [vol: 0.65]
 │      52. HDMI Output [vol: 0.40 MUTED]
 ├─ Sources:
 │  *   48. Built-in Mic [vol: 0.80]
 ├─ Streams:
        84. Chromium
            85. output_FL > Built-in Audio:playback_FL [active]
Video
";
        let (sinks, sources, streams) = parse_wpctl_status(sample);
        assert_eq!(sinks.len(), 2);
        assert!(sinks[0].is_default);
        assert_eq!(sinks[0].volume, 65);
        assert!(sinks[1].muted);
        assert_eq!(sources.len(), 1);
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0].app_name, "Chromium");
    }
}
