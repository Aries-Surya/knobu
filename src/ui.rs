//! Native GTK4 + Libadwaita UI for Knobu (Settings, Command Bar, Clipboard, Notifications,
//! FancyZones, Shortcut Guide, Cleaning Mode, and Quick Accent).

use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use toml::Value as TomlValue;

use crate::{config, service, APP_ID, VERSION};

const MODULES: &[(&str, &str, &str)] = &[
    ("touchpad", "Touchpad Gestures", "Multi-finger volume drag, swipe, and tap"),
    ("keyboard", "Keyboard Manager", "Remapping, text snippets, and quit protection"),
    ("mouse", "Mouse Utilities", "Debounce, independent scrolling, Find My Mouse"),
    ("awake", "Awake", "Prevent sleep and screen blanking"),
    ("clipboard", "Clipboard History", "SQLite history, URL cleaner, and plain paste"),
    ("commandbar", "Command Bar", "Quick launcher, math, units, and emoji"),
    ("notifications", "Notifications", "History store and DND controls"),
    ("sound", "Sound Suite", "Per-app PipeWire mixer, mic mute, sink switcher"),
    ("windows", "Window Management", "FancyZones layouts and Always on Top"),
    ("sysmon", "System Monitor", "CPU, RAM, thermal, network, and battery alerts"),
    ("automation", "Automations", "Rule-based triggers, conditions, and actions"),
    ("powertools", "PowerTools", "DevOps diagnostics, ports, cron, hosts, cleaner"),
];

pub fn run() -> i32 {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(|app| build_window(app).present());
    app.run_with_args::<&str>(&[]).into()
}

fn build_window(app: &adw::Application) -> adw::ApplicationWindow {
    let stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .build();
    stack.add_titled(&build_dashboard_page(), Some("dashboard"), "Dashboard");
    stack.add_titled(&build_modules_page(), Some("modules"), "Modules");
    stack.add_titled(&build_sysmon_page(), Some("sysmon"), "System Monitor");
    stack.add_titled(&build_devops_page(), Some("devops"), "DevOps & Ports");

    let switcher = gtk4::StackSidebar::builder().stack(&stack).build();
    let sidebar_toolbar = adw::ToolbarView::new();
    sidebar_toolbar.add_top_bar(&adw::HeaderBar::new());
    sidebar_toolbar.set_content(Some(&switcher));

    let content_toolbar = adw::ToolbarView::new();
    let content_header = adw::HeaderBar::new();
    let about_btn = gtk4::Button::builder()
        .icon_name("help-about-symbolic")
        .tooltip_text("About Knobu")
        .build();
    content_header.pack_end(&about_btn);
    content_toolbar.add_top_bar(&content_header);
    content_toolbar.set_content(Some(&stack));

    let split = adw::NavigationSplitView::builder()
        .min_sidebar_width(220.0)
        .max_sidebar_width(260.0)
        .sidebar(&adw::NavigationPage::new(&sidebar_toolbar, "Knobu"))
        .content(&adw::NavigationPage::new(&content_toolbar, "Settings"))
        .build();

    let win = adw::ApplicationWindow::builder()
        .application(app)
        .title("Knobu")
        .default_width(980)
        .default_height(680)
        .content(&split)
        .build();

    let win_weak = win.downgrade();
    about_btn.connect_clicked(move |_| {
        if let Some(w) = win_weak.upgrade() {
            adw::AboutDialog::builder()
                .application_name("Knobu")
                .application_icon(APP_ID)
                .version(VERSION)
                .developer_name("Knobu contributors")
                .website("https://github.com/Aries-Surya/knobu")
                .comments("PowerToys-style utilities for Ubuntu and its flavours (Rust).")
                .license_type(gtk4::License::Gpl30)
                .build()
                .present(Some(&w));
        }
    });
    win
}

