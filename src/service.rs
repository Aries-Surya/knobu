//! Managing the Knobu daemon as a systemd user service.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::home_dir;

pub const UNIT: &str = "knobu.service";
pub const PACKAGED_UNIT: &str = "/usr/lib/systemd/user/knobu.service";

pub fn unit_name() -> &'static str {
    if crate::is_beta() {
        "knobu-beta.service"
    } else {
        UNIT
    }
}

pub fn unit_path() -> PathBuf {
    home_dir()
        .join(".config")
        .join("systemd")
        .join("user")
        .join(unit_name())
}

pub fn render_unit(exe_path: &Path) -> String {
    let beta = crate::is_beta();
    let desc = if beta {
        "Knobu Beta background service"
    } else {
        "Knobu background service"
    };
    let env_line = if beta {
        "Environment=KNOBU_PROFILE=beta\n"
    } else {
        ""
    };
    format!(
        "[Unit]\n\
         Description={desc}\n\
         After=graphical-session.target\n\
         PartOf=graphical-session.target\n\
         \n\
         [Service]\n\
         {env_line}ExecStart={} daemon\n\
         ExecReload=/bin/kill -HUP $MAINPID\n\
         Restart=on-failure\n\
         RestartSec=3\n\
         \n\
         [Install]\n\
         WantedBy=graphical-session.target\n",
        exe_path.display()
    )
}

fn systemctl(args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new("systemctl").arg("--user").args(args).output()
}

pub fn install_unit() {
    if !crate::is_beta() && Path::new(PACKAGED_UNIT).exists() {
        return;
    }
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from(crate::profile_name()));
    let content = render_unit(&exe);
    let path = unit_path();
    let existing = fs::read_to_string(&path).ok();
    if existing.as_deref() != Some(content.as_str()) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, content);
        let _ = systemctl(&["daemon-reload"]);
    }
}

pub fn uninstall_unit() {
    let unit = unit_name();
    let _ = systemctl(&["disable", "--now", unit]);
    let _ = fs::remove_file(unit_path());
    let _ = systemctl(&["daemon-reload"]);
}

pub fn is_active() -> bool {
    systemctl(&["is-active", unit_name()])
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "active")
        .unwrap_or(false)
}

pub fn is_enabled() -> bool {
    systemctl(&["is-enabled", unit_name()])
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "enabled")
        .unwrap_or(false)
}

pub fn start() {
    install_unit();
    let _ = systemctl(&["start", unit_name()]);
}

pub fn stop() {
    let _ = systemctl(&["stop", unit_name()]);
}

pub fn set_autostart(enabled: bool) {
    install_unit();
    let _ = systemctl(&[if enabled { "enable" } else { "disable" }, unit_name()]);
}

pub fn reload() {
    if is_active() {
        let _ = systemctl(&["reload", unit_name()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_template_points_to_binary() {
        let unit = render_unit(Path::new("/usr/local/bin/knobu"));
        assert!(unit.contains("ExecStart=/usr/local/bin/knobu daemon"));
        assert!(unit.contains("ExecReload=/bin/kill -HUP $MAINPID"));
        assert!(unit.contains("WantedBy=graphical-session.target"));
    }
}
