//! Global `evdev` hotkey listener wired directly to configured shortcuts in `config.toml`.
//! Supports exclusive grab + `uinput` pass-through so shortcuts like `Super+V` and `Alt+Space`
//! are swallowed without leaking through to the active application.

use std::collections::{HashMap, HashSet};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventSummary, InputEvent, KeyCode};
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
    exclusive: bool,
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
    let is_excl = |section: &str, default: bool| -> bool {
        data.get(section)
            .and_then(|v| v.as_table())
            .map(|t| config::get_bool(t, "exclusive", default))
            .unwrap_or(default)
    };

    let entries: &[(&str, &str, &str, &[&str], bool)] = &[
        ("commandbar", "hotkey", "alt+space", &["command-bar"], true),
        ("clipboard", "hotkey", "super+v", &["clipboard"], true),
        ("clipboard", "plain_hotkey", "super+shift+v", &["paste-plain"], true),
        ("sound", "mic_mute_hotkey", "super+shift+a", &["mic-mute"], false),
        ("sound", "switch_output_hotkey", "super+shift+o", &["audio-switch"], false),
        ("windows", "always_on_top_hotkey", "super+alt+t", &["always-on-top"], false),
        ("windows", "fancyzones_hotkey", "super+shift+grave", &["fancyzones"], false),
        ("mouse", "find_my_mouse_hotkey", "super+alt+f", &["find-mouse"], false),
        ("powertools", "hotkey", "super+alt+k", &["cleaning-mode"], false),
        ("powertools", "ruler_hotkey", "super+shift+m", &["screen-ruler"], false),
        ("powertools", "shortcut_guide_hotkey", "super+shift+slash", &["shortcut-guide"], false),
        ("powertools", "zoomit_hotkey", "super+alt+z", &["zoomit"], false),
        ("colorpicker", "hotkey", "super+shift+c", &["pick-color"], false),
        ("textextractor", "hotkey", "super+shift+t", &["extract-text"], false),
    ];

    let mut bindings = Vec::new();
    for &(section, key, default, args, default_excl) in entries {
        if !is_on(section) {
            continue;
        }
        let raw = get(section, key, default);
        if raw.trim().is_empty() {
            continue;
        }
        if let Some(spec) = parse_hotkey(&raw) {
            bindings.push(Binding {
                spec,
                args,
                exclusive: is_excl(section, default_excl),
            });
        }
    }
    bindings
}

fn build_virtual_keyboard() -> Option<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for code in 1..0x100u16 {
        keys.insert(KeyCode::new(code));
    }
    for code in 0x160..0x2c0u16 {
        keys.insert(KeyCode::new(code));
    }
    VirtualDevice::builder()
        .and_then(|b| b.name("knobu-virtual-keyboard").with_keys(&keys)?.build())
        .ok()
}

