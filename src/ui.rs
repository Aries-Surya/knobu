//! Native GTK4 + Libadwaita UI matching Knobu's original theme, sidebar, Dashboard, and pages.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use toml::Value as TomlValue;

use crate::{config, service, APP_ID, VERSION};

const CSS: &str = r#"
.tile {
  color: @window_fg_color;
  background-color: alpha(@window_fg_color, 0.08);
  border-radius: 9px;
  min-width: 28px;
  min-height: 28px;
}
.tile.small { min-width: 26px; min-height: 26px; border-radius: 7px; }
.tile.medium { min-width: 40px; min-height: 40px; border-radius: 11px; }
.tile.large { min-width: 60px; min-height: 60px; border-radius: 16px; }
row:selected .tile { background-color: @accent_bg_color; color: @accent_fg_color; }

.hero { padding: 6px 2px 18px 2px; }
.hero-subtitle { font-size: 1.05em; }

.module-card {
  padding: 18px;
  border-radius: 16px;
  transition: box-shadow 150ms ease;
}
flowbox.module-grid > flowboxchild,
flowbox.module-grid > flowboxchild:hover,
flowbox.module-grid > flowboxchild:active,
flowbox.module-grid > flowboxchild:selected,
flowbox.module-grid > flowboxchild:focus,
flowbox.module-grid > flowboxchild:focus-visible {
  padding: 0;
  background: none;
  box-shadow: none;
  outline: none;
}
flowbox.module-grid > flowboxchild:hover .module-card {
  box-shadow: inset 0 0 0 1px alpha(@window_fg_color, 0.15);
}
flowbox.module-grid > flowboxchild:focus-visible .module-card {
  box-shadow: inset 0 0 0 2px @accent_color;
}
.module-card .summary { font-size: 0.9em; }

.keycap {
  font-family: monospace;
  font-weight: 700;
  font-size: 0.85em;
  padding: 2px 8px;
  border-radius: 6px;
  background-color: alpha(@window_fg_color, 0.08);
  box-shadow: inset 0 -2px alpha(@window_fg_color, 0.14);
}

.pill {
  border-radius: 999px;
  padding: 4px 12px;
  font-weight: 700;
  font-size: 0.9em;
}
.pill.running { background-color: alpha(@success_color, 0.15); color: @success_color; }
.pill.stopped { background-color: alpha(@window_fg_color, 0.08); }

.dot {
  min-width: 8px;
  min-height: 8px;
  border-radius: 999px;
  background-color: alpha(@window_fg_color, 0.2);
}
.dot.on { background-color: @success_color; }

.sidebar-heading {
  font-size: 0.8em;
  font-weight: 700;
  letter-spacing: 0.06em;
  margin: 14px 18px 4px 18px;
}
.sidebar-footer { padding: 10px 18px 14px 18px; font-size: 0.9em; }

