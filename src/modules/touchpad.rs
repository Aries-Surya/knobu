//! Multi-finger drag, swipe and tap gesture recognition (evdev-independent).

use std::collections::HashMap;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use evdev::{AbsoluteAxisCode, EventSummary, SynchronizationCode};
use toml::{Table, Value as TomlValue};

use crate::config;
use crate::daemon::KnobuModule;
use crate::system;

pub fn defaults() -> Table {
    let mut t = Table::new();
    t.insert("enabled".into(), TomlValue::Boolean(true));
    t.insert("bypass".into(), TomlValue::Boolean(false));
    t.insert("fingers".into(), TomlValue::Integer(3));
    t
}

pub struct TouchpadModule {
    fingers: usize,
}

impl TouchpadModule {
    pub fn from_settings(settings: &Table) -> Self {
        Self {
            fingers: config::get_i64(settings, "fingers", 3).clamp(3, 4) as usize,
        }
    }
}

fn wpctl_volume_step(delta_mm: f64) {
    let arg = if delta_mm > 0.0 { "2%+" } else { "2%-" };
    let _ = Command::new("wpctl")
        .args(["set-volume", "-l", "1.5", "@DEFAULT_AUDIO_SINK@", arg])
        .output();
}

fn wpctl_toggle_mute() {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .output();
}

