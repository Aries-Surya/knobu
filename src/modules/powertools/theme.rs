//! Light Switch: automatic and manual Dark/Light desktop theme switching (GNOME & KDE).

use std::process::Command;

use chrono::{Local, Timelike};

pub fn parse_hm(text: &str) -> Option<u32> {
    let (h, m) = text.trim().split_once(':')?;
    let h: u32 = h.parse().ok()?;
    let m: u32 = m.parse().ok()?;
    if h <= 23 && m <= 59 {
        Some(h * 60 + m)
    } else {
        None
    }
}

pub fn scheduled_theme_for_time(cur_hm: Option<u32>, light_start: &str, dark_start: &str) -> &'static str {
    let now_m = cur_hm.unwrap_or_else(|| {
        let now = Local::now();
        now.hour() * 60 + now.minute()
    });
    let (Some(light_m), Some(dark_m)) = (parse_hm(light_start), parse_hm(dark_start)) else {
        return "dark";
    };
    if light_m < dark_m {
        if (light_m..dark_m).contains(&now_m) {
            "light"
        } else {
            "dark"
        }
    } else if (dark_m..light_m).contains(&now_m) {
        "dark"
    } else {
        "light"
    }
}

pub fn get_theme() -> &'static str {
    if let Ok(out) = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
    {
        if out.status.success() {
            return if String::from_utf8_lossy(&out.stdout).contains("prefer-dark") {
                "dark"
            } else {
                "light"
            };
        }
    }
    "dark"
}

pub fn set_theme(mode: &str) -> Result<String, String> {
    let mut target = mode.trim().to_lowercase();
    if target == "toggle" {
        target = if get_theme() == "dark" { "light" } else { "dark" }.into();
    }
    if target != "dark" && target != "light" {
        return Err(format!("Invalid theme mode: {mode}"));
    }

    let mut changed = false;
    let gnome_scheme = if target == "dark" { "prefer-dark" } else { "default" };
    if let Ok(out) = Command::new("gsettings")
        .args(["set", "org.gnome.desktop.interface", "color-scheme", gnome_scheme])
        .output()
    {
        changed |= out.status.success();
    }
    let kde_scheme = if target == "dark" { "BreezeDark" } else { "BreezeLight" };
    if let Ok(out) = Command::new("plasma-apply-colorscheme")
        .arg(kde_scheme)
        .output()
    {
        changed |= out.status.success();
    }

    if changed {
        Ok(format!("Switched desktop theme to {target}"))
    } else {
        Err("No supported desktop theme backend (gsettings / plasma-apply-colorscheme) succeeded".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hm_and_schedule() {
        assert_eq!(parse_hm("07:30"), Some(450));
        assert_eq!(parse_hm("24:00"), None);
        assert_eq!(scheduled_theme_for_time(Some(12 * 60), "07:00", "19:00"), "light");
        assert_eq!(scheduled_theme_for_time(Some(22 * 60), "07:00", "19:00"), "dark");
    }
}
