//! Knobu: PowerToys-style utilities for Ubuntu and its flavours.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_ID: &str = "io.github.Aries_Surya.Knobu";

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