impl KnobuModule for TouchpadModule {
    fn id(&self) -> &'static str {
        "touchpad"
    }

    fn run(&self, stop: Arc<AtomicBool>) {
        let Some((path, mut dev)) = system::find_touchpads().into_iter().next() else {
            tracing::warn!(module = "touchpad", "no touchpad found (check input group permissions)");
            return;
        };
        if let Err(err) = system::set_nonblocking(&dev) {
            tracing::warn!(module = "touchpad", error = %err, "failed to set non-blocking mode");
            return;
        }
        let upm = |axis: AbsoluteAxisCode| -> f64 {
            dev.get_abs_state()
                .ok()
                .and_then(|states| {
                    states
                        .iter()
                        .nth(axis.0 as usize)
                        .map(|info| info.resolution as f64)
                })
                .filter(|&r| r > 0.0)
                .unwrap_or(10.0)
        };
        let upm_x = upm(AbsoluteAxisCode::ABS_MT_POSITION_X);
        let upm_y = upm(AbsoluteAxisCode::ABS_MT_POSITION_Y);

        tracing::info!(
            module = "touchpad",
            device = %path.display(),
            fingers = self.fingers,
            "listening for touchpad gestures"
        );

        let cfg = GestureConfig {
            drag_fingers: vec![self.fingers],
            min_tap_fingers: self.fingers,
            ..Default::default()
        };
        let mut rec = GestureRecognizer::new(cfg, upm_x, upm_y);
        let mut slot: i32 = 0;
        let mut active_slots: HashMap<i32, (i32, i32)> = HashMap::new();
        let mut last_travel_mm: f64 = 0.0;
        let t0 = Instant::now();

        while !stop.load(Ordering::SeqCst) {
            match dev.fetch_events() {
                Ok(events) => {
                    for ev in events {
                        match ev.destructure() {
                            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_MT_SLOT, v) => {
                                slot = v;
                            }
                            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_MT_TRACKING_ID, v) => {
                                if v < 0 {
                                    active_slots.remove(&slot);
                                } else {
                                    active_slots.entry(slot).or_insert((0, 0));
                                }
                            }
                            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_MT_POSITION_X, v) => {
                                active_slots.entry(slot).or_insert((0, 0)).0 = v;
                            }
                            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_MT_POSITION_Y, v) => {
                                active_slots.entry(slot).or_insert((0, 0)).1 = v;
                            }
                            EventSummary::Synchronization(_, SynchronizationCode::SYN_REPORT, _) => {
                                let xs: HashMap<i32, i32> =
                                    active_slots.iter().map(|(&s, &(x, _))| (s, x)).collect();
                                let ys: HashMap<i32, i32> =
                                    active_slots.iter().map(|(&s, &(_, y))| (s, y)).collect();
                                let now_ms = t0.elapsed().as_secs_f64() * 1000.0;
                                for ge in rec.frame(active_slots.len(), &xs, &ys, now_ms) {
                                    match ge {
                                        GestureEvent::DragStart { .. } => last_travel_mm = 0.0,
                                        GestureEvent::Drag { travel_mm, .. } => {
                                            let delta = travel_mm - last_travel_mm;
                                            if delta.abs() >= 2.0 {
                                                wpctl_volume_step(delta);
                                                last_travel_mm = travel_mm;
                                            }
                                        }
                                        GestureEvent::Tap { .. } => wpctl_toggle_mute(),
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(err) => {
                    tracing::warn!(module = "touchpad", error = %err, "touchpad read error");
                    break;
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GestureEvent {
    DragStart { fingers: usize },
    Drag { fingers: usize, travel_mm: f64 },
    DragEnd { fingers: usize },
    Swipe { fingers: usize, direction: &'static str },
    Tap { fingers: usize },
}

#[derive(Debug, Clone)]
pub struct GestureConfig {
    pub drag_fingers: Vec<usize>,
    pub min_tap_fingers: usize,
    pub drag_deadzone_mm: f64,
    pub swipe_threshold_mm: f64,
    pub tap_max_ms: f64,
    pub tap_max_move_mm: f64,
}

impl Default for GestureConfig {
    fn default() -> Self {
        Self {
            drag_fingers: vec![3],
            min_tap_fingers: 3,
            drag_deadzone_mm: 3.0,
            swipe_threshold_mm: 12.0,
            tap_max_ms: 250.0,
            tap_max_move_mm: 2.0,
        }
    }
}

pub struct GestureRecognizer {
    cfg: GestureConfig,
    upm_x: f64,
    upm_y: f64,
    prev_xs: HashMap<i32, i32>,
    prev_ys: HashMap<i32, i32>,
    active: bool,
    max_fingers: usize,
    max_since: Option<f64>,
    moved_units: f64,
    travel_x_mm: f64,
    travel_y_mm: f64,
    dragging: bool,
    swipe_triggered: bool,
}

impl GestureRecognizer {
    pub fn new(cfg: GestureConfig, upm_x: f64, upm_y: f64) -> Self {
        Self {
            cfg,
            upm_x,
            upm_y,
            prev_xs: HashMap::new(),
            prev_ys: HashMap::new(),
            active: false,
            max_fingers: 0,
            max_since: None,
            moved_units: 0.0,
            travel_x_mm: 0.0,
            travel_y_mm: 0.0,
            dragging: false,
            swipe_triggered: false,
        }
    }

    fn reset(&mut self) {
        self.active = false;
        self.max_fingers = 0;
        self.max_since = None;
        self.moved_units = 0.0;
        self.travel_x_mm = 0.0;
        self.travel_y_mm = 0.0;
        self.dragging = false;
        self.swipe_triggered = false;
    }

    pub fn frame(
        &mut self,
        fingers: usize,
        xs: &HashMap<i32, i32>,
        ys: &HashMap<i32, i32>,
        now_ms: f64,
    ) -> Vec<GestureEvent> {
        let mut events = Vec::new();

        let (mut dy_sum, mut dy_cnt) = (0.0, 0usize);
        for (slot, &y) in ys {
            if let Some(&py) = self.prev_ys.get(slot) {
                dy_sum += (py - y) as f64;
                dy_cnt += 1;
            }
        }
        let dy = if dy_cnt > 0 { dy_sum / dy_cnt as f64 } else { 0.0 };
        self.prev_ys = ys.clone();

        let (mut dx_sum, mut dx_cnt) = (0.0, 0usize);
        for (slot, &x) in xs {
            if let Some(&px) = self.prev_xs.get(slot) {
                dx_sum += (x - px) as f64;
                dx_cnt += 1;
            }
        }
        let dx = if dx_cnt > 0 { dx_sum / dx_cnt as f64 } else { 0.0 };
        self.prev_xs = xs.clone();

        let dx_mm = if self.upm_x != 0.0 { dx / self.upm_x } else { 0.0 };
        let dy_mm = if self.upm_y != 0.0 { dy / self.upm_y } else { 0.0 };

        if fingers > 0 {
            self.active = true;
        }
        if fingers > self.max_fingers {
            self.max_fingers = fingers;
            self.max_since = Some(now_ms);
        }
        if fingers >= self.cfg.min_tap_fingers {
            self.moved_units += dx.hypot(dy);
            self.travel_x_mm += dx_mm;
            self.travel_y_mm += dy_mm;

            if self.cfg.drag_fingers.contains(&fingers) && self.max_fingers == fingers {
                if !self.dragging && self.travel_y_mm.abs() >= self.cfg.drag_deadzone_mm {
                    self.dragging = true;
                    events.push(GestureEvent::DragStart { fingers });
                }
                if self.dragging {
                    events.push(GestureEvent::Drag {
                        fingers,
                        travel_mm: self.travel_y_mm,
                    });
                }
            }

            if !self.swipe_triggered && !self.dragging {
                let ax = self.travel_x_mm.abs();
                let ay = self.travel_y_mm.abs();
                if ax >= self.cfg.swipe_threshold_mm || ay >= self.cfg.swipe_threshold_mm {
                    let direction = if ay >= ax {
                        if self.travel_y_mm > 0.0 { "up" } else { "down" }
                    } else if self.travel_x_mm > 0.0 {
                        "right"
                    } else {
                        "left"
                    };
                    self.swipe_triggered = true;
                    events.push(GestureEvent::Swipe { fingers, direction });
                }
            }
        }

        if fingers == 0 && self.active {
            if self.dragging {
                events.push(GestureEvent::DragEnd {
                    fingers: self.max_fingers,
                });
            } else if !self.swipe_triggered && self.max_fingers >= self.cfg.min_tap_fingers {
                let dt = self.max_since.map(|t| now_ms - t).unwrap_or(f64::MAX);
                let move_mm = if self.upm_y != 0.0 {
                    self.moved_units / self.upm_y
                } else {
                    self.moved_units
                };
                if dt <= self.cfg.tap_max_ms && move_mm <= self.cfg.tap_max_move_mm {
                    events.push(GestureEvent::Tap {
                        fingers: self.max_fingers,
                    });
                }
            }
            self.reset();
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_three_finger_tap_and_vertical_drag() {
        let mut rec = GestureRecognizer::new(GestureConfig::default(), 10.0, 10.0);
        let xs: HashMap<i32, i32> = [(0, 100), (1, 150), (2, 200)].into();
        let ys: HashMap<i32, i32> = [(0, 100), (1, 100), (2, 100)].into();
        assert!(rec.frame(3, &xs, &ys, 0.0).is_empty());
        let evs = rec.frame(0, &HashMap::new(), &HashMap::new(), 120.0);
        assert_eq!(evs, vec![GestureEvent::Tap { fingers: 3 }]);

        // Now drag up 5mm (50 units decrease in Y)
        assert!(rec.frame(3, &xs, &ys, 1000.0).is_empty());
        let ys_up: HashMap<i32, i32> = [(0, 50), (1, 50), (2, 50)].into();
        let evs = rec.frame(3, &xs, &ys_up, 1050.0);
        assert_eq!(
            evs,
            vec![
                GestureEvent::DragStart { fingers: 3 },
                GestureEvent::Drag { fingers: 3, travel_mm: 5.0 },
            ]
        );
        let end = rec.frame(0, &HashMap::new(), &HashMap::new(), 1100.0);
        assert_eq!(end, vec![GestureEvent::DragEnd { fingers: 3 }]);
    }

    #[test]
    fn recognizes_four_finger_swipe_right() {
        let mut rec = GestureRecognizer::new(GestureConfig::default(), 10.0, 10.0);
        let xs0: HashMap<i32, i32> = [(0, 100), (1, 120), (2, 140), (3, 160)].into();
        let ys0: HashMap<i32, i32> = [(0, 100), (1, 100), (2, 100), (3, 100)].into();
        rec.frame(4, &xs0, &ys0, 0.0);
        let xs1: HashMap<i32, i32> = [(0, 250), (1, 270), (2, 290), (3, 310)].into();
        let evs = rec.frame(4, &xs1, &ys0, 80.0);
        assert_eq!(evs, vec![GestureEvent::Swipe { fingers: 4, direction: "right" }]);
    }
}