fn build_dashboard_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::builder()
        .title("Service")
        .description("Background daemon status and Master Bypass control")
        .build();

    let active = service::is_active();
    let svc_row = adw::SwitchRow::builder()
        .title("Background Service")
        .subtitle(if active { "Running" } else { "Stopped" })
        .active(active)
        .build();
    svc_row.connect_active_notify(|row| {
        if row.is_active() {
            service::set_autostart(true);
            service::start();
            row.set_subtitle("Running");
        } else {
            service::stop();
            row.set_subtitle("Stopped");
        }
    });
    group.add(&svc_row);

    let data = config::load(None);
    let bypass_on = data
        .get("general")
        .and_then(|v| v.as_table())
        .map(|t| config::get_bool(t, "bypass", false))
        .unwrap_or(false);
    let bypass_row = adw::SwitchRow::builder()
        .title("Master Bypass Mode")
        .subtitle("Temporarily suspend hardware grabs and customizations")
        .active(bypass_on)
        .build();
    bypass_row.connect_active_notify(|row| {
        let mut cfg = config::load(None);
        config::ensure_table(&mut cfg, "general")
            .insert("bypass".into(), TomlValue::Boolean(row.is_active()));
        let _ = config::save(&cfg, None);
        service::reload();
    });
    group.add(&bypass_row);

    page.add(&group);
    page
}

fn build_modules_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::builder()
        .title("Modules")
        .description("Enable or disable individual Knobu modules (saved to config.toml)")
        .build();
    let data = config::load(None);
    for &(id, title, subtitle) in MODULES {
        let enabled = data
            .get(id)
            .and_then(|v| v.as_table())
            .map(|t| config::get_bool(t, "enabled", id != "awake"))
            .unwrap_or(id != "awake");
        let row = adw::SwitchRow::builder()
            .title(title)
            .subtitle(subtitle)
            .active(enabled)
            .build();
        let mod_id = id.to_string();
        row.connect_active_notify(move |r| {
            let mut cfg = config::load(None);
            config::ensure_table(&mut cfg, &mod_id)
                .insert("enabled".into(), TomlValue::Boolean(r.is_active()));
            let _ = config::save(&cfg, None);
            service::reload();
        });
        group.add(&row);
    }
    page.add(&group);
    page
}

fn build_sysmon_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::builder()
        .title("Hardware Metrics")
        .description("Live snapshot read from /proc and /sys")
        .build();
    let m = crate::modules::sysmon::collect_metrics(150);
    for (title, value) in [
        ("CPU", format!("{:.1}% ({} cores)", m.cpu_percent, m.per_core.len())),
        ("Memory", format!("{:.2} / {:.2} GB ({:.1}%)", m.mem_used_gb, m.mem_total_gb, m.mem_percent)),
        ("Thermal", format!("{:.1} °C", m.max_temp_c)),
        ("Network", format!("↓ {:.1} KB/s  ↑ {:.1} KB/s", m.net_rx_kbps, m.net_tx_kbps)),
        ("Power", format!("{}% ({})", m.battery_percent, if m.ac_online { "AC" } else { "Battery" })),
    ] {
        group.add(&adw::ActionRow::builder().title(title).subtitle(&value).build());
    }
    page.add(&group);
    page
}

fn build_devops_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let ports_group = adw::PreferencesGroup::builder()
        .title("Listening Ports")
        .description("Active TCP/UDP ports discovered via ss")
        .build();
    let ports = crate::modules::powertools::ports::list_listening_ports();
    if ports.is_empty() {
        ports_group.add(&adw::ActionRow::builder().title("No listening ports found").build());
    } else {
        for p in ports.into_iter().take(20) {
            let pid_s = p.pid.map(|n| format!("pid {n}")).unwrap_or_else(|| "system".into());
            ports_group.add(
                &adw::ActionRow::builder()
                    .title(&format!("{} :{}", p.proto.to_uppercase(), p.port))
                    .subtitle(&format!("{} — {} ({pid_s})", p.address, p.process))
                    .build(),
            );
        }
    }
    page.add(&ports_group);

    let aws_group = adw::PreferencesGroup::builder().title("AWS Profiles").build();
    let active_aws = crate::modules::powertools::aws_cli::get_active_aws_profile();
    let profiles = crate::modules::powertools::aws_cli::load_aws_profiles(None);
    if profiles.is_empty() {
        aws_group.add(&adw::ActionRow::builder().title("No AWS profiles found in ~/.aws").build());
    } else {
        for prof in profiles {
            let sub = if prof.name == active_aws {
                format!("Active · {}", prof.region)
            } else {
                prof.region.clone()
            };
            aws_group.add(&adw::ActionRow::builder().title(&prof.name).subtitle(&sub).build());
        }
    }
    page.add(&aws_group);
    page
}