.sysmon-card {
  padding: 16px 18px 14px 18px;
  border-radius: 14px;
}
.sysmon-value {
  font-size: 1.35em;
  font-weight: 800;
  font-feature-settings: "tnum";
}
.sysmon-chart {
  border-radius: 10px;
  background-color: alpha(@window_fg_color, 0.035);
  border: 1px solid alpha(@window_fg_color, 0.08);
}
.sysmon-dot {
  min-width: 9px;
  min-height: 9px;
  border-radius: 999px;
}
.sysmon-dot.cpu { background-color: #3584e4; }
.sysmon-dot.mem { background-color: #9141ac; }
.sysmon-dot.disk { background-color: #e68f24; }
.sysmon-dot.net { background-color: #2ec27e; }
"#;

#[derive(Clone, Copy)]
struct ModuleMeta {
    id: &'static str,
    name: &'static str,
    icon: &'static str,
    description: &'static str,
    summary: &'static str,
    hotkey: &'static str,
    default_enabled: bool,
}

const MODULES: &[ModuleMeta] = &[
    ModuleMeta { id: "touchpad", name: "Touchpad", icon: "knobu-touchpad-symbolic", description: "3 and 4-finger gestures for volume, media, and multitasking.", summary: "3 and 4-finger swipes · volume, media and multitasking", hotkey: "", default_enabled: true },
    ModuleMeta { id: "keyboard", name: "Keyboard", icon: "knobu-keyboard-symbolic", description: "Remap keys, expand text snippets, and guard against accidental quit.", summary: "Remaps, snippets and protection", hotkey: "", default_enabled: true },
    ModuleMeta { id: "mouse", name: "Mouse", icon: "input-mouse-symbolic", description: "Smooth scrolling, independent wheel inversion, and debounce filter.", summary: "Smooth scrolling and debounce filter", hotkey: "", default_enabled: true },
    ModuleMeta { id: "awake", name: "Awake", icon: "knobu-awake-symbolic", description: "Keep your computer awake without changing power settings.", summary: "Off", hotkey: "", default_enabled: false },
    ModuleMeta { id: "clipboard", name: "Clipboard History", icon: "edit-paste-symbolic", description: "Searchable SQLite history, plain paste, and URL tracking cleaner.", summary: "", hotkey: "Super+V", default_enabled: true },
    ModuleMeta { id: "commandbar", name: "Command Bar", icon: "system-search-symbolic", description: "Fast omnibar launcher, calculator, units, and emoji picker.", summary: "", hotkey: "Alt+Space", default_enabled: true },
    ModuleMeta { id: "notifications", name: "Notifications", icon: "preferences-system-notifications-symbolic", description: "Top tray IP and AWS status plus Mac-style notification center.", summary: "Top tray IP and AWS status · Mac-style notifications", hotkey: "", default_enabled: true },
    ModuleMeta { id: "sound", name: "Sound Suite", icon: "audio-volume-high-symbolic", description: "Per-app PipeWire mixer, global mic mute, and output switcher.", summary: "Per-app mixer · mic mute · output switch", hotkey: "Super+Shift+A", default_enabled: true },
    ModuleMeta { id: "windows", name: "Window Management", icon: "view-grid-symbolic", description: "FancyZones layouts, zone snapping, and Always on Top.", summary: "FancyZones · Always on Top", hotkey: "Super+Alt+T", default_enabled: true },
    ModuleMeta { id: "sysmon", name: "System Monitor", icon: "utilities-system-monitor-symbolic", description: "Real-time CPU, RAM, thermal, network metrics, and health alerts.", summary: "CPU, RAM, thermal & battery alerts", hotkey: "", default_enabled: true },
    ModuleMeta { id: "automation", name: "Automations", icon: "media-playlist-repeat-symbolic", description: "Rule-based triggers, conditions, and actions (Shortcuts style).", summary: "When X happens → Do Y", hotkey: "", default_enabled: true },
    ModuleMeta { id: "powertools", name: "PowerTools", icon: "preferences-other-symbolic", description: "Quick maintenance utilities, media tools, and workspaces.", summary: "Media, cleaner, cron & workspaces", hotkey: "", default_enabled: true },
    ModuleMeta { id: "colorpicker", name: "Color Picker", icon: "knobu-colorpicker-symbolic", description: "Pick a colour anywhere on screen and copy HEX, RGB, or HSL.", summary: "", hotkey: "Super+Shift+C", default_enabled: true },
    ModuleMeta { id: "textextractor", name: "Text Extractor", icon: "knobu-textextractor-symbolic", description: "Select a screen area and copy its text using OCR.", summary: "", hotkey: "Super+Shift+T", default_enabled: true },
];

struct PageEntry {
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    section: &'static str,
}

fn page_entries() -> Vec<PageEntry> {
    let mut list = vec![
        PageEntry { id: "dashboard", title: "Dashboard", icon: "knobu-dashboard-symbolic", section: "top" },
        PageEntry { id: "devops", title: "DevOps on Cloud", icon: "network-server-symbolic", section: "tools" },
        PageEntry { id: "systools", title: "System Tools", icon: "utilities-terminal-symbolic", section: "tools" },
        PageEntry { id: "preferences", title: "Appearance & System", icon: "preferences-desktop-theme-symbolic", section: "tools" },
    ];
    for m in MODULES {
        list.push(PageEntry { id: m.id, title: m.name, icon: m.icon, section: "modules" });
    }
    list.push(PageEntry { id: "general", title: "General", icon: "knobu-general-symbolic", section: "bottom" });
    list
}

fn apply_style() {
    let Some(display) = gdk::Display::default() else { return };
    let theme = gtk4::IconTheme::for_display(&display);
    let user_icons = crate::config::data_dir().join("icons");
    for dir in [
        Path::new("data/icons/ui"),
        user_icons.as_path(),
        Path::new("/usr/share/knobu/icons"),
    ] {
        if dir.is_dir() {
            theme.add_search_path(dir);
        }
    }
    let provider = gtk4::CssProvider::new();
    provider.load_from_data(CSS);
    gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
}

fn tile(icon_name: &str, size: &str) -> gtk4::Image {
    let px = match size {
        "small" => 16,
        "medium" => 22,
        "large" => 32,
        _ => 18,
    };
    gtk4::Image::builder()
        .icon_name(icon_name)
        .pixel_size(px)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .css_classes(["tile", size])
        .build()
}

fn keycaps(hotkey: &str) -> gtk4::Box {
    let bx = gtk4::Box::builder().spacing(4).halign(gtk4::Align::Start).build();
    for part in hotkey.split('+') {
        bx.append(&gtk4::Label::builder().label(part.trim()).css_classes(["keycap"]).build());
    }
    bx
}

fn is_mod_enabled(id: &str, default_val: bool) -> bool {
    config::load(None)
        .get(id)
        .and_then(|v| v.as_table())
        .map(|t| config::get_bool(t, "enabled", default_val))
        .unwrap_or(default_val)
}

fn set_mod_enabled(id: &str, enabled: bool) {
    let mut cfg = config::load(None);
    config::ensure_table(&mut cfg, id).insert("enabled".into(), TomlValue::Boolean(enabled));
    let _ = config::save(&cfg, None);
    service::reload();
}

#[derive(Clone)]
struct DraftState {
    pending: Rc<RefCell<toml::Table>>,
    banner: adw::Banner,
}

impl DraftState {
    fn new(module_id: &str) -> Self {
        let banner = adw::Banner::builder()
            .title("Unsaved draft changes")
            .button_label("Apply")
            .revealed(false)
            .build();
        let pending: Rc<RefCell<toml::Table>> = Rc::new(RefCell::new(toml::Table::new()));
        let mid = module_id.to_string();
        let p_apply = pending.clone();
        banner.connect_button_clicked(move |b| {
            let changes = p_apply.borrow().clone();
            if !changes.is_empty() {
                let mut cfg = config::load(None);
                let tbl = config::ensure_table(&mut cfg, &mid);
                for (k, v) in changes {
                    tbl.insert(k, v);
                }
                let _ = config::save(&cfg, None);
                service::reload();
                p_apply.borrow_mut().clear();
            }
            b.set_revealed(false);
        });
        Self { pending, banner }
    }

    fn stage(&self, key: &str, val: TomlValue) {
        self.pending.borrow_mut().insert(key.to_string(), val);
        let n = self.pending.borrow().len();
        self.banner.set_title(&format!("{n} unsaved draft change{}", if n == 1 { "" } else { "s" }));
        self.banner.set_revealed(true);
    }
}

thread_local! {
    static ACTIVE_DRAFT: RefCell<Option<DraftState>> = const { RefCell::new(None) };
}

fn save_setting(mid: &str, key: &str, val: TomlValue) {
    let staged = ACTIVE_DRAFT.with(|cell| {
        if let Some(d) = cell.borrow().as_ref() {
            d.stage(key, val.clone());
            true
        } else {
            false
        }
    });
    if !staged {
        let mut cfg = config::load(None);
        config::ensure_table(&mut cfg, mid).insert(key.to_string(), val);
        let _ = config::save(&cfg, None);
        service::reload();
    }
}

fn switch_row(mid: &str, key: &str, title: &str, subtitle: &str, default: bool) -> adw::SwitchRow {
    let active = config::load(None)
        .get(mid)
        .and_then(|v| v.as_table())
        .map(|t| config::get_bool(t, key, default))
        .unwrap_or(default);
    let row = adw::SwitchRow::builder()
        .title(title)
        .subtitle(subtitle)
        .active(active)
        .build();
    let (m, k) = (mid.to_string(), key.to_string());
    row.connect_active_notify(move |r| {
        save_setting(&m, &k, TomlValue::Boolean(r.is_active()));
    });
    row
}

fn spin_row(mid: &str, key: &str, title: &str, subtitle: &str, min: f64, max: f64, step: f64, digits: u32, default: f64) -> adw::SpinRow {
    let val = config::load(None)
        .get(mid)
        .and_then(|v| v.as_table())
        .map(|t| config::get_f64(t, key, default))
        .unwrap_or(default);
    let row = adw::SpinRow::with_range(min, max, step);
    row.set_digits(digits);
    row.set_title(title);
    row.set_subtitle(subtitle);
    row.set_value(val);
    let (m, k) = (mid.to_string(), key.to_string());
    row.connect_value_notify(move |r| {
        let v = if digits == 0 {
            TomlValue::Integer(r.value().round() as i64)
        } else {
            TomlValue::Float((r.value() * 10f64.powi(digits as i32)).round() / 10f64.powi(digits as i32))
        };
        save_setting(&m, &k, v);
    });
    row
}

fn entry_row(mid: &str, key: &str, title: &str, default: &str) -> adw::EntryRow {
    let val = config::load(None)
        .get(mid)
        .and_then(|v| v.as_table())
        .map(|t| config::get_str(t, key, default).to_string())
        .unwrap_or_else(|| default.to_string());
    let row = adw::EntryRow::builder().title(title).text(&val).show_apply_button(false).build();
    let (m, k) = (mid.to_string(), key.to_string());
    row.connect_changed(move |r| {
        save_setting(&m, &k, TomlValue::String(r.text().trim().to_string()));
    });
    row
}

fn combo_row(mid: &str, key: &str, title: &str, subtitle: &str, options: &[(&str, &str)], default: &str) -> adw::ComboRow {
    let labels: Vec<&str> = options.iter().map(|(_, l)| *l).collect();
    let ids: Vec<String> = options.iter().map(|(id, _)| id.to_string()).collect();
    let cur = config::load(None)
        .get(mid)
        .and_then(|v| v.as_table())
        .map(|t| config::get_str(t, key, default).to_string())
        .unwrap_or_else(|| default.to_string());
    let selected = ids.iter().position(|x| x == &cur).unwrap_or(0) as u32;
    let model = gtk4::StringList::new(&labels);
    let row = adw::ComboRow::builder()
        .title(title)
        .subtitle(subtitle)
        .model(&model)
        .selected(selected)
        .build();
    let (m, k) = (mid.to_string(), key.to_string());
    row.connect_selected_notify(move |r| {
        if let Some(id) = ids.get(r.selected() as usize) {
            save_setting(&m, &k, TomlValue::String(id.clone()));
        }
    });
    row
}

pub fn run() -> i32 {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| apply_style());
    app.connect_activate(|app| build_main_window(app).present());
    app.run_with_args::<&str>(&[]).into()
}

fn build_main_window(app: &adw::Application) -> adw::ApplicationWindow {
    let entries = page_entries();
    let split = adw::NavigationSplitView::builder()
        .min_sidebar_width(240.0)
        .max_sidebar_width(280.0)
        .build();

    let dots: Rc<RefCell<HashMap<String, gtk4::Box>>> = Rc::new(RefCell::new(HashMap::new()));
    let rows: Rc<RefCell<HashMap<String, (gtk4::ListBox, gtk4::ListBoxRow)>>> = Rc::new(RefCell::new(HashMap::new()));
    let lists: Rc<RefCell<Vec<gtk4::ListBox>>> = Rc::new(RefCell::new(Vec::new()));

    let footer_dot = gtk4::Box::builder().css_classes(["dot"]).valign(gtk4::Align::Center).build();
    let footer_label = gtk4::Label::builder().xalign(0.0).css_classes(["dim-label"]).build();
    let refresh_footer = {
        let fd = footer_dot.clone();
        let fl = footer_label.clone();
        move || {
            let running = service::is_active();
            fl.set_label(if running { "Service running" } else { "Service stopped" });
            fd.set_css_classes(if running { &["dot", "on"] } else { &["dot"] });
        }
    };
    refresh_footer();

    let navigate: Rc<RefCell<Option<Box<dyn Fn(&str)>>>> = Rc::new(RefCell::new(None));
    let build_section = |section: &str, with_dots: bool| -> gtk4::ListBox {
        let lb = gtk4::ListBox::builder().css_classes(["navigation-sidebar"]).build();
        for e in entries.iter().filter(|x| x.section == section) {
            let bx = gtk4::Box::builder().spacing(12).margin_top(3).margin_bottom(3).build();
            bx.append(&tile(e.icon, "small"));
            bx.append(&gtk4::Label::builder().label(e.title).xalign(0.0).hexpand(true).build());
            if with_dots {
                let on = MODULES
                    .iter()
                    .find(|m| m.id == e.id)
                    .map(|m| is_mod_enabled(m.id, m.default_enabled))
                    .unwrap_or(true);
                let dot = gtk4::Box::builder()
                    .css_classes(if on { vec!["dot", "on"] } else { vec!["dot"] })
                    .valign(gtk4::Align::Center)
                    .tooltip_text(if on { "On" } else { "Off" })
                    .build();
                dots.borrow_mut().insert(e.id.to_string(), dot.clone());
                bx.append(&dot);
            }
            let row = gtk4::ListBoxRow::builder().child(&bx).build();
            row.set_widget_name(e.id);
            rows.borrow_mut().insert(e.id.to_string(), (lb.clone(), row.clone()));
            lb.append(&row);
        }
        let lists_c = lists.clone();
        let split_c = split.clone();
        let dots_c = dots.clone();
        let nav_c = navigate.clone();
        let fd_c = footer_dot.clone();
        let fl_c = footer_label.clone();
        lb.connect_row_selected(move |this_lb, opt_row| {
            let Some(row) = opt_row else { return };
            for other in lists_c.borrow().iter() {
                if other != this_lb {
                    other.unselect_all();
                }
            }
            let page_id = row.widget_name().to_string();
            let title = page_entries()
                .into_iter()
                .find(|p| p.id == page_id)
                .map(|p| p.title)
                .unwrap_or("Knobu");
            let content = build_page(&page_id, dots_c.clone(), nav_c.clone());
            let view = adw::ToolbarView::new();
            let hb = adw::HeaderBar::builder().show_title(page_id != "dashboard").build();
            view.add_top_bar(&hb);
            view.set_content(Some(&content));
            split_c.set_content(Some(&adw::NavigationPage::new(&view, title)));
            split_c.set_show_content(true);
            let running = service::is_active();
            fl_c.set_label(if running { "Service running" } else { "Service stopped" });
            fd_c.set_css_classes(if running { &["dot", "on"] } else { &["dot"] });
        });
        lists.borrow_mut().push(lb.clone());
        lb
    };

    let rows_for_nav = rows.clone();
    *navigate.borrow_mut() = Some(Box::new(move |page_id: &str| {
        if let Some((lb, row)) = rows_for_nav.borrow().get(page_id) {
            lb.select_row(Some(row));
        }
    }));

    let body = gtk4::Box::builder().orientation(gtk4::Orientation::Vertical).build();
    body.append(&build_section("top", false));
    body.append(&gtk4::Label::builder().label("TOOLS & PREFERENCES").xalign(0.0).css_classes(["sidebar-heading", "dim-label"]).build());
    body.append(&build_section("tools", false));
    body.append(&gtk4::Label::builder().label("MODULES").xalign(0.0).css_classes(["sidebar-heading", "dim-label"]).build());
    body.append(&build_section("modules", true));

    let footer = gtk4::Box::builder().orientation(gtk4::Orientation::Vertical).build();
    footer.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    footer.append(&build_section("bottom", false));
    let status_bx = gtk4::Box::builder().spacing(8).css_classes(["sidebar-footer"]).build();
    status_bx.append(&footer_dot);
    status_bx.append(&footer_label);
    footer.append(&status_bx);

    let menu = gio::Menu::new();
    menu.append(Some("About Knobu"), Some("app.about"));
    menu.append(Some("Quit"), Some("app.quit"));
    let sb_header = adw::HeaderBar::new();
    sb_header.pack_end(
        &gtk4::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .menu_model(&menu)
            .tooltip_text("Main menu")
            .build(),
    );
    let sb_view = adw::ToolbarView::new();
    sb_view.add_top_bar(&sb_header);
    sb_view.set_content(Some(
        &gtk4::ScrolledWindow::builder()
            .child(&body)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .build(),
    ));
    sb_view.add_bottom_bar(&footer);
    split.set_sidebar(Some(&adw::NavigationPage::new(&sb_view, "Knobu")));

    let win = adw::ApplicationWindow::builder()
        .application(app)
        .title("Knobu")
        .default_width(1040)
        .default_height(720)
        .content(&split)
        .build();

    let about_act = gio::SimpleAction::new("about", None);
    let win_weak = win.downgrade();
    about_act.connect_activate(move |_, _| {
        if let Some(w) = win_weak.upgrade() {
            adw::AboutDialog::builder()
                .application_name("Knobu")
                .application_icon(APP_ID)
                .version(VERSION)
                .developer_name("Knobu contributors")
                .website("https://github.com/Aries-Surya/knobu")
                .issue_url("https://github.com/Aries-Surya/knobu/issues")
                .comments("PowerToys-style utilities for Ubuntu and its flavours.")
                .license_type(gtk4::License::Gpl30)
                .build()
                .present(Some(&w));
        }
    });
    app.add_action(&about_act);

    let quit_act = gio::SimpleAction::new("quit", None);
    let app_weak = app.downgrade();
    quit_act.connect_activate(move |_, _| {
        if let Some(a) = app_weak.upgrade() {
            a.quit();
        }
    });
    app.add_action(&quit_act);
    app.set_accels_for_action("app.quit", &["<primary>q"]);

    if let Some(nav) = navigate.borrow().as_ref() {
        nav("dashboard");
    }

    glib::timeout_add_seconds_local(3, move || {
        let running = service::is_active();
        footer_label.set_label(if running { "Service running" } else { "Service stopped" });
        footer_dot.set_css_classes(if running { &["dot", "on"] } else { &["dot"] });
        glib::ControlFlow::Continue
    });

    win
}

fn build_page(
    page_id: &str,
    dots: Rc<RefCell<HashMap<String, gtk4::Box>>>,
    navigate: Rc<RefCell<Option<Box<dyn Fn(&str)>>>>,
) -> gtk4::Widget {
    match page_id {
        "dashboard" => build_dashboard(dots, navigate).upcast(),
        "devops" => build_devops_page().upcast(),
        "systools" => build_systools_page().upcast(),
        "preferences" => build_preferences_page().upcast(),
        "general" => build_general_page().upcast(),
        id => build_module_page(id, dots).upcast(),
    }
}

fn build_dashboard(
    dots: Rc<RefCell<HashMap<String, gtk4::Box>>>,
    navigate: Rc<RefCell<Option<Box<dyn Fn(&str)>>>>,
) -> gtk4::ScrolledWindow {
    let content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(18)
        .margin_top(24)
        .margin_bottom(32)
        .margin_start(12)
        .margin_end(12)
        .build();

    // Hero header
    let hero = gtk4::Box::builder().spacing(20).css_classes(["hero"]).build();
    let app_img = gtk4::Image::builder().icon_name(APP_ID).pixel_size(72).build();
    hero.append(&app_img);
    let hero_text = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(6)
        .valign(gtk4::Align::Center)
        .hexpand(true)
        .build();
    hero_text.append(&gtk4::Label::builder().label("Knobu").xalign(0.0).css_classes(["title-1"]).build());
    hero_text.append(
        &gtk4::Label::builder()
            .label("Power tools for your Ubuntu desktop.")
            .xalign(0.0)
            .css_classes(["dim-label", "hero-subtitle"])
            .build(),
    );
    hero.append(&hero_text);

    // Service status pill + Start/Stop button
    let status_box = gtk4::Box::builder().spacing(10).valign(gtk4::Align::Center).build();
    let pill = gtk4::Label::builder().css_classes(["pill"]).build();
    let svc_btn = gtk4::Button::builder().valign(gtk4::Align::Center).css_classes(["pill"]).build();
    let refresh_pill = {
        let p = pill.clone();
        let b = svc_btn.clone();
        move || {
            let running = service::is_active();
            p.set_label(if running { "● Running" } else { "● Stopped" });
            p.set_css_classes(if running { &["pill", "running"] } else { &["pill", "stopped"] });
            b.set_label(if running { "Stop" } else { "Start" });
            b.set_css_classes(if running { &["pill"] } else { &["pill", "suggested-action"] });
        }
    };
    refresh_pill();
    let rp_click = refresh_pill.clone();
    svc_btn.connect_clicked(move |_| {
        if service::is_active() {
            service::stop();
        } else {
            service::set_autostart(true);
            service::start();
        }
        let rp = rp_click.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || rp());
    });
    status_box.append(&pill);
    status_box.append(&svc_btn);
    hero.append(&status_box);
    content.append(&hero);

    content.append(&gtk4::Label::builder().label("Modules").xalign(0.0).css_classes(["title-4"]).build());

    let grid = gtk4::FlowBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .activate_on_single_click(true)
        .column_spacing(12)
        .row_spacing(12)
        .css_classes(["module-grid"])
        .build();

    for m in MODULES {
        let card = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(10)
            .css_classes(["card", "module-card"])
            .build();
        card.set_widget_name(m.id);
        let top = gtk4::Box::builder().spacing(12).build();
        top.append(&tile(m.icon, "medium"));
        top.append(&gtk4::Box::builder().hexpand(true).build());
        let sw = gtk4::Switch::builder()
            .valign(gtk4::Align::Center)
            .active(is_mod_enabled(m.id, m.default_enabled))
            .tooltip_text(format!("Turn {} on or off", m.name))
            .build();
        let mod_id = m.id.to_string();
        let dots_c = dots.clone();
        sw.connect_active_notify(move |s| {
            let on = s.is_active();
            set_mod_enabled(&mod_id, on);
            if let Some(dot) = dots_c.borrow().get(&mod_id) {
                dot.set_css_classes(if on { &["dot", "on"] } else { &["dot"] });
                dot.set_tooltip_text(Some(if on { "On" } else { "Off" }));
            }
        });
        top.append(&sw);
        card.append(&top);
        card.append(&gtk4::Label::builder().label(m.name).xalign(0.0).css_classes(["heading"]).build());
        card.append(
            &gtk4::Label::builder()
                .label(m.description)
                .xalign(0.0)
                .wrap(true)
                .lines(3)
                .max_width_chars(26)
                .ellipsize(gtk4::pango::EllipsizeMode::End)
                .css_classes(["dim-label"])
                .vexpand(true)
                .valign(gtk4::Align::Start)
                .build(),
        );
        if !m.hotkey.is_empty() {
            card.append(&keycaps(m.hotkey));
        } else if !m.summary.is_empty() {
            card.append(
                &gtk4::Label::builder()
                    .label(m.summary)
                    .xalign(0.0)
                    .css_classes(["dim-label", "summary"])
                    .build(),
            );
        }
        card.set_cursor_from_name(Some("pointer"));
        grid.insert(&card, -1);
    }

    grid.connect_child_activated(move |_, child| {
        if let Some(w) = child.child() {
            let target = w.widget_name().to_string();
            if let Some(nav) = navigate.borrow().as_ref() {
                nav(&target);
            }
        }
    });

    content.append(&grid);
    let clamp = adw::Clamp::builder()
        .maximum_size(980)
        .tightening_threshold(700)
        .child(&content)
        .build();
    gtk4::ScrolledWindow::builder()
        .child(&clamp)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .build()
}

fn build_module_page(id: &str, dots: Rc<RefCell<HashMap<String, gtk4::Box>>>) -> gtk4::Box {
    let draft = DraftState::new(id);
    ACTIVE_DRAFT.with(|cell| *cell.borrow_mut() = Some(draft.clone()));

    let wrapper = gtk4::Box::builder().orientation(gtk4::Orientation::Vertical).build();
    wrapper.append(&draft.banner);

    let page = adw::PreferencesPage::new();
    page.set_vexpand(true);
    let Some(m) = MODULES.iter().find(|x| x.id == id) else {
        ACTIVE_DRAFT.with(|cell| *cell.borrow_mut() = None);
        wrapper.append(&page);
        return wrapper;
    };

    let header_group = adw::PreferencesGroup::builder()
        .title(m.name)
        .description(m.description)
        .build();

    let enabled = is_mod_enabled(m.id, m.default_enabled);
    let en_row = adw::SwitchRow::builder()
        .title(format!("Enable {}", m.name))
        .subtitle(if enabled { "Active" } else { "Disabled" })
        .active(enabled)
        .build();
    let mod_id = m.id.to_string();
    en_row.connect_active_notify(move |r| {
        let on = r.is_active();
        set_mod_enabled(&mod_id, on);
        r.set_subtitle(if on { "Active" } else { "Disabled" });
        if let Some(dot) = dots.borrow().get(&mod_id) {
            dot.set_css_classes(if on { &["dot", "on"] } else { &["dot"] });
        }
    });
    header_group.add(&en_row);

    let cfg = config::load(None);
    let bypassed = cfg
        .get(m.id)
        .and_then(|v| v.as_table())
        .map(|t| config::get_bool(t, "bypass", false))
        .unwrap_or(false);
    let bp_row = adw::SwitchRow::builder()
        .title("Bypass this module")
        .subtitle("Temporarily pause without turning off its setting")
        .active(bypassed)
        .build();
    let bp_id = m.id.to_string();
    bp_row.connect_active_notify(move |r| {
        let mut c = config::load(None);
        config::ensure_table(&mut c, &bp_id).insert("bypass".into(), TomlValue::Boolean(r.is_active()));
        let _ = config::save(&c, None);
        service::reload();
    });
    header_group.add(&bp_row);
    page.add(&header_group);

    // Module-specific settings & shortcuts matching the original Python options 1-to-1
    match id {
        "touchpad" => {
            let g = adw::PreferencesGroup::builder().title("Touchpad Settings").build();
            g.add(&spin_row(id, "fingers", "Gesture Fingers", "Number of fingers for volume drag & tap", 3.0, 4.0, 1.0, 0, 3.0));
            g.add(&spin_row(id, "percent_per_cm", "Sensitivity (% per cm)", "Volume change per centimetre dragged", 4.0, 40.0, 1.0, 0, 16.0));
            g.add(&switch_row(id, "grab_gestures", "Grab Gestures Exclusively", "Prevent desktop conflicts during gestures", true));
            g.add(&switch_row(id, "invert", "Invert Slide Direction", "Reverse volume up/down direction", false));
            g.add(&switch_row(id, "osd", "Show Volume OSD", "Display on-screen indicator during adjustment", true));
            g.add(&entry_row(id, "device", "Touchpad Device Path (blank = auto)", ""));
            page.add(&g);

            let actions: &[(&str, &str)] = &[
                ("none", "None"),
                ("volume_slide", "Volume Slide"),
                ("mute", "Mute / Unmute"),
                ("play_pause", "Play / Pause"),
                ("next_track", "Next Track"),
                ("previous_track", "Previous Track"),
                ("overview", "Overview / Activities"),
                ("show_desktop", "Show Desktop"),
                ("workspace_left", "Workspace Left"),
                ("workspace_right", "Workspace Right"),
            ];
            let g3 = adw::PreferencesGroup::builder().title("3-Finger Gestures").build();
            g3.add(&combo_row(id, "swipe3_up", "Swipe Up", "", actions, "volume_slide"));
            g3.add(&combo_row(id, "swipe3_down", "Swipe Down", "", actions, "volume_slide"));
            g3.add(&combo_row(id, "swipe3_left", "Swipe Left", "", actions, "previous_track"));
            g3.add(&combo_row(id, "swipe3_right", "Swipe Right", "", actions, "next_track"));
            g3.add(&combo_row(id, "tap3_action", "3-Finger Tap", "", actions, "mute"));
            page.add(&g3);

            let g4 = adw::PreferencesGroup::builder().title("4-Finger Gestures").build();
            g4.add(&combo_row(id, "swipe4_up", "Swipe Up", "", actions, "overview"));
            g4.add(&combo_row(id, "swipe4_down", "Swipe Down", "", actions, "show_desktop"));
            g4.add(&combo_row(id, "swipe4_left", "Swipe Left", "", actions, "workspace_left"));
            g4.add(&combo_row(id, "swipe4_right", "Swipe Right", "", actions, "workspace_right"));
            page.add(&g4);
        }
        "keyboard" => {
            let g = adw::PreferencesGroup::builder().title("Snippets & Protection").build();
            g.add(&switch_row(id, "enable_snippets", "Enable Text Snippets", "Expand triggers like ;date and ;time", true));
            g.add(&switch_row(id, "quit_protection", "Quit & Close Protection", "Guard against accidental Ctrl+Q / Ctrl+W", true));
            g.add(&combo_row(id, "quit_protection_mode", "Protection Mode", "", &[("hold", "Hold key"), ("double", "Double press")], "hold"));
            g.add(&spin_row(id, "quit_protection_delay", "Hold / Window Delay (s)", "Seconds to hold or press twice", 0.2, 2.0, 0.1, 1, 0.5));
            g.add(&switch_row(id, "key_debounce", "Key Chatter Debounce", "Filter rapid accidental double-taps", false));
            g.add(&spin_row(id, "key_debounce_ms", "Debounce Threshold (ms)", "Minimum gap between key repeats", 10.0, 120.0, 5.0, 0, 30.0));
            page.add(&g);
        }
        "mouse" => {
            let g = adw::PreferencesGroup::builder().title("Scrolling & Debounce").build();
            g.add(&switch_row(id, "invert_wheel", "Invert Vertical Wheel", "Independent of touchpad direction", false));
            g.add(&switch_row(id, "invert_hwheel", "Invert Horizontal Wheel", "Reverse horizontal mouse scrolling", false));
            g.add(&spin_row(id, "scroll_multiplier", "Scroll Speed Multiplier", "Scale wheel scroll distance", 0.5, 5.0, 0.1, 1, 1.0));
            g.add(&switch_row(id, "mouse_debounce", "Click Debounce Filter", "Prevent worn microswitch double-clicks", false));
            g.add(&spin_row(id, "mouse_debounce_ms", "Click Debounce (ms)", "Ignore bounces shorter than this", 10.0, 150.0, 5.0, 0, 40.0));
            page.add(&g);
            let f = adw::PreferencesGroup::builder().title("Find My Mouse").build();
            f.add(&switch_row(id, "find_my_mouse", "Enable Find My Mouse", "Spotlight cursor location", false));
            f.add(&switch_row(id, "mouse_shake_trigger", "Shake to Locate", "Shake mouse rapidly to trigger spotlight", true));
            f.add(&entry_row(id, "find_my_mouse_hotkey", "Shortcut", "super+alt+f"));
            page.add(&f);
        }
        "awake" => {
            let g = adw::PreferencesGroup::builder().title("Awake Options").build();
            g.add(&combo_row(id, "mode", "Mode", "Indefinite or timed keep-awake session", &[("indefinite", "Indefinite"), ("timed", "Timed")], "indefinite"));
            g.add(&spin_row(id, "minutes", "Timer Duration (min)", "Used when mode is Timed", 5.0, 720.0, 5.0, 0, 60.0));
            g.add(&switch_row(id, "keep_screen_on", "Keep Screen On", "Block screen blanking via ScreenSaver D-Bus", true));
            page.add(&g);
        }
        "clipboard" => {
            let g = adw::PreferencesGroup::builder().title("Shortcuts & Behaviour").build();
            g.add(&entry_row(id, "hotkey", "Clipboard History Shortcut", "super+v"));
            g.add(&entry_row(id, "plain_hotkey", "Paste Plain Shortcut", "super+shift+v"));
            g.add(&switch_row(id, "clean_urls", "Clean Tracking URLs", "Strip utm_*, fbclid, gclid, si, igshid", true));
            g.add(&switch_row(id, "strip_whitespace", "Trim Whitespace", "Strip leading/trailing spaces on copy", true));
            g.add(&switch_row(id, "ignore_passwords", "Ignore Password Managers", "Skip secret clipboard hints", true));
            g.add(&switch_row(id, "store_text", "Store Text Clips", "", true));
            g.add(&switch_row(id, "store_images", "Store Image Clips", "", true));
            g.add(&switch_row(id, "direct_paste", "Auto-Paste Selected Clip", "Simulate Ctrl+V after choosing", true));
            g.add(&switch_row(id, "exclusive", "Exclusive Shortcut Grab", "", true));
            g.add(&spin_row(id, "max_items", "Max History Items", "Unpinned items kept in SQLite", 10.0, 500.0, 10.0, 0, 50.0));
            page.add(&g);
            let r = adw::PreferencesGroup::builder().title("Recent Clips").build();
            if let Ok(clips) = crate::modules::clipboard::storage::ClipboardStorage::open(None).and_then(|d| d.list_clips("", 10)) {
                for c in clips {
                    r.add(&adw::ActionRow::builder().title(&c.preview).subtitle(&c.kind).build());
                }
            }
            page.add(&r);
        }
        "commandbar" => {
            let g = adw::PreferencesGroup::builder().title("Launcher & Shortcut").build();
            g.add(&entry_row(id, "hotkey", "Launcher Shortcut", "alt+space"));
            g.add(&switch_row(id, "exclusive", "Exclusive Shortcut Grab", "Prevent OS shortcut collisions", true));
            g.add(&switch_row(id, "override_os_shortcut", "Override OS Alt+Space", "Reclaim window menu binding", true));
            g.add(&spin_row(id, "max_results", "Max Results", "Maximum rows shown in omnibar", 3.0, 20.0, 1.0, 0, 8.0));
            page.add(&g);
            let p = adw::PreferencesGroup::builder().title("Search Providers").build();
            p.add(&switch_row(id, "enable_apps", "Applications", "Desktop .desktop app search", true));
            p.add(&switch_row(id, "enable_calc", "Calculator", "Safe math expression evaluator", true));
            p.add(&switch_row(id, "enable_converter", "Unit & Currency Converter", "e.g. 100 C in F, 16 GB in MB", true));
            p.add(&switch_row(id, "enable_emoji", "Emoji Picker (:)", "Prefix with :", true));
            p.add(&switch_row(id, "enable_shell", "Shell Commands (>)", "Prefix with >", true));
            p.add(&switch_row(id, "enable_paths", "Filesystem Paths (/ or ~/)", "Navigate folders and open files", true));
            p.add(&switch_row(id, "enable_web", "Web Search (?)", "Prefix with ? or enter URL", true));
            p.add(&switch_row(id, "enable_windows", "Open Windows (<)", "Prefix with <", true));
            p.add(&switch_row(id, "enable_system", "System Commands", "Lock, sleep, restart, Knobu tools", true));
            page.add(&p);
        }
        "notifications" => {
            let g = adw::PreferencesGroup::builder().title("Tray & Notification HUD").build();
            g.add(&switch_row(id, "show_tray", "Show System Tray Icon", "Top bar status menu with IP & AWS", true));
            g.add(&switch_row(id, "show_hud", "Floating Notification HUD", "Mac-style top-bar capsule", false));
            g.add(&switch_row(id, "dnd", "Do Not Disturb", "Silence incoming notification popups", false));
            g.add(&switch_row(id, "show_public_ip", "Show Public IP in Tray", "Auto-refresh public IP on menu open", true));
            g.add(&entry_row(id, "custom_ringtone", "Custom Ringtone Path (.ogg/.wav)", ""));
            page.add(&g);
            let r = adw::PreferencesGroup::builder().title("Recent Notifications").build();
            if let Ok(items) = crate::modules::notifications::NotificationHistory::open(None).and_then(|h| h.list_recent(10)) {
                for n in items {
                    r.add(&adw::ActionRow::builder().title(&n.summary).subtitle(&format!("{} — {}", n.app_name, n.body)).build());
                }
            }
            page.add(&r);
        }
        "sound" => {
            use crate::modules::sound;
            let g = adw::PreferencesGroup::builder()
                .title("Microphone and Output Controls")
                .description("Global microphone mute, output device switcher, and hearing protection.")
                .build();
            g.add(&entry_row(id, "mic_mute_hotkey", "Global Mic Mute Shortcut", "super+shift+a"));
            g.add(&entry_row(id, "switch_output_hotkey", "Switch Output Device Shortcut", "super+shift+o"));
            g.add(&switch_row(id, "auto_lower_on_disconnect", "Headphone Disconnect Safety", "Automatically lower speaker volume when Bluetooth/wired headphones disconnect", true));
            g.add(&spin_row(id, "safe_speaker_volume", "Safe Speaker Volume (%)", "Target volume percentage when switching back to speakers", 5.0, 80.0, 5.0, 0, 35.0));
            g.add(&switch_row(id, "block_bt_music_autostart", "Music App Blocker", "Prevent unintended media player launches on Bluetooth reconnect", false));

            let (_mic_vol, mic_muted) = sound::get_mic_status();
            let mic_row = adw::ActionRow::builder()
                .use_markup(false)
                .title("Microphone Status")
                .subtitle(if mic_muted { "Muted" } else { "Active (Live)" })
                .build();
            let mic_btn = gtk4::Button::builder()
                .label("Toggle Mic Mute")
                .valign(gtk4::Align::Center)
                .css_classes(["pill"])
                .build();
            let mic_row_c = mic_row.clone();
            mic_btn.connect_clicked(move |_| {
                let msg = sound::toggle_mic_mute().unwrap_or_else(|e| e);
                mic_row_c.set_subtitle(&msg);
            });
            mic_row.add_suffix(&mic_btn);
            g.add(&mic_row);
            page.add(&g);

            let (sinks, _sources, _streams) = sound::list_audio_state();
            if !sinks.is_empty() {
                let sink_group = adw::PreferencesGroup::builder().title("Output Devices").build();
                let names: Vec<&str> = sinks.iter().map(|s| s.name.as_str()).collect();
                let model = gtk4::StringList::new(&names);
                let def_idx = sinks.iter().position(|s| s.is_default).unwrap_or(0) as u32;
                let sink_ids: Rc<Vec<i32>> = Rc::new(sinks.iter().map(|s| s.id).collect());
                let sel = adw::ComboRow::builder()
                    .use_markup(false)
                    .title("Default Output Sink")
                    .model(&model)
                    .selected(def_idx)
                    .build();
                let sink_ids_c = Rc::clone(&sink_ids);
                sel.connect_selected_notify(move |r| {
                    if let Some(&sid) = sink_ids_c.get(r.selected() as usize) {
                        let _ = sound::set_default_sink(sid);
                    }
                });
                sink_group.add(&sel);
                page.add(&sink_group);
            }

            let mixer_group = adw::PreferencesGroup::builder()
                .title("Per-App Volume Mixer (up to 150%)")
                .description("Independent volume sliders and mute toggles for active playback streams.")
                .build();
            let mixer_rows: Rc<RefCell<Vec<gtk4::Widget>>> = Rc::new(RefCell::new(Vec::new()));
            let rebuild_mixer: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
            let mixer_group_c = mixer_group.clone();
            let mixer_rows_c = Rc::clone(&mixer_rows);
            let rebuild_ref = Rc::clone(&rebuild_mixer);
            let do_rebuild: Rc<dyn Fn()> = Rc::new(move || {
                for w in mixer_rows_c.borrow_mut().drain(..) {
                    mixer_group_c.remove(&w);
                }
                let (_, _, cur_streams) = sound::list_audio_state();
                if cur_streams.is_empty() {
                    let empty = adw::ActionRow::builder()
                        .use_markup(false)
                        .title("No active application audio streams")
                        .subtitle("Play audio in a browser or media app, then refresh")
                        .build();
                    mixer_group_c.add(&empty);
                    mixer_rows_c.borrow_mut().push(empty.upcast());
                    return;
                }
                for st in cur_streams {
                    let sub = if st.muted {
                        format!("{}% (Muted)", st.volume)
                    } else {
                        format!("{}%", st.volume)
                    };
                    let row = adw::ActionRow::builder()
                        .use_markup(false)
                        .title(&st.app_name)
                        .subtitle(&sub)
                        .build();
                    let scale = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 150.0, 5.0);
                    scale.set_value(st.volume as f64);
                    scale.set_size_request(180, -1);
                    scale.set_valign(gtk4::Align::Center);
                    let sid = st.id;
                    let row_c = row.clone();
                    scale.connect_value_changed(move |sc| {
                        let val = sc.value().round() as i32;
                        let _ = sound::set_stream_volume(sid, val);
                        row_c.set_subtitle(&format!("{val}%"));
                    });
                    let mute_b = gtk4::Button::builder()
                        .icon_name(if st.muted {
                            "audio-volume-muted-symbolic"
                        } else {
                            "audio-volume-high-symbolic"
                        })
                        .tooltip_text("Toggle mute")
                        .valign(gtk4::Align::Center)
                        .css_classes(["flat"])
                        .build();
                    let rebuild_inner = Rc::clone(&rebuild_ref);
                    mute_b.connect_clicked(move |_| {
                        let _ = sound::toggle_stream_mute(sid);
                        if let Some(f) = rebuild_inner.borrow().as_ref() {
                            f();
                        }
                    });
                    row.add_suffix(&scale);
                    row.add_suffix(&mute_b);
                    mixer_group_c.add(&row);
                    mixer_rows_c.borrow_mut().push(row.upcast());
                }
            });
            *rebuild_mixer.borrow_mut() = Some(Rc::clone(&do_rebuild));

            let ref_row = adw::ActionRow::builder()
                .use_markup(false)
                .title("Active Streams")
                .subtitle("Refresh PipeWire application streams")
                .build();
            let ref_b = gtk4::Button::builder()
                .icon_name("view-refresh-symbolic")
                .valign(gtk4::Align::Center)
                .css_classes(["flat"])
                .build();
            let do_rebuild_c = Rc::clone(&do_rebuild);
            ref_b.connect_clicked(move |_| do_rebuild_c());
            ref_row.add_suffix(&ref_b);
            mixer_group.add(&ref_row);
            do_rebuild();
            page.add(&mixer_group);
        }
        "windows" => {
            let g = adw::PreferencesGroup::builder().title("Shortcuts & Grid").build();
            g.add(&entry_row(id, "always_on_top_hotkey", "Always on Top Shortcut", "super+alt+t"));
            g.add(&entry_row(id, "fancyzones_hotkey", "FancyZones Overlay Shortcut", "super+shift+grave"));
            g.add(&entry_row(id, "snap_left_hotkey", "Snap Left Shortcut", "super+alt+left"));
            g.add(&entry_row(id, "snap_right_hotkey", "Snap Right Shortcut", "super+alt+right"));
            g.add(&entry_row(id, "maximize_hotkey", "Maximize Shortcut", "super+alt+up"));
            g.add(&combo_row(id, "zone_preset", "Active Zone Preset", "", crate::modules::windows::ZONE_PRESETS, "2col"));
            g.add(&spin_row(id, "zone_gap", "Zone Gap (px)", "Padding between snapped windows", 0.0, 64.0, 2.0, 0, 8.0));
            page.add(&g);
        }
        "sysmon" => {
            page.add(&build_live_sysmon_group());
            let g = adw::PreferencesGroup::builder()
                .title("Health Alerts & Tray Metrics")
                .description("Configure alert thresholds and top tray RAM readout")
                .build();
            g.add(&switch_row(id, "top_bar_metrics", "Show Metrics in Tray Header", "Display live RAM % in tray status line", true));
            g.add(&switch_row(id, "alerts_enabled", "Enable Hardware Health Alerts", "Desktop notifications for sustained spikes", true));
            g.add(&spin_row(id, "cpu_alert_percent", "CPU Alert Threshold (%)", "Sustained load across 2 polls", 50.0, 99.0, 5.0, 0, 90.0));
            g.add(&spin_row(id, "mem_alert_percent", "Memory Alert Threshold (%)", "", 60.0, 99.0, 5.0, 0, 95.0));
            g.add(&spin_row(id, "battery_alert_percent", "Low Battery Alert (%)", "When discharging", 5.0, 40.0, 5.0, 0, 15.0));
            g.add(&spin_row(id, "poll_seconds", "Alert Poll Interval (s)", "", 3.0, 60.0, 1.0, 0, 10.0));
            page.add(&g);
        }
        "automation" => {
            let g = adw::PreferencesGroup::builder().title("Engine Settings").build();
            g.add(&spin_row(id, "poll_seconds", "Poll Interval (s)", "How often triggers are evaluated", 2.0, 60.0, 1.0, 0, 5.0));
            page.add(&g);
            let r = adw::PreferencesGroup::builder().title("Automation Rules").build();
            let rules = crate::modules::automation::load_rules(None);
            if rules.is_empty() {
                r.add(&adw::ActionRow::builder().title("No automation rules configured").build());
            } else {
                for rule in rules {
                    r.add(&adw::ActionRow::builder().title(&rule.name).subtitle(&format!("When {}={}", rule.trigger_type, rule.trigger_value)).build());
                }
            }
            page.add(&r);
        }
        "powertools" => {
            let g = adw::PreferencesGroup::builder().title("Shortcuts & Light Switch").build();
            g.add(&entry_row(id, "hotkey", "Cleaning Mode Shortcut", "super+alt+k"));
            g.add(&entry_row(id, "ruler_hotkey", "Screen Ruler Shortcut", "super+shift+m"));
            g.add(&entry_row(id, "shortcut_guide_hotkey", "Shortcut Guide Shortcut", "super+shift+slash"));
            g.add(&entry_row(id, "zoomit_hotkey", "ZoomIt Shortcut", "super+alt+z"));
            g.add(&spin_row(id, "cleaning_duration", "Cleaning Lock Duration (s)", "", 10.0, 300.0, 10.0, 0, 30.0));
            g.add(&switch_row(id, "light_switch_enabled", "Auto Light/Dark Switch", "Switch theme automatically on schedule", false));
            g.add(&entry_row(id, "light_switch_light_start", "Light Mode Start (HH:MM)", "07:00"));
            g.add(&entry_row(id, "light_switch_dark_start", "Dark Mode Start (HH:MM)", "19:00"));
            page.add(&g);
        }
        "colorpicker" => {
            let g = adw::PreferencesGroup::builder().title("Color Picker Options").build();
            g.add(&entry_row(id, "hotkey", "Color Picker Shortcut", "super+shift+c"));
            g.add(&combo_row(id, "format", "Default Copy Format", "", &[("hex", "HEX (#RRGGBB)"), ("rgb", "RGB"), ("hsl", "HSL")], "hex"));
            page.add(&g);
        }
        "textextractor" => {
            let g = adw::PreferencesGroup::builder().title("Text Extractor (OCR) Options").build();
            g.add(&entry_row(id, "hotkey", "Text Extractor Shortcut", "super+shift+t"));
            g.add(&entry_row(id, "language", "Tesseract OCR Language", "eng"));
            page.add(&g);
        }
        _ => {}
    }

    // Clear draft hook after widgets finish building so future edits still route through
    // the active page's draft banner (cloned into each row's signal closure).
    wrapper.append(&page);
    wrapper
}

fn build_live_sysmon_group() -> adw::PreferencesGroup {
    use crate::modules::sysmon;
    const SAMPLES: usize = 60;

    fn make_graph_card(
        title: &str,
        dot_class: &str,
        color: (f64, f64, f64),
        history: Rc<RefCell<VecDeque<f64>>>,
        auto_scale: bool,
    ) -> (gtk4::Box, gtk4::Label, gtk4::Label, gtk4::DrawingArea) {
        let card = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(8)
            .hexpand(true)
            .css_classes(["card", "sysmon-card"])
            .build();

        // Header row: colored indicator + title left, tabular metric value right
        let header = gtk4::Box::builder().spacing(8).valign(gtk4::Align::Center).build();
        let title_bx = gtk4::Box::builder().spacing(8).hexpand(true).valign(gtk4::Align::Center).build();
        title_bx.append(
            &gtk4::Box::builder()
                .css_classes(["sysmon-dot", dot_class])
                .valign(gtk4::Align::Center)
                .build(),
        );
        title_bx.append(
            &gtk4::Label::builder()
                .label(title)
                .xalign(0.0)
                .css_classes(["heading"])
                .build(),
        );
        header.append(&title_bx);

        let val_lbl = gtk4::Label::builder()
            .label("—")
            .xalign(1.0)
            .width_chars(9)
            .css_classes(["sysmon-value"])
            .build();
        header.append(&val_lbl);
        card.append(&header);

        // Rounded chart container with clipped Cairo sparkline
        let area = gtk4::DrawingArea::builder()
            .content_height(104)
            .hexpand(true)
            .css_classes(["sysmon-chart"])
            .build();
        area.set_draw_func(move |_a, cr, width, height| {
            let w = width as f64;
            let h = height as f64;
            let pad = 6.0;
            let inner_h = (h - 2.0 * pad).max(1.0);
            let data = history.borrow();

            // Subtle dashed horizontal grid lines at 25%, 50%, 75%
            cr.set_source_rgba(0.5, 0.5, 0.5, 0.18);
            cr.set_line_width(1.0);
            cr.set_dash(&[3.0, 4.0], 0.0);
            for i in 1..4 {
                let y = pad + inner_h * (i as f64) / 4.0;
                cr.move_to(0.0, y);
                cr.line_to(w, y);
                let _ = cr.stroke();
            }
            cr.set_dash(&[], 0.0);

            if data.len() < 2 {
                return;
            }
            let max_val = if auto_scale {
                data.iter().copied().fold(10.0_f64, f64::max) * 1.15
            } else {
                100.0
            };
            let step = w / ((SAMPLES - 1) as f64);
            let offset = (SAMPLES.saturating_sub(data.len())) as f64 * step;

            // Soft filled area
            cr.move_to(offset, h);
            for (i, &v) in data.iter().enumerate() {
                let x = offset + (i as f64) * step;
                let y = pad + inner_h * (1.0 - (v / max_val).clamp(0.0, 1.0));
                cr.line_to(x, y);
            }
            let last_x = offset + ((data.len() - 1) as f64) * step;
            cr.line_to(last_x, h);
            cr.close_path();
            cr.set_source_rgba(color.0, color.1, color.2, 0.18);
            let _ = cr.fill();

            // Crisp line stroke
            for (i, &v) in data.iter().enumerate() {
                let x = offset + (i as f64) * step;
                let y = pad + inner_h * (1.0 - (v / max_val).clamp(0.0, 1.0));
                if i == 0 {
                    cr.move_to(x, y);
                } else {
                    cr.line_to(x, y);
                }
            }
            cr.set_source_rgba(color.0, color.1, color.2, 0.95);
            cr.set_line_width(2.0);
            let _ = cr.stroke();

            // Live endpoint dot
            if let Some(&last_v) = data.back() {
                let ly = pad + inner_h * (1.0 - (last_v / max_val).clamp(0.0, 1.0));
                cr.arc((last_x - 2.0).max(2.0), ly, 3.0, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(color.0, color.1, color.2, 1.0);
                let _ = cr.fill();
            }
        });
        card.append(&area);

        // Footer detail row cleanly aligned below chart
        let sub_lbl = gtk4::Label::builder()
            .label("Sampling…")
            .xalign(0.0)
            .css_classes(["dim-label", "caption"])
            .build();
        card.append(&sub_lbl);

        (card, val_lbl, sub_lbl, area)
    }

    let cpu_hist = Rc::new(RefCell::new(VecDeque::<f64>::with_capacity(SAMPLES)));
    let mem_hist = Rc::new(RefCell::new(VecDeque::<f64>::with_capacity(SAMPLES)));
    let disk_hist = Rc::new(RefCell::new(VecDeque::<f64>::with_capacity(SAMPLES)));
    let net_hist = Rc::new(RefCell::new(VecDeque::<f64>::with_capacity(SAMPLES)));

    let (cpu_card, cpu_val, cpu_sub, cpu_area) = make_graph_card("CPU", "cpu", (0.21, 0.52, 0.89), cpu_hist.clone(), false);
    let (mem_card, mem_val, mem_sub, mem_area) = make_graph_card("Memory", "mem", (0.57, 0.25, 0.67), mem_hist.clone(), false);
    let (disk_card, disk_val, disk_sub, disk_area) = make_graph_card("Disk (/)", "disk", (0.90, 0.56, 0.14), disk_hist.clone(), false);
    let (net_card, net_val, net_sub, net_area) = make_graph_card("Network", "net", (0.18, 0.76, 0.49), net_hist.clone(), true);

    let grid = gtk4::Grid::builder()
        .row_spacing(12)
        .column_spacing(12)
        .margin_bottom(12)
        .row_homogeneous(true)
        .column_homogeneous(true)
        .build();
    grid.attach(&cpu_card, 0, 0, 1, 1);
    grid.attach(&mem_card, 1, 0, 1, 1);
    grid.attach(&disk_card, 0, 1, 1, 1);
    grid.attach(&net_card, 1, 1, 1, 1);

    let extra_row = adw::ActionRow::builder().title("Thermal & Power").subtitle("Sampling…").build();

    let prev_stat = Rc::new(RefCell::new(
        std::fs::read_to_string("/proc/stat").map(|t| sysmon::parse_proc_stat(&t)).unwrap_or_default(),
    ));
    let prev_net = Rc::new(RefCell::new(
        std::fs::read_to_string("/proc/net/dev").map(|t| sysmon::parse_net_dev_bytes(&t)).unwrap_or((0, 0)),
    ));

    let push_sample = |hist: &Rc<RefCell<VecDeque<f64>>>, v: f64| {
        let mut d = hist.borrow_mut();
        if d.len() == SAMPLES {
            d.pop_front();
        }
        d.push_back(v);
    };

    let poll = {
        let extra_c = extra_row.clone();
        move || {
            let cur_stat = std::fs::read_to_string("/proc/stat").map(|t| sysmon::parse_proc_stat(&t)).unwrap_or_default();
            let (cpu_pct, per_core) = sysmon::compute_cpu_usage(&prev_stat.borrow(), &cur_stat);
            *prev_stat.borrow_mut() = cur_stat;

            let (mem_used, mem_total, mem_pct) = std::fs::read_to_string("/proc/meminfo")
                .map(|t| sysmon::parse_meminfo(&t))
                .unwrap_or((0.0, 0.0, 0.0));
            let (disk_used, disk_total, disk_pct) = sysmon::read_root_disk_usage();

            let (rx, tx) = std::fs::read_to_string("/proc/net/dev")
                .map(|t| sysmon::parse_net_dev_bytes(&t))
                .unwrap_or((0, 0));
            let (prx, ptx) = *prev_net.borrow();
            *prev_net.borrow_mut() = (rx, tx);
            let rx_kbps = rx.saturating_sub(prx) as f64 / 1024.0;
            let tx_kbps = tx.saturating_sub(ptx) as f64 / 1024.0;
            let total_kbps = rx_kbps + tx_kbps;

            push_sample(&cpu_hist, cpu_pct);
            push_sample(&mem_hist, mem_pct);
            push_sample(&disk_hist, disk_pct);
            push_sample(&net_hist, total_kbps);

            cpu_val.set_label(&format!("{cpu_pct:.1}%"));
            cpu_sub.set_label(&format!("{} logical cores", per_core.len()));
            mem_val.set_label(&format!("{mem_pct:.1}%"));
            mem_sub.set_label(&format!("{mem_used:.2} / {mem_total:.2} GB"));
            disk_val.set_label(&format!("{disk_pct:.1}%"));
            disk_sub.set_label(&format!("{disk_used:.1} / {disk_total:.1} GB"));
            net_val.set_label(&format!("{total_kbps:.1} KB/s"));
            net_sub.set_label(&format!("↓ {rx_kbps:.1} KB/s · ↑ {tx_kbps:.1} KB/s"));

            let temp = sysmon::read_max_temp_c(Path::new("/sys/class/hwmon"));
            let (bat, ac) = sysmon::read_power_supply();
            extra_c.set_subtitle(&format!("Max temp: {temp:.1} °C · Battery: {bat}% ({})", if ac { "AC" } else { "Discharging" }));

            cpu_area.queue_draw();
            mem_area.queue_draw();
            disk_area.queue_draw();
            net_area.queue_draw();
        }
    };

    poll();
    let grid_weak = grid.downgrade();
    glib::timeout_add_seconds_local(1, move || {
        if let Some(g) = grid_weak.upgrade() {
            if g.is_mapped() {
                poll();
            }
            glib::ControlFlow::Continue
        } else {
            glib::ControlFlow::Break
        }
    });

    let group = adw::PreferencesGroup::builder()
        .title("Live Performance")
        .description("Task Manager-style 60-second rolling graphs (updates every 1s)")
        .build();
    group.add(&grid);
    group.add(&extra_row);
    group
}

fn build_devops_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let net_g = adw::PreferencesGroup::builder().title("Network & IP").build();
    let net = crate::modules::powertools::network::get_network_status();
    net_g.add(&adw::ActionRow::builder().title(&net.connection_name).subtitle(&format!("Private IP: {}", net.private_ip)).build());
    if net.vpn_active {
        net_g.add(&adw::ActionRow::builder().title(&net.vpn_name).subtitle(&format!("VPN IP: {}", net.vpn_ip)).build());
    }
    page.add(&net_g);

    let aws_g = adw::PreferencesGroup::builder().title("AWS CLI Profiles").build();
    let active_aws = crate::modules::powertools::aws_cli::get_active_aws_profile();
    let profs = crate::modules::powertools::aws_cli::load_aws_profiles(None);
    if profs.is_empty() {
        aws_g.add(&adw::ActionRow::builder().title("No AWS profiles found in ~/.aws").build());
    } else {
        for p in profs {
            let sub = if p.name == active_aws { format!("Active · {}", p.region) } else { p.region };
            aws_g.add(&adw::ActionRow::builder().title(&p.name).subtitle(&sub).build());
        }
    }
    page.add(&aws_g);

    let ports_g = adw::PreferencesGroup::builder().title("Listening Ports").build();
    for p in crate::modules::powertools::ports::list_listening_ports().into_iter().take(20) {
        let pid = p.pid.map(|n| format!("pid {n}")).unwrap_or_else(|| "system".into());
        ports_g.add(&adw::ActionRow::builder().title(&format!("{} :{}", p.proto.to_uppercase(), p.port)).subtitle(&format!("{} — {} ({pid})", p.address, p.process)).build());
    }
    page.add(&ports_g);
    page
}

fn build_systools_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let cron_g = adw::PreferencesGroup::builder().title("Scheduled Cron Jobs").build();
    let (active, status) = crate::modules::powertools::cron::cron_service_status();
    cron_g.add(&adw::ActionRow::builder().title("Cron Daemon").subtitle(&format!("{} ({status})", if active { "Running" } else { "Inactive" })).build());
    for j in crate::modules::powertools::cron::list_cron_jobs() {
        cron_g.add(&adw::ActionRow::builder().title(&j.schedule).subtitle(&j.command).build());
    }
    page.add(&cron_g);

    let hosts_g = adw::PreferencesGroup::builder().title("/etc/hosts Entries").build();
    let (entries, _) = crate::modules::powertools::hosts::load_hosts(None);
    for e in entries.into_iter().take(15) {
        hosts_g.add(&adw::ActionRow::builder().title(&e.hosts.join(" ")).subtitle(&e.ip).build());
    }
    page.add(&hosts_g);
    page
}

