//! Background daemon process that runs enabled modules.
//!
//! `SIGHUP` reloads `~/.config/knobu/config.toml`; `SIGTERM`/`SIGINT` stop cleanly.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use signal_hook::consts::signal::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::flag;
use toml::Table;

use crate::config;

/// Trait implemented by every background Knobu module.
pub trait KnobuModule: Send {
    fn id(&self) -> &'static str;
    fn run(&self, stop: Arc<AtomicBool>);
}

struct RunningModule {
    id: &'static str,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl RunningModule {
    fn start(module: Box<dyn KnobuModule>) -> Self {
        let id = module.id();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let handle = thread::Builder::new()
            .name(id.to_string())
            .spawn(move || {
                tracing::info!(module = id, "started");
                module.run(stop_flag);
                tracing::info!(module = id, "stopped");
            })
            .ok();
        Self { id, stop, handle }
    }

    fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

pub type ModuleFactory = fn(&Table) -> Option<Box<dyn KnobuModule>>;

pub struct Daemon {
    running: Vec<RunningModule>,
    factories: Vec<(&'static str, Table, ModuleFactory)>,
}

impl Daemon {
    pub fn new(factories: Vec<(&'static str, Table, ModuleFactory)>) -> Self {
        Self {
            running: Vec::new(),
            factories,
        }
    }

    pub fn start_modules(&mut self) {
        let data = config::load(None);
        let bypass_all = data
            .get("general")
            .and_then(|v| v.as_table())
            .map(|t| config::get_bool(t, "bypass", false))
            .unwrap_or(false);

        if bypass_all {
            tracing::info!("Bypass Mode is ACTIVE: hardware grabs suspended (tray remains active)");
        }

        for (id, defaults, factory) in &self.factories {
            if bypass_all && *id != "notifications" {
                continue;
            }
            if self.running.iter().any(|r| r.id == *id) {
                continue;
            }
            let settings = config::module_settings(&data, id, defaults);
            if config::get_bool(&settings, "enabled", true)
                && !config::get_bool(&settings, "bypass", false)
            {
                if let Some(m) = factory(&settings) {
                    self.running.push(RunningModule::start(m));
                }
            }
        }
        let names: Vec<&str> = self.running.iter().map(|r| r.id).collect();
        tracing::info!(
            "running modules: {}",
            if names.is_empty() {
                "none".to_string()
            } else {
                names.join(", ")
            }
        );
    }

    pub fn stop_modules(&mut self, reloading: bool) {
        let data = if reloading { config::load(None) } else { Table::new() };
        let mut kept = Vec::new();
        for rm in self.running.drain(..) {
            if reloading && rm.id == "notifications" {
                let s = config::module_settings(&data, rm.id, &Table::new());
                if config::get_bool(&s, "enabled", true)
                    && !config::get_bool(&s, "bypass", false)
                {
                    kept.push(rm);
                    continue;
                }
            }
            rm.stop();
        }
        self.running = kept;
    }

    pub fn run(&mut self) {
        let reload = Arc::new(AtomicBool::new(false));
        let quit = Arc::new(AtomicBool::new(false));
        let _ = flag::register(SIGHUP, Arc::clone(&reload));
        let _ = flag::register(SIGTERM, Arc::clone(&quit));
        let _ = flag::register(SIGINT, Arc::clone(&quit));

        self.start_modules();

        while !quit.load(Ordering::SeqCst) {
            if reload.swap(false, Ordering::SeqCst) {
                tracing::info!("reloading config");
                self.stop_modules(true);
                self.start_modules();
            }
            thread::sleep(Duration::from_millis(250));
        }

        self.stop_modules(false);
        tracing::info!("stopped");
    }
}

pub fn run_default() {
    #[cfg(feature = "tray")]
    crate::tray::spawn();
    let mut daemon = Daemon::new(crate::modules::daemon_factories());
    daemon.run();
}
