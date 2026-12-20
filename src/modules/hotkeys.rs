//! Global `evdev` hotkey listener wired directly to configured shortcuts in `config.toml`.
//! Listens passively to physical keyboards (never hijacks keyboard input) and triggers
//! Knobu shortcuts + passive `Ctrl+C`/`Ctrl+X` clipboard capture.

use std::collections::{HashMap, HashSet};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use evdev::{Device, EventSummary, KeyCode};
use toml::{Table, Value as TomlValue};

use crate::config;
use crate::daemon::KnobuModule;
use crate::system;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: KeyCode,
}

#[derive(Debug, Clone)]
struct Binding {
    spec: HotkeySpec,
    args: &'static [&'static str],
}

pub fn defaults() -> Table {
    let mut t = Table::new();
    t.insert("enabled".into(), TomlValue::Boolean(true));
    t.insert("bypass".into(), TomlValue::Boolean(false));
    t
}

/// Parse a hotkey string like `"alt+space"`, `"super+shift+a"`, `"super+alt+left"`.
pub fn parse_hotkey(raw: &str) -> Option<HotkeySpec> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key: Option<KeyCode> = None;

    for part in raw.split('+').map(|s| s.trim().to_lowercase()) {
        if part.is_empty() {
            continue;
        }
        match part.as_str() {
            "ctrl" | "control" | "primary" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "super" | "meta" | "win" => super_key = true,
            other => key = parse_key(other),
        }
    }
    Some(HotkeySpec {
        ctrl,
        alt,
        shift,
        super_key,
        key: key?,
    })
}

fn parse_key(name: &str) -> Option<KeyCode> {
    Some(match name {
        "space" => KeyCode::KEY_SPACE,
        "enter" | "return" => KeyCode::KEY_ENTER,
        "tab" => KeyCode::KEY_TAB,
        "esc" | "escape" => KeyCode::KEY_ESC,
        "grave" | "`" => KeyCode::KEY_GRAVE,
        "slash" | "/" | "?" => KeyCode::KEY_SLASH,
        "left" => KeyCode::KEY_LEFT,
        "right" => KeyCode::KEY_RIGHT,
        "up" => KeyCode::KEY_UP,
        "down" => KeyCode::KEY_DOWN,
        "a" => KeyCode::KEY_A, "b" => KeyCode::KEY_B, "c" => KeyCode::KEY_C, "d" => KeyCode::KEY_D,
        "e" => KeyCode::KEY_E, "f" => KeyCode::KEY_F, "g" => KeyCode::KEY_G, "h" => KeyCode::KEY_H,
        "i" => KeyCode::KEY_I, "j" => KeyCode::KEY_J, "k" => KeyCode::KEY_K, "l" => KeyCode::KEY_L,
        "m" => KeyCode::KEY_M, "n" => KeyCode::KEY_N, "o" => KeyCode::KEY_O, "p" => KeyCode::KEY_P,
        "q" => KeyCode::KEY_Q, "r" => KeyCode::KEY_R, "s" => KeyCode::KEY_S, "t" => KeyCode::KEY_T,
        "u" => KeyCode::KEY_U, "v" => KeyCode::KEY_V, "w" => KeyCode::KEY_W, "x" => KeyCode::KEY_X,
        "y" => KeyCode::KEY_Y, "z" => KeyCode::KEY_Z,
        "0" => KeyCode::KEY_0, "1" => KeyCode::KEY_1, "2" => KeyCode::KEY_2, "3" => KeyCode::KEY_3,
        "4" => KeyCode::KEY_4, "5" => KeyCode::KEY_5, "6" => KeyCode::KEY_6, "7" => KeyCode::KEY_7,
        "8" => KeyCode::KEY_8, "9" => KeyCode::KEY_9,
        _ => return None,
    })
}

fn load_bindings() -> Vec<Binding> {
    let data = config::load(None);
    let get = |section: &str, key: &str, default: &str| -> String {
        data.get(section)
            .and_then(|v| v.as_table())
            .map(|t| config::get_str(t, key, default).to_string())
            .unwrap_or_else(|| default.to_string())
    };
    let is_on = |section: &str| -> bool {
        data.get(section)
            .and_then(|v| v.as_table())
            .map(|t| config::get_bool(t, "enabled", true) && !config::get_bool(t, "bypass", false))
            .unwrap_or(true)
    };

    let entries: &[(&str, &str, &str, &[&str])] = &[
        ("commandbar", "hotkey", "alt+space", &["command-bar"]),
        ("clipboard", "hotkey", "super+v", &["clipboard"]),
        ("clipboard", "plain_hotkey", "super+shift+v", &["paste-plain"]),
        ("sound", "mic_mute_hotkey", "super+shift+a", &["mic-mute"]),
        ("sound", "switch_output_hotkey", "super+shift+o", &["audio-switch"]),
        ("windows", "always_on_top_hotkey", "super+alt+t", &["always-on-top"]),
        ("windows", "fancyzones_hotkey", "super+shift+grave", &["fancyzones"]),
        ("mouse", "find_my_mouse_hotkey", "super+alt+f", &["find-mouse"]),
        ("powertools", "hotkey", "super+alt+k", &["cleaning-mode"]),
        ("powertools", "ruler_hotkey", "super+shift+m", &["screen-ruler"]),
        ("powertools", "shortcut_guide_hotkey", "super+shift+slash", &["shortcut-guide"]),
        ("powertools", "zoomit_hotkey", "super+alt+z", &["zoomit"]),
        ("colorpicker", "hotkey", "super+shift+c", &["pick-color"]),
        ("textextractor", "hotkey", "super+shift+t", &["extract-text"]),
    ];

    let mut bindings = Vec::new();
    for &(section, key, default, args) in entries {
        if !is_on(section) {
            continue;
        }
        let raw = get(section, key, default);
        if raw.trim().is_empty() {
            continue;
        }
        if let Some(spec) = parse_hotkey(&raw) {
            bindings.push(Binding { spec, args });
        }
    }
    bindings
}

