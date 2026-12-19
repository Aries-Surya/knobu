//! Registry of Knobu background modules.

pub mod automation;
pub mod awake;
pub mod clipboard;
pub mod cloud_backup;
pub mod commandbar;
pub mod hotkeys;
pub mod keyboard;
pub mod notifications;
pub mod powertools;
pub mod sound;
pub mod sysmon;
pub mod system_prefs;
pub mod touchpad;
pub mod windows;

use toml::Table;

use crate::daemon::{KnobuModule, ModuleFactory};

fn build_awake(settings: &Table) -> Option<Box<dyn KnobuModule>> {
    Some(Box::new(awake::AwakeModule::from_settings(settings)))
}

fn build_touchpad(settings: &Table) -> Option<Box<dyn KnobuModule>> {
    Some(Box::new(touchpad::TouchpadModule::from_settings(settings)))
}

fn build_sysmon(settings: &Table) -> Option<Box<dyn KnobuModule>> {
    Some(Box::new(sysmon::SysmonModule::from_settings(settings)))
}

fn build_hotkeys(_settings: &Table) -> Option<Box<dyn KnobuModule>> {
    Some(Box::new(hotkeys::HotkeysModule))
}

fn build_sound(settings: &Table) -> Option<Box<dyn KnobuModule>> {
    Some(Box::new(sound::SoundSuiteModule::from_settings(settings)))
}

fn build_clipboard(settings: &Table) -> Option<Box<dyn KnobuModule>> {
    Some(Box::new(clipboard::ClipboardModule::from_settings(settings)))
}

pub fn daemon_factories() -> Vec<(&'static str, Table, ModuleFactory)> {
    vec![
        ("awake", awake::defaults(), build_awake),
        ("touchpad", touchpad::defaults(), build_touchpad),
        ("sysmon", sysmon::defaults(), build_sysmon),
        ("sound", sound::defaults(), build_sound),
        ("clipboard", clipboard::defaults(), build_clipboard),
        ("hotkeys", hotkeys::defaults(), build_hotkeys),
    ]
}