fn build_preferences_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let theme_g = adw::PreferencesGroup::builder().title("Appearance").build();
    let is_dark = crate::modules::powertools::theme::get_theme() == "dark";
    let theme_row = adw::SwitchRow::builder().title("Dark Mode").subtitle("Switch desktop color scheme").active(is_dark).build();
    theme_row.connect_active_notify(|r| {
        let _ = crate::modules::powertools::theme::set_theme(if r.is_active() { "dark" } else { "light" });
    });
    theme_g.add(&theme_row);
    page.add(&theme_g);

    let startup_g = adw::PreferencesGroup::builder().title("Startup Applications").build();
    for app in crate::modules::system_prefs::list_startup_apps(None, None).into_iter().take(20) {
        startup_g.add(&adw::ActionRow::builder().title(&app.name).subtitle(&app.exec_cmd).build());
    }
    page.add(&startup_g);
    page
}

fn build_general_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let g = adw::PreferencesGroup::builder().title("General").build();
    let data = config::load(None);
    let bypass = data.get("general").and_then(|v| v.as_table()).map(|t| config::get_bool(t, "bypass", false)).unwrap_or(false);
    let bp_row = adw::SwitchRow::builder().title("Master Bypass Mode").subtitle("Suspend all hardware grabs and customizations").active(bypass).build();
    bp_row.connect_active_notify(|r| {
        let mut cfg = config::load(None);
        config::ensure_table(&mut cfg, "general").insert("bypass".into(), TomlValue::Boolean(r.is_active()));
        let _ = config::save(&cfg, None);
        service::reload();
    });
    g.add(&bp_row);

    let sync_cfg = crate::modules::cloud_backup::load_sync_config(None);
    g.add(&adw::ActionRow::builder()
        .title("GitHub Gist Cloud Backup")
        .subtitle(&format!("User: {} · Gist: {}", if sync_cfg.github_user.is_empty() { "not set" } else { &sync_cfg.github_user }, if sync_cfg.gist_id.is_empty() { "none" } else { &sync_cfg.gist_id }))
        .build());
    page.add(&g);
    page
}