fn live_modifiers(keyboards: &[Device]) -> (bool, bool, bool, bool) {
    let (mut ctrl, mut alt, mut shift, mut super_key) = (false, false, false, false);
    for dev in keyboards {
        if let Ok(state) = dev.get_key_state() {
            ctrl |= state.contains(KeyCode::KEY_LEFTCTRL) || state.contains(KeyCode::KEY_RIGHTCTRL);
            alt |= state.contains(KeyCode::KEY_LEFTALT) || state.contains(KeyCode::KEY_RIGHTALT);
            shift |= state.contains(KeyCode::KEY_LEFTSHIFT) || state.contains(KeyCode::KEY_RIGHTSHIFT);
            super_key |= state.contains(KeyCode::KEY_LEFTMETA) || state.contains(KeyCode::KEY_RIGHTMETA);
        }
    }
    (ctrl, alt, shift, super_key)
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

        let need_exclusive = bindings.iter().any(|b| b.exclusive);
        let mut vkbd = if need_exclusive {
            match build_virtual_keyboard() {
                Some(v) => Some(v),
                None => {
                    tracing::warn!(module = "hotkeys", "uinput unavailable; falling back to non-exclusive hotkeys");
                    None
                }
            }
        } else {
            None
        };

        let mut grabbed: Vec<bool> = vec![false; keyboards.len()];
        if vkbd.is_some() {
            for (i, dev) in keyboards.iter_mut().enumerate() {
                if dev.grab().is_ok() {
                    grabbed[i] = true;
                }
            }
            if !grabbed.iter().any(|&g| g) {
                tracing::warn!(module = "hotkeys", "could not grab keyboards; falling back to non-exclusive mode");
                vkbd = None;
            }
        }

        let mut consumed: HashSet<KeyCode> = HashSet::new();
        let mut active: HashMap<&'static str, Child> = HashMap::new();

        while !stop.load(Ordering::SeqCst) {
            let mut had_event = false;
            let (ctrl, alt, shift, super_key) = live_modifiers(&keyboards);

            for i in 0..keyboards.len() {
                let pending: Vec<InputEvent> = match keyboards[i].fetch_events() {
                    Ok(events) => events.collect(),
                    Err(_) => continue,
                };
                if pending.is_empty() {
                    continue;
                }
                had_event = true;

                let (mut ctrl, mut alt, mut shift, mut super_key) = (ctrl, alt, shift, super_key);
                let mut forward: Vec<InputEvent> = Vec::with_capacity(pending.len());
                for ev in pending {
                    let mut swallow = false;
                    if let EventSummary::Key(_, code, val) = ev.destructure() {
                        match code {
                            KeyCode::KEY_LEFTCTRL | KeyCode::KEY_RIGHTCTRL => ctrl = val != 0,
                            KeyCode::KEY_LEFTALT | KeyCode::KEY_RIGHTALT => alt = val != 0,
                            KeyCode::KEY_LEFTSHIFT | KeyCode::KEY_RIGHTSHIFT => shift = val != 0,
                            KeyCode::KEY_LEFTMETA | KeyCode::KEY_RIGHTMETA => super_key = val != 0,
                            _ => {}
                        }
                        if val == 0 {
                            if consumed.remove(&code) {
                                swallow = true;
                            }
                        } else if val == 2 {
                            if consumed.contains(&code) {
                                swallow = true;
                            }
                        } else if val == 1 {
                            for b in &bindings {
                                if b.spec.key == code
                                    && b.spec.ctrl == ctrl
                                    && b.spec.alt == alt
                                    && b.spec.shift == shift
                                    && b.spec.super_key == super_key
                                {
                                    tracing::info!(module = "hotkeys", args = ?b.args, exclusive = b.exclusive, "hotkey triggered");
                                    if let Some(&cmd_key) = b.args.first() {
                                        toggle_or_spawn(b.args, &mut active, cmd_key);
                                    }
                                    if b.exclusive && grabbed[i] {
                                        consumed.insert(code);
                                        swallow = true;
                                        if super_key {
                                            forward.push(InputEvent::new(evdev::EventType::KEY.0, KeyCode::KEY_F24.0, 1));
                                            forward.push(InputEvent::new(evdev::EventType::SYNCHRONIZATION.0, 0, 0));
                                            forward.push(InputEvent::new(evdev::EventType::KEY.0, KeyCode::KEY_F24.0, 0));
                                            forward.push(InputEvent::new(evdev::EventType::SYNCHRONIZATION.0, 0, 0));
                                        }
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
                    if grabbed[i] && !swallow {
                        forward.push(ev);
                    }
                }

                if grabbed[i] && !forward.is_empty() {
                    if let Some(v) = vkbd.as_mut() {
                        let _ = v.emit(&forward);
                    }
                }
            }

            if !had_event {
                thread::sleep(Duration::from_millis(8));
            }
        }

        for (i, dev) in keyboards.iter_mut().enumerate() {
            if grabbed[i] {
                let _ = dev.ungrab();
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
