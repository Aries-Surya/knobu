//! Knobu: PowerToys-style utilities for Ubuntu and its flavours.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_ID: &str = "io.github.Aries_Surya.Knobu";

pub fn is_beta() -> bool {
    if let Ok(profile) = std::env::var("KNOBU_PROFILE") {
        if profile.eq_ignore_ascii_case("beta") {
            return true;
        }
    }
    std::env::args_os()
        .next()
        .and_then(|a| {
            std::path::Path::new(&a)
                .file_name()
                .map(|n| n.to_string_lossy().contains("knobu-beta"))
        })
        .unwrap_or(false)
}

pub fn profile_name() -> &'static str {
    if is_beta() {
        "knobu-beta"
    } else {
        "knobu"
    }
}

pub fn app_id() -> &'static str {
    if is_beta() {
        "io.github.Aries_Surya.KnobuBeta"
    } else {
        APP_ID
    }
}

pub mod cli;
pub mod config;
pub mod daemon;
pub mod modules;
pub mod service;
pub mod system;
#[cfg(feature = "tray")]
pub mod tray;
#[cfg(feature = "gui")]
pub mod ui;