pub fn run_command_bar() -> i32 {
    let app = adw::Application::builder()
        .application_id(&format!("{APP_ID}.CommandBar"))
        .build();
    app.connect_activate(|app| {
        let entry = gtk4::SearchEntry::builder()
            .placeholder_text("Math, units (100 C in F), or :emoji…")
            .hexpand(true)
            .build();
        let list = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::Single)
            .css_classes(["boxed-list"])
            .build();
        let list_c = list.clone();
        entry.connect_search_changed(move |e| {
            while let Some(child) = list_c.first_child() {
                list_c.remove(&child);
            }
            let q = e.text().to_string();
            let trimmed = q.trim();
            if trimmed.is_empty() {
                return;
            }
            if trimmed.starts_with(':') {
                for (name, glyph) in crate::modules::commandbar::search_emoji(trimmed).into_iter().take(10) {
                    list_c.append(&adw::ActionRow::builder().title(&format!("{glyph}  :{name}")).build());
                }
                return;
            }
            if let Ok(val) = crate::modules::commandbar::eval_math(trimmed) {
                list_c.append(
                    &adw::ActionRow::builder()
                        .title(&format!("= {val}"))
                        .subtitle("Calculator")
                        .build(),
                );
            }
            if let Some(conv) = crate::modules::commandbar::convert_units(trimmed) {
                list_c.append(
                    &adw::ActionRow::builder()
                        .title(&conv)
                        .subtitle("Unit Converter")
                        .build(),
                );
            }
        });
        let vbox = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(12)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(16)
            .margin_end(16)
            .build();
        vbox.append(&entry);
        vbox.append(&gtk4::ScrolledWindow::builder().child(&list).vexpand(true).min_content_height(220).build());
        let win = adw::ApplicationWindow::builder()
            .application(app)
            .title("Knobu Command Bar")
            .default_width(560)
            .default_height(340)
            .content(&vbox)
            .build();
        win.present();
        entry.grab_focus();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_clipboard() -> i32 {
    let app = adw::Application::builder()
        .application_id(&format!("{APP_ID}.Clipboard"))
        .build();
    app.connect_activate(|app| {
        let entry = gtk4::SearchEntry::builder()
            .placeholder_text("Search clipboard history…")
            .hexpand(true)
            .build();
        let list = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::Single)
            .css_classes(["boxed-list"])
            .build();
        let populate = |list: &gtk4::ListBox, query: &str| {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            match crate::modules::clipboard::storage::ClipboardStorage::open(None)
                .and_then(|db| db.list_clips(query, 50))
            {
                Ok(clips) if !clips.is_empty() => {
                    for c in clips {
                        let pin = if c.pinned { "📌 " } else { "" };
                        list.append(
                            &adw::ActionRow::builder()
                                .title(&format!("{pin}{}", c.preview))
                                .subtitle(&c.kind)
                                .build(),
                        );
                    }
                }
                _ => list.append(&adw::ActionRow::builder().title("No clipboard items found").build()),
            }
        };
        populate(&list, "");
        let list_c = list.clone();
        entry.connect_search_changed(move |e| populate(&list_c, e.text().as_str()));
        let vbox = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(12)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(16)
            .margin_end(16)
            .build();
        vbox.append(&entry);
        vbox.append(&gtk4::ScrolledWindow::builder().child(&list).vexpand(true).min_content_height(300).build());
        let win = adw::ApplicationWindow::builder()
            .application(app)
            .title("Knobu Clipboard History")
            .default_width(520)
            .default_height(420)
            .content(&vbox)
            .build();
        win.present();
        entry.grab_focus();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_notifications() -> i32 {
    let app = adw::Application::builder()
        .application_id(&format!("{APP_ID}.Notifications"))
        .build();
    app.connect_activate(|app| {
        let list = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        let populate = |list: &gtk4::ListBox| {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            match crate::modules::notifications::NotificationHistory::open(None)
                .and_then(|h| h.list_recent(30))
            {
                Ok(items) if !items.is_empty() => {
                    for n in items {
                        list.append(
                            &adw::ActionRow::builder()
                                .title(&n.summary)
                                .subtitle(&format!("{} — {}", n.app_name, n.body))
                                .build(),
                        );
                    }
                }
                _ => list.append(&adw::ActionRow::builder().title("No notifications").build()),
            }
        };
        populate(&list);
        let clear_btn = gtk4::Button::builder().label("Clear All").build();
        let list_c = list.clone();
        clear_btn.connect_clicked(move |_| {
            if let Ok(h) = crate::modules::notifications::NotificationHistory::open(None) {
                let _ = h.clear();
            }
            populate(&list_c);
        });
        let header = adw::HeaderBar::new();
        header.pack_end(&clear_btn);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(
            &gtk4::ScrolledWindow::builder()
                .child(&list)
                .margin_top(12)
                .margin_bottom(12)
                .margin_start(12)
                .margin_end(12)
                .build(),
        ));
        adw::ApplicationWindow::builder()
            .application(app)
            .title("Knobu Notifications")
            .default_width(460)
            .default_height(480)
            .content(&toolbar)
            .build()
            .present();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_fancyzones() -> i32 {
    let app = adw::Application::builder()
        .application_id(&format!("{APP_ID}.FancyZones"))
        .build();
    app.connect_activate(|app| {
        let group = adw::PreferencesGroup::builder()
            .title("FancyZones Layouts")
            .description("Select a preset to save in config.toml")
            .build();
        for &(preset, label) in crate::modules::windows::ZONE_PRESETS {
            let zones = crate::modules::windows::compute_zones(preset, 1920, 1080, 8, 0, 0);
            let row = adw::ActionRow::builder()
                .title(label)
                .subtitle(&format!("{} zones (preview @ 1920×1080)", zones.len()))
                .activatable(true)
                .build();
            let preset_id = preset.to_string();
            row.connect_activated(move |_| {
                let mut cfg = config::load(None);
                config::ensure_table(&mut cfg, "windows")
                    .insert("zone_preset".into(), TomlValue::String(preset_id.clone()));
                let _ = config::save(&cfg, None);
                service::reload();
            });
            group.add(&row);
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&page));
        adw::ApplicationWindow::builder()
            .application(app)
            .title("Knobu FancyZones")
            .default_width(480)
            .default_height(380)
            .content(&toolbar)
            .build()
            .present();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_shortcut_guide() -> i32 {
    let app = adw::Application::builder()
        .application_id(&format!("{APP_ID}.ShortcutGuide"))
        .build();
    app.connect_activate(|app| {
        let group = adw::PreferencesGroup::builder()
            .title("Knobu Shortcuts")
            .description("Configured global hotkeys across Wayland & X11")
            .build();
        for (keys, desc) in [
            ("Alt + Space", "Command Bar quick launcher"),
            ("Super + V", "Clipboard History"),
            ("Super + Shift + V", "Paste as Plain Text"),
            ("Super + Alt + T", "Toggle Always on Top"),
            ("Super + Shift + `", "FancyZones Layout Editor"),
            ("Super + Alt + Left / Right", "Snap Window to Zone"),
            ("Super + Alt + Up", "Maximize Active Window"),
            ("Super + Shift + A", "Toggle Microphone Mute"),
            ("Super + Shift + O", "Cycle Audio Output Device"),
            ("Super + Alt + F", "Find My Mouse Spotlight"),
            ("Super + Shift + M", "Screen Ruler"),
            ("Super + Shift + ?", "Shortcut Guide"),
        ] {
            group.add(&adw::ActionRow::builder().title(desc).subtitle(keys).build());
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&page));
        adw::ApplicationWindow::builder()
            .application(app)
            .title("Knobu Shortcut Guide")
            .default_width(500)
            .default_height(560)
            .content(&toolbar)
            .build()
            .present();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_cleaning_mode() -> i32 {
    let app = adw::Application::builder()
        .application_id(&format!("{APP_ID}.CleaningMode"))
        .build();
    app.connect_activate(|app| {
        let label = gtk4::Label::builder()
            .label("Cleaning Mode\n\nWipe your keyboard and screen safely.\nClick Exit when finished.")
            .justify(gtk4::Justification::Center)
            .css_classes(["title-2"])
            .build();
        let exit_btn = gtk4::Button::builder()
            .label("Exit Cleaning Mode")
            .halign(gtk4::Align::Center)
            .css_classes(["suggested-action", "pill"])
            .build();
        let vbox = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(24)
            .halign(gtk4::Align::Center)
            .valign(gtk4::Align::Center)
            .build();
        vbox.append(&label);
        vbox.append(&exit_btn);
        let win = adw::ApplicationWindow::builder()
            .application(app)
            .title("Knobu Cleaning Mode")
            .fullscreened(true)
            .content(&vbox)
            .build();
        let win_weak = win.downgrade();
        exit_btn.connect_clicked(move |_| {
            if let Some(w) = win_weak.upgrade() {
                w.close();
            }
        });
        win.present();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_quick_accent() -> i32 {
    let app = adw::Application::builder()
        .application_id(&format!("{APP_ID}.QuickAccent"))
        .build();
    app.connect_activate(|app| {
        let group = adw::PreferencesGroup::builder()
            .title("Quick Accent")
            .description("Reference & pick accented characters")
            .build();
        for (base, variants) in [
            ("a", "à á â ä ã å ā"),
            ("e", "è é ê ë ē"),
            ("i", "ì í î ï ī"),
            ("o", "ò ó ô ö õ ō"),
            ("u", "ù ú û ü ū"),
            ("c", "ç ć č"),
            ("n", "ñ ń"),
            ("s", "ß ś š"),
        ] {
            group.add(&adw::ActionRow::builder().title(&base.to_uppercase()).subtitle(variants).build());
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&page));
        adw::ApplicationWindow::builder()
            .application(app)
            .title("Knobu Quick Accent")
            .default_width(380)
            .default_height(460)
            .content(&toolbar)
            .build()
            .present();
    });
    app.run_with_args::<&str>(&[]).into()
}

fn run_screenshot_overlay(app_id_suffix: &str, title: &str) -> i32 {
    let tmp = std::env::temp_dir().join(format!("knobu-{}-{}.png", app_id_suffix.to_lowercase(), std::process::id()));
    let ok = std::process::Command::new("grim")
        .arg(&tmp)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        eprintln!("Screen capture failed (requires grim on Wayland).");
        return 1;
    }

    let app = adw::Application::builder()
        .application_id(&format!("{APP_ID}.{app_id_suffix}"))
        .build();
    let img_path = tmp.clone();
    let title_s = title.to_string();
    app.connect_activate(move |app| {
        let picture = gtk4::Picture::for_filename(&img_path);
        let scroller = gtk4::ScrolledWindow::builder()
            .child(&picture)
            .vexpand(true)
            .hexpand(true)
            .build();
        let close_btn = gtk4::Button::builder().label("Close").build();
        let header = adw::HeaderBar::new();
        header.pack_end(&close_btn);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&scroller));

        let win = adw::ApplicationWindow::builder()
            .application(app)
            .title(&title_s)
            .default_width(1024)
            .default_height(640)
            .content(&toolbar)
            .build();
        let win_weak = win.downgrade();
        close_btn.connect_clicked(move |_| {
            if let Some(w) = win_weak.upgrade() {
                w.close();
            }
        });
        win.present();
    });
    let code = app.run_with_args::<&str>(&[]).into();
    let _ = std::fs::remove_file(&tmp);
    code
}

pub fn run_screen_ruler() -> i32 {
    run_screenshot_overlay("ScreenRuler", "Knobu Screen Ruler")
}

pub fn run_zoomit() -> i32 {
    run_screenshot_overlay("ZoomIt", "Knobu ZoomIt")
}