pub fn run_command_bar() -> i32 {
    const BAR_CSS: &str = r#"
    window.knobu-bar-window {
      background-color: #1e1e22;
      color: #f0f0f4;
      border: 1px solid #36363d;
      border-radius: 12px;
      box-shadow: 0 16px 40px rgba(0, 0, 0, 0.6);
    }
    entry.knobu-bar-entry {
      font-size: 1.15em;
      padding: 10px 14px;
      border-radius: 8px;
      background-color: #26262b;
      border: 1px solid #3c3c45;
      color: #ffffff;
    }
    entry.knobu-bar-entry:focus-within {
      border-color: @accent_color;
      box-shadow: 0 0 0 1px @accent_color;
    }
    list.knobu-bar-list { background: transparent; }
    list.knobu-bar-list > row {
      padding: 8px 12px;
      border-radius: 8px;
      background-color: transparent;
      border: 1px solid transparent;
      margin-bottom: 3px;
    }
    list.knobu-bar-list > row:selected,
    list.knobu-bar-list > row:hover {
      background-color: #32323c;
      border-color: alpha(@accent_color, 0.7);
    }
    .knobu-bar-title { font-size: 1.02em; font-weight: 600; color: #ffffff; }
    .knobu-bar-subtitle { font-size: 0.84em; color: #92929e; }
    .knobu-bar-badge {
      font-size: 0.72em;
      font-weight: 500;
      padding: 2px 8px;
      border-radius: 4px;
      background-color: #2d2d35;
      color: #a4a4b2;
      border: 1px solid #3e3e4a;
    }
    "#;

    let app = adw::Application::builder().application_id(&format!("{APP_ID}.CommandBar")).build();
    app.connect_startup(|_| {
        apply_style();
        if let Some(display) = gdk::Display::default() {
            let p = gtk4::CssProvider::new();
            p.load_from_data(BAR_CSS);
            gtk4::style_context_add_provider_for_display(&display, &p, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        }
    });
    app.connect_activate(|app| {
        // Scan installed desktop apps once for instant fuzzy launch.
        let mut apps: Vec<(String, String, String)> = Vec::new();
        let user_apps = crate::config::home_dir().join(".local/share/applications");
        for dir in [Path::new("/usr/share/applications"), user_apps.as_path()] {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for ent in entries.flatten() {
                    let path = ent.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                        continue;
                    }
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        let f = crate::modules::system_prefs::parse_desktop_entry(&text);
                        if f.get("NoDisplay").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false) {
                            continue;
                        }
                        if let (Some(name), Some(exec)) = (f.get("Name"), f.get("Exec")) {
                            let icon = f.get("Icon").cloned().unwrap_or_else(|| "application-x-executable-symbolic".into());
                            let clean_exec = exec.split_whitespace().filter(|tok| !tok.starts_with('%')).collect::<Vec<_>>().join(" ");
                            apps.push((name.clone(), clean_exec, icon));
                        }
                    }
                }
            }
        }
        let apps = Rc::new(apps);

        let entry = gtk4::Entry::builder()
            .placeholder_text("Search apps, calculate, convert units, :emoji, or >command…")
            .hexpand(true)
            .css_classes(["knobu-bar-entry"])
            .build();
        let list = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::Single)
            .css_classes(["knobu-bar-list"])
            .build();
        let scroller = gtk4::ScrolledWindow::builder()
            .child(&list)
            .vexpand(true)
            .max_content_height(380)
            .propagate_natural_height(true)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .build();

        let actions: Rc<RefCell<Vec<(String, String)>>> = Rc::new(RefCell::new(Vec::new()));

        let make_row = |icon: &str, title: &str, subtitle: &str, badge: &str| -> gtk4::ListBoxRow {
            let h = gtk4::Box::builder().spacing(12).valign(gtk4::Align::Center).build();
            h.append(&gtk4::Image::builder().icon_name(icon).pixel_size(24).build());
            let txt = gtk4::Box::builder().orientation(gtk4::Orientation::Vertical).spacing(1).hexpand(true).build();
            txt.append(&gtk4::Label::builder().label(title).xalign(0.0).ellipsize(gtk4::pango::EllipsizeMode::End).css_classes(["knobu-bar-title"]).build());
            if !subtitle.is_empty() {
                txt.append(&gtk4::Label::builder().label(subtitle).xalign(0.0).ellipsize(gtk4::pango::EllipsizeMode::End).css_classes(["knobu-bar-subtitle"]).build());
            }
            h.append(&txt);
            h.append(&gtk4::Label::builder().label(badge).valign(gtk4::Align::Center).css_classes(["knobu-bar-badge"]).build());
            gtk4::ListBoxRow::builder().child(&h).build()
        };

        let list_c = list.clone();
        let apps_c = apps.clone();
        let actions_c = actions.clone();
        entry.connect_changed(move |e| {
            while let Some(child) = list_c.first_child() {
                list_c.remove(&child);
            }
            actions_c.borrow_mut().clear();
            let q = e.text().to_string();
            let trimmed = q.trim();
            if trimmed.is_empty() {
                return;
            }
            if trimmed.starts_with(':') {
                for (name, glyph) in crate::modules::commandbar::search_emoji(trimmed).into_iter().take(8) {
                    list_c.append(&make_row("face-smile-symbolic", &format!("{glyph}  :{name}"), "Press Enter to copy", "Emoji"));
                    actions_c.borrow_mut().push(("copy".into(), glyph.to_string()));
                }
            } else if let Some(cmd) = trimmed.strip_prefix('>') {
                let cmd = cmd.trim();
                if !cmd.is_empty() {
                    list_c.append(&make_row("utilities-terminal-symbolic", cmd, "Run shell command", "Shell"));
                    actions_c.borrow_mut().push(("shell".into(), cmd.to_string()));
                }
            } else {
                if let Ok(val) = crate::modules::commandbar::eval_math(trimmed) {
                    let s = format!("{val}");
                    list_c.append(&make_row("accessories-calculator-symbolic", &s, "Press Enter to copy", "Calc"));
                    actions_c.borrow_mut().push(("copy".into(), s));
                }
                if let Some(conv) = crate::modules::commandbar::convert_units(trimmed) {
                    list_c.append(&make_row("accessories-calculator-symbolic", &conv, "Press Enter to copy", "Convert"));
                    actions_c.borrow_mut().push(("copy".into(), conv));
                }
                let mut hits: Vec<(u32, &(String, String, String))> = apps_c
                    .iter()
                    .filter_map(|a| crate::modules::commandbar::fuzzy_score(trimmed, &a.0).map(|sc| (sc, a)))
                    .collect();
                hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.0.cmp(&b.1.0)));
                for (_, (name, exec, icon)) in hits.into_iter().take(8) {
                    list_c.append(&make_row(icon, name, exec, "App"));
                    actions_c.borrow_mut().push(("shell".into(), exec.clone()));
                }
            }
            if let Some(first) = list_c.row_at_index(0) {
                list_c.select_row(Some(&first));
            }
        });

        let vbox = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(10)
            .margin_top(14)
            .margin_bottom(14)
            .margin_start(14)
            .margin_end(14)
            .build();
        vbox.append(&entry);
        vbox.append(&scroller);

        let win = adw::ApplicationWindow::builder()
            .application(app)
            .title("Knobu Command Bar")
            .decorated(false)
            .resizable(false)
            .default_width(620)
            .css_classes(["knobu-bar-window"])
            .content(&vbox)
            .build();

        // Execute selected row on Enter or click.
        let run_selected = {
            let acts = actions.clone();
            let list_r = list.clone();
            let w_weak = win.downgrade();
            move || {
                let idx = list_r.selected_row().map(|r| r.index() as usize).unwrap_or(0);
                if let Some((kind, payload)) = acts.borrow().get(idx).cloned() {
                    if kind == "copy" {
                        use std::io::Write;
                        if let Ok(mut child) = std::process::Command::new("wl-copy").stdin(std::process::Stdio::piped()).spawn() {
                            if let Some(mut stdin) = child.stdin.take() {
                                let _ = stdin.write_all(payload.as_bytes());
                            }
                            let _ = child.wait();
                        }
                    } else if kind == "shell" {
                        let _ = std::process::Command::new("sh")
                            .args(["-c", &payload])
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn();
                    }
                }
                if let Some(w) = w_weak.upgrade() {
                    w.close();
                }
            }
        };
        let rs_enter = run_selected.clone();
        entry.connect_activate(move |_| rs_enter());
        list.connect_row_activated(move |_, _| run_selected());

        // Close on Escape.
        let key_ctrl = gtk4::EventControllerKey::new();
        let w_esc = win.downgrade();
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Some(w) = w_esc.upgrade() {
                    w.close();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        win.add_controller(key_ctrl);

        // Auto-dismiss when clicking outside (once window has been active at least once).
        let was_active = Rc::new(RefCell::new(false));
        win.connect_is_active_notify(move |w| {
            if w.is_active() {
                *was_active.borrow_mut() = true;
            } else if *was_active.borrow() {
                w.close();
            }
        });

        win.present();
        entry.grab_focus();
    });
    app.run_with_args::<&str>(&[]).into()
}

