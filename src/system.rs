//! Low-level system utilities: hardware debounce filter for mouse switches & key chatter.

use std::collections::HashMap;
use std::os::unix::io::AsRawFd;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use evdev::{AbsoluteAxisCode, Device, KeyCode, PropType, RelativeAxisCode};

/// Discover Linux touchpad devices (multi-touch absolute axes, excluding direct touchscreens).
pub fn find_touchpads() -> Vec<(PathBuf, Device)> {
    evdev::enumerate()
        .filter(|(_, dev)| {
            let has_mt = dev
                .supported_absolute_axes()
                .map(|a| {
                    a.contains(AbsoluteAxisCode::ABS_MT_POSITION_X)
                        && a.contains(AbsoluteAxisCode::ABS_MT_POSITION_Y)
                })
                .unwrap_or(false);
            let is_direct = dev
                .properties()
                .contains(PropType::DIRECT);
            has_mt && !is_direct
        })
        .collect()
}

/// Discover real physical keyboard devices (capable of reporting standard alpha + Enter keys).
/// Skips virtual/helper devices to avoid feedback loops or duplicate triggers.
pub fn find_keyboards() -> Vec<(PathBuf, Device)> {
    evdev::enumerate()
        .filter(|(_, dev)| {
            let name = dev.name().unwrap_or("").to_lowercase();
            if name.starts_with("knobu-") || name.contains("virtual") || name.contains("helper") {
                return false;
            }
            dev.supported_keys()
                .map(|k| k.contains(KeyCode::KEY_A) && k.contains(KeyCode::KEY_ENTER))
                .unwrap_or(false)
        })
        .collect()
}

/// Discover Linux pointer/mouse devices (relative X/Y + left button).
pub fn find_mice() -> Vec<(PathBuf, Device)> {
    evdev::enumerate()
        .filter(|(_, dev)| {
            let has_rel = dev
                .supported_relative_axes()
                .map(|r| {
                    r.contains(RelativeAxisCode::REL_X) && r.contains(RelativeAxisCode::REL_Y)
                })
                .unwrap_or(false);
            let has_btn = dev
                .supported_keys()
                .map(|k| k.contains(KeyCode::BTN_LEFT))
                .unwrap_or(false);
            has_rel && has_btn
        })
        .collect()
}

/// Mark an `evdev::Device` file descriptor non-blocking so daemon loops check stop flags cleanly.
pub fn set_nonblocking(dev: &Device) -> std::io::Result<()> {
    let fd = dev.as_raw_fd();
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 {
            return Err(std::io::Error::last_os_error());
        }
        if libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Debouncer {
    threshold: Duration,
    last_release: HashMap<u16, Instant>,
}

impl Debouncer {
    pub fn new(threshold_ms: u64) -> Self {
        Self {
            threshold: Duration::from_millis(threshold_ms),
            last_release: HashMap::new(),
        }
    }

    /// Returns `true` if the event should be allowed, `false` if suppressed as bounce/chatter.
    pub fn allow_at(&mut self, code: u16, value: i32, now: Instant) -> bool {
        if self.threshold.is_zero() {
            return true;
        }
        if value == 0 {
            self.last_release.insert(code, now);
            return true;
        }
        if value == 1 {
            if let Some(prev) = self.last_release.get(&code) {
                if now.duration_since(*prev) < self.threshold {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppresses_bounce_within_threshold() {
        let mut d = Debouncer::new(50);
        let t0 = Instant::now();
        assert!(d.allow_at(272, 1, t0));
        assert!(d.allow_at(272, 0, t0 + Duration::from_millis(10)));
        // Bounce 20ms after release -> suppressed
        assert!(!d.allow_at(272, 1, t0 + Duration::from_millis(30)));
        // Legitimate press 100ms after release -> allowed
        assert!(d.allow_at(272, 1, t0 + Duration::from_millis(110)));
    }
}