fn toggle_or_spawn(args: &[&str], active: &mut HashMap<&'static str, Child>, key: &'static str) {
    let toggleable = matches!(key, "command-bar" | "clipboard" | "fancyzones" | "shortcut-guide");
    if toggleable {
        if let Some(mut child) = active.remove(key) {
            if matches!(child.try_wait(), Ok(None)) {
                tracing::info!(module = "hotkeys", cmd = key, "closing active popup (toggle)");
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Ok(child) = Command::new(exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if toggleable {
                active.insert(key, child);
            }
        }
    }
}

pub struct HotkeysModule;

impl KnobuModule for HotkeysModule {
    fn id(&self) -> &'static str {
        "hotkeys"
    }

    fn run(&self, stop: Arc<AtomicBool>) {
        let bindings = load_bindings();
        if bindings.is_empty() {
            return;
        }
        let mut keyboards: Vec<Device> = system::find_keyboards()
            .into_iter()
            .filter_map(|(path, dev)| match system::set_nonblocking(&dev) {
                Ok(()) => {
                    tracing::info!(module = "hotkeys", device = %path.display(), "listening for global hotkeys");
                    Some(dev)
                }
                Err(_) => None,
            })
            .collect();

        if keyboards.is_empty() {
            tracing::warn!(module = "hotkeys", "no accessible keyboard devices (check input group permissions)");
            return;
        }

        let mut held: HashSet<KeyCode> = HashSet::new();
        let mut active: HashMap<&'static str, Child> = HashMap::new();

        while !stop.load(Ordering::SeqCst) {
            let mut had_event = false;
            for dev in &mut keyboards {
                if let Ok(events) = dev.fetch_events() {
                    had_event = true;
                    for ev in events {
                        if let EventSummary::Key(_, code, val) = ev.destructure() {
                            if val == 0 {
                                held.remove(&code);
                            } else if val == 1 {
                                held.insert(code);
                                let ctrl = held.contains(&KeyCode::KEY_LEFTCTRL) || held.contains(&KeyCode::KEY_RIGHTCTRL);
                                let alt = held.contains(&KeyCode::KEY_LEFTALT) || held.contains(&KeyCode::KEY_RIGHTALT);
                                let shift = held.contains(&KeyCode::KEY_LEFTSHIFT) || held.contains(&KeyCode::KEY_RIGHTSHIFT);
                                let super_key = held.contains(&KeyCode::KEY_LEFTMETA) || held.contains(&KeyCode::KEY_RIGHTMETA);

                                for b in &bindings {
                                    if b.spec.key == code
                                        && b.spec.ctrl == ctrl
                                        && b.spec.alt == alt
                                        && b.spec.shift == shift
                                        && b.spec.super_key == super_key
                                    {
                                        tracing::info!(module = "hotkeys", args = ?b.args, "hotkey triggered");
                                        if let Some(&cmd_key) = b.args.first() {
                                            toggle_or_spawn(b.args, &mut active, cmd_key);
                                        }
                                    }
                                }

                                if ctrl && !alt && !shift && !super_key && matches!(code, KeyCode::KEY_C | KeyCode::KEY_X) {
                                    thread::spawn(|| {
                                        thread::sleep(Duration::from_millis(90));
                                        crate::modules::clipboard::capture_current_clipboard();
                                    });
                                }
                            }
                        }
                    }
                }
            }
            if !had_event {
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hotkey_combos() {
        let s = parse_hotkey("Alt+Space").unwrap();
        assert!(s.alt && !s.ctrl && !s.shift && !s.super_key);
        assert_eq!(s.key, KeyCode::KEY_SPACE);

        let s2 = parse_hotkey("super+shift+a").unwrap();
        assert!(s2.super_key && s2.shift && !s2.alt && !s2.ctrl);
        assert_eq!(s2.key, KeyCode::KEY_A);

        assert!(parse_hotkey("").is_none());
    }
}