const CLIP_CSS: &str = r#"
.knobu-clip-window {
  background-color: #1e1e22;
  color: #f0f0f4;
  border: 1px solid #333338;
  border-radius: 10px;
}
.knobu-clip-card {
  padding: 8px 12px;
  border-radius: 6px;
  background-color: #27272b;
  border: 1px solid #38383f;
  margin-bottom: 6px;
}
.knobu-clip-card:hover, .knobu-clip-card:focus-within {
  background-color: #323238;
  border-color: @accent_color;
}
.knobu-clip-preview {
  font-size: 0.9em;
  color: #f0f0f4;
}
.knobu-clip-time {
  font-size: 0.75em;
  font-family: monospace;
  color: #888892;
}
.knobu-clip-image {
  border-radius: 4px;
  background-color: #18181b;
  margin-bottom: 4px;
}
.knobu-clip-btn {
  padding: 4px;
  min-width: 24px;
  min-height: 24px;
  border-radius: 4px;
  background-color: transparent;
  color: #b0b0ba;
}
.knobu-clip-btn:hover {
  background-color: #383842;
  color: #ffffff;
}
"#;

pub fn run_clipboard() -> i32 {
    use crate::modules::clipboard::{storage, transforms};

    let app = adw::Application::builder().application_id(&format!("{APP_ID}.Clipboard")).build();
    app.connect_startup(|_| apply_style());
    app.connect_activate(|app| {
        if let Some(display) = gdk::Display::default() {
            let p = gtk4::CssProvider::new();
            p.load_from_data(CLIP_CSS);
            gtk4::style_context_add_provider_for_display(&display, &p, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 10);
        }

        let cfg = config::load(None);
        let clip_tbl = cfg.get("clipboard").and_then(|v| v.as_table());
        let direct_paste = clip_tbl.map(|t| config::get_bool(t, "direct_paste", true)).unwrap_or(true);
        let clean_urls = clip_tbl.map(|t| config::get_bool(t, "clean_urls", true)).unwrap_or(true);
        let ignore_pw = clip_tbl.map(|t| config::get_bool(t, "ignore_passwords", true)).unwrap_or(true);
        let max_items = clip_tbl.map(|t| config::get_i64(t, "max_items", 50).clamp(1, 500) as usize).unwrap_or(50);

        if let Ok(db) = storage::ClipboardStorage::open(None) {
            let types = storage::get_clipboard_types();
            if !(ignore_pw && storage::is_sensitive_clipboard(&types)) {
                if let Some(bytes) = storage::get_clipboard_image() {
                    let _ = db.add_image_clip(&bytes, max_items);
                } else if let Some(mut latest) = storage::get_clipboard_text() {
                    if clean_urls && (latest.starts_with("http://") || latest.starts_with("https://")) {
                        let cleaned = storage::clean_url(&latest);
                        if cleaned != latest {
                            storage::set_clipboard_text(&cleaned);
                            latest = cleaned;
                        }
                    }
                    let _ = db.add_clip(&latest, "text", max_items);
                }
            }
        }

        let win = gtk4::Window::builder()
            .application(app)
            .title("Clipboard History")
            .default_width(440)
            .default_height(520)
            .modal(false)
            .icon_name(APP_ID)
            .css_classes(["knobu-clip-window"])
            .build();

        let activated = Rc::new(RefCell::new(false));
        let act_c = Rc::clone(&activated);
        win.connect_is_active_notify(move |w| {
            if w.is_active() {
                *act_c.borrow_mut() = true;
            } else if *act_c.borrow() {
                w.close();
            }
        });

        let keys = gtk4::EventControllerKey::new();
        let win_esc = win.clone();
        let act_esc = Rc::clone(&activated);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                *act_esc.borrow_mut() = false;
                win_esc.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        win.add_controller(keys);

        let vbox = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(10)
            .margin_top(14)
            .margin_bottom(14)
            .margin_start(14)
            .margin_end(14)
            .build();

        let header = gtk4::Box::builder().orientation(gtk4::Orientation::Horizontal).spacing(8).build();
        header.append(&gtk4::Image::builder().icon_name(APP_ID).pixel_size(22).build());
        header.append(&gtk4::Label::builder().label("Clipboard History").css_classes(["heading"]).build());
        header.append(&gtk4::Box::builder().hexpand(true).build());
        let clear_btn = gtk4::Button::builder()
            .icon_name("edit-clear-all-symbolic")
            .tooltip_text("Clear unpinned clips")
            .css_classes(["flat", "knobu-clip-btn"])
            .build();
        header.append(&clear_btn);
        vbox.append(&header);

        let entry = gtk4::SearchEntry::builder().placeholder_text("Search clipboard…").hexpand(true).build();
        vbox.append(&entry);

        let list_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(6)
            .margin_end(6)
            .build();
        let scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .child(&list_box)
            .build();
        vbox.append(&scroll);

        let rebuild: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        let lb_c = list_box.clone();
        let entry_c = entry.clone();
        let win_c = win.clone();
        let act_p = Rc::clone(&activated);
        let rebuild_ref = Rc::clone(&rebuild);

        let do_rebuild: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(child) = lb_c.first_child() {
                lb_c.remove(&child);
            }
            let query = entry_c.text().to_string();
            let clips = storage::ClipboardStorage::open(None)
                .and_then(|db| db.list_clips(&query, 50))
                .unwrap_or_default();
            if clips.is_empty() {
                lb_c.append(&gtk4::Label::builder().label("No clipboard items found").margin_top(24).css_classes(["knobu-clip-time"]).build());
                return;
            }
            for clip in clips {
                let card = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Horizontal)
                    .spacing(6)
                    .css_classes(["knobu-clip-card"])
                    .build();

                let col = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Vertical)
                    .spacing(4)
                    .hexpand(true)
                    .build();
                col.set_cursor_from_name(Some("pointer"));

                if clip.kind == "image" && Path::new(&clip.content).exists() {
                    let pic = gtk4::Picture::for_filename(&clip.content);
                    pic.set_keep_aspect_ratio(true);
                    pic.set_can_shrink(true);
                    pic.set_size_request(-1, 90);
                    pic.set_css_classes(&["knobu-clip-image"]);
                    col.append(&pic);
                    let meta = gtk4::Box::builder().orientation(gtk4::Orientation::Horizontal).spacing(8).build();
                    meta.append(&gtk4::Label::builder().label(&clip.preview).css_classes(["knobu-clip-time"]).build());
                    meta.append(&gtk4::Label::builder().label("•").css_classes(["knobu-clip-time"]).build());
                    meta.append(&gtk4::Label::builder().label(&clip.formatted_time()).css_classes(["knobu-clip-time"]).build());
                    col.append(&meta);
                } else {
                    let txt = gtk4::Label::builder()
                        .label(&clip.preview)
                        .xalign(0.0)
                        .ellipsize(gtk4::pango::EllipsizeMode::End)
                        .max_width_chars(40)
                        .wrap(true)
                        .lines(2)
                        .css_classes(["knobu-clip-preview"])
                        .build();
                    let t_lbl = gtk4::Label::builder()
                        .label(&clip.formatted_time())
                        .xalign(0.0)
                        .css_classes(["knobu-clip-time"])
                        .build();
                    col.append(&txt);
                    col.append(&t_lbl);
                }

                let click = gtk4::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
                let kind_c = clip.kind.clone();
                let content_c = clip.content.clone();
                let w_paste = win_c.clone();
                let a_paste = Rc::clone(&act_p);
                click.connect_pressed(move |_, _, _, _| {
                    *a_paste.borrow_mut() = false;
                    w_paste.close();
                    if kind_c == "image" {
                        storage::set_clipboard_image(&content_c);
                    } else {
                        storage::set_clipboard_text(&content_c);
                    }
                    if direct_paste {
                        std::thread::spawn(|| {
                            storage::simulate_paste();
                        });
                    }
                });
                col.add_controller(click);
                card.append(&col);

                if clip.kind != "image" {
                    let pop_box = gtk4::Box::builder()
                        .orientation(gtk4::Orientation::Vertical)
                        .spacing(2)
                        .margin_top(6)
                        .margin_bottom(6)
                        .margin_start(6)
                        .margin_end(6)
                        .build();
                    let pop = gtk4::Popover::builder().child(&pop_box).build();
                    for &(mode_id, mode_label) in transforms::TRANSFORMS {
                        let t_btn = gtk4::Button::builder().label(mode_label).css_classes(["flat"]).build();
                        let content_t = clip.content.clone();
                        let pop_c = pop.clone();
                        let w_t = win_c.clone();
                        let a_t = Rc::clone(&act_p);
                        let entry_t = entry_c.clone();
                        t_btn.connect_clicked(move |_| {
                            pop_c.popdown();
                            match transforms::transform_text(&content_t, mode_id) {
                                Ok(out) => {
                                    *a_t.borrow_mut() = false;
                                    w_t.close();
                                    storage::set_clipboard_text(&out);
                                    if direct_paste {
                                        std::thread::spawn(|| {
                                            storage::simulate_paste();
                                        });
                                    }
                                }
                                Err(err) => entry_t.set_placeholder_text(Some(&err)),
                            }
                        });
                        pop_box.append(&t_btn);
                    }
                    let adv_btn = gtk4::MenuButton::builder()
                        .icon_name("applications-engineering-symbolic")
                        .tooltip_text("Advanced Paste (Transform & Paste)")
                        .popover(&pop)
                        .css_classes(["knobu-clip-btn", "flat"])
                        .valign(gtk4::Align::Center)
                        .build();
                    card.append(&adv_btn);
                }

                let pin_btn = gtk4::Button::builder()
                    .icon_name("view-pin-symbolic")
                    .tooltip_text(if clip.pinned { "Unpin" } else { "Pin clip" })
                    .css_classes(if clip.pinned {
                        ["knobu-clip-btn", "suggested-action"]
                    } else {
                        ["knobu-clip-btn", "flat"]
                    })
                    .valign(gtk4::Align::Center)
                    .build();
                let cid = clip.id;
                let reb_pin = Rc::clone(&rebuild_ref);
                pin_btn.connect_clicked(move |_| {
                    if let Ok(db) = storage::ClipboardStorage::open(None) {
                        let _ = db.toggle_pin(cid);
                    }
                    if let Some(f) = reb_pin.borrow().as_ref() {
                        f();
                    }
                });
                card.append(&pin_btn);

                let del_btn = gtk4::Button::builder()
                    .icon_name("edit-delete-symbolic")
                    .tooltip_text("Delete clip")
                    .css_classes(["knobu-clip-btn", "flat"])
                    .valign(gtk4::Align::Center)
                    .build();
                let reb_del = Rc::clone(&rebuild_ref);
                del_btn.connect_clicked(move |_| {
                    if let Ok(db) = storage::ClipboardStorage::open(None) {
                        let _ = db.delete(cid);
                    }
                    if let Some(f) = reb_del.borrow().as_ref() {
                        f();
                    }
                });
                card.append(&del_btn);

                lb_c.append(&card);
            }
        });
        *rebuild.borrow_mut() = Some(Rc::clone(&do_rebuild));

        let reb_clear = Rc::clone(&do_rebuild);
        clear_btn.connect_clicked(move |_| {
            if let Ok(db) = storage::ClipboardStorage::open(None) {
                let _ = db.clear_unpinned();
            }
            reb_clear();
        });

        let reb_search = Rc::clone(&do_rebuild);
        entry.connect_search_changed(move |_| reb_search());

        do_rebuild();
        win.set_child(Some(&vbox));
        win.present();
        entry.grab_focus();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_notifications() -> i32 {
    let app = adw::Application::builder().application_id(&format!("{APP_ID}.Notifications")).build();
    app.connect_startup(|_| apply_style());
    app.connect_activate(|app| {
        let list = gtk4::ListBox::builder().selection_mode(gtk4::SelectionMode::None).css_classes(["boxed-list"]).build();
        let populate = |list: &gtk4::ListBox| {
            while let Some(child) = list.first_child() { list.remove(&child); }
            match crate::modules::notifications::NotificationHistory::open(None).and_then(|h| h.list_recent(30)) {
                Ok(items) if !items.is_empty() => {
                    for n in items { list.append(&adw::ActionRow::builder().title(&n.summary).subtitle(&format!("{} — {}", n.app_name, n.body)).build()); }
                }
                _ => list.append(&adw::ActionRow::builder().title("No notifications").build()),
            }
        };
        populate(&list);
        let clear_btn = gtk4::Button::builder().label("Clear All").build();
        let list_c = list.clone();
        clear_btn.connect_clicked(move |_| {
            if let Ok(h) = crate::modules::notifications::NotificationHistory::open(None) { let _ = h.clear(); }
            populate(&list_c);
        });
        let header = adw::HeaderBar::new();
        header.pack_end(&clear_btn);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&gtk4::ScrolledWindow::builder().child(&list).margin_top(12).margin_bottom(12).margin_start(12).margin_end(12).build()));
        adw::ApplicationWindow::builder().application(app).title("Knobu Notifications").default_width(460).default_height(480).content(&toolbar).build().present();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_fancyzones() -> i32 {
    let app = adw::Application::builder().application_id(&format!("{APP_ID}.FancyZones")).build();
    app.connect_startup(|_| apply_style());
    app.connect_activate(|app| {
        let group = adw::PreferencesGroup::builder().title("FancyZones Layouts").description("Select a preset to save in config.toml").build();
        for &(preset, label) in crate::modules::windows::ZONE_PRESETS {
            let zones = crate::modules::windows::compute_zones(preset, 1920, 1080, 8, 0, 0);
            let row = adw::ActionRow::builder().title(label).subtitle(&format!("{} zones (preview @ 1920×1080)", zones.len())).activatable(true).build();
            let pid = preset.to_string();
            row.connect_activated(move |_| {
                let mut cfg = config::load(None);
                config::ensure_table(&mut cfg, "windows").insert("zone_preset".into(), TomlValue::String(pid.clone()));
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
        adw::ApplicationWindow::builder().application(app).title("Knobu FancyZones").default_width(480).default_height(380).content(&toolbar).build().present();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_shortcut_guide() -> i32 {
    let app = adw::Application::builder().application_id(&format!("{APP_ID}.ShortcutGuide")).build();
    app.connect_startup(|_| apply_style());
    app.connect_activate(|app| {
        let group = adw::PreferencesGroup::builder().title("Knobu Shortcuts").build();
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
        adw::ApplicationWindow::builder().application(app).title("Knobu Shortcut Guide").default_width(500).default_height(560).content(&toolbar).build().present();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_cleaning_mode() -> i32 {
    let app = adw::Application::builder().application_id(&format!("{APP_ID}.CleaningMode")).build();
    app.connect_startup(|_| apply_style());
    app.connect_activate(|app| {
        let label = gtk4::Label::builder().label("Cleaning Mode\n\nWipe your keyboard and screen safely.\nClick Exit when finished.").justify(gtk4::Justification::Center).css_classes(["title-2"]).build();
        let exit_btn = gtk4::Button::builder().label("Exit Cleaning Mode").halign(gtk4::Align::Center).css_classes(["suggested-action", "pill"]).build();
        let vbox = gtk4::Box::builder().orientation(gtk4::Orientation::Vertical).spacing(24).halign(gtk4::Align::Center).valign(gtk4::Align::Center).build();
        vbox.append(&label);
        vbox.append(&exit_btn);
        let win = adw::ApplicationWindow::builder().application(app).title("Knobu Cleaning Mode").fullscreened(true).content(&vbox).build();
        let win_weak = win.downgrade();
        exit_btn.connect_clicked(move |_| { if let Some(w) = win_weak.upgrade() { w.close(); } });
        win.present();
    });
    app.run_with_args::<&str>(&[]).into()
}

pub fn run_quick_accent() -> i32 {
    let app = adw::Application::builder().application_id(&format!("{APP_ID}.QuickAccent")).build();
    app.connect_startup(|_| apply_style());
    app.connect_activate(|app| {
        let group = adw::PreferencesGroup::builder().title("Quick Accent").build();
        for (base, variants) in [("a", "à á â ä ã å ā"), ("e", "è é ê ë ē"), ("i", "ì í î ï ī"), ("o", "ò ó ô ö õ ō"), ("u", "ù ú û ü ū"), ("c", "ç ć č"), ("n", "ñ ń"), ("s", "ß ś š")] {
            group.add(&adw::ActionRow::builder().title(&base.to_uppercase()).subtitle(variants).build());
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&page));
        adw::ApplicationWindow::builder().application(app).title("Knobu Quick Accent").default_width(380).default_height(460).content(&toolbar).build().present();
    });
    app.run_with_args::<&str>(&[]).into()
}

fn run_screenshot_overlay(app_id_suffix: &str, title: &str) -> i32 {
    let tmp = std::env::temp_dir().join(format!("knobu-{}-{}.png", app_id_suffix.to_lowercase(), std::process::id()));
    let ok = std::process::Command::new("grim").arg(&tmp).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        eprintln!("Screen capture failed (requires grim on Wayland).");
        return 1;
    }
    let app = adw::Application::builder().application_id(&format!("{APP_ID}.{app_id_suffix}")).build();
    app.connect_startup(|_| apply_style());
    let img_path = tmp.clone();
    let title_s = title.to_string();
    app.connect_activate(move |app| {
        let picture = gtk4::Picture::for_filename(&img_path);
        let scroller = gtk4::ScrolledWindow::builder().child(&picture).vexpand(true).hexpand(true).build();
        let close_btn = gtk4::Button::builder().label("Close").build();
        let header = adw::HeaderBar::new();
        header.pack_end(&close_btn);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&scroller));
        let win = adw::ApplicationWindow::builder().application(app).title(&title_s).default_width(1024).default_height(640).content(&toolbar).build();
        let win_weak = win.downgrade();
        close_btn.connect_clicked(move |_| { if let Some(w) = win_weak.upgrade() { w.close(); } });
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
