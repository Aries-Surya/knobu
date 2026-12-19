# Knobu Development Roadmap

Knobu is evolving into the definitive Linux desktop companion, bringing together the capabilities of **Microsoft PowerToys** and macOS's **Vorssaint** (`vorssaint-utils`) under a native GTK4/Libadwaita interface.

---

## Milestone 1: Top Bar HUD, Notifications & Status Tray 🔔 ✅

*Inspired by Vorssaint Dynamic Island & Menu Bar Status Controller*

- [X] **Top Bar Status Tray & Configuration Dropdown**:
  - Native `org.kde.StatusNotifierItem` + `com.canonical.dbusmenu` provider over `Gio.DBus` (works on Ubuntu GNOME AppIndicator and KDE Plasma tray with zero extra dependencies).
  - **Live Network & Cloud Status in Tray**: Displays active connection name (Wi-Fi SSID / Ethernet / VPN), **Private IP**, **Public IP** (1-click copy + auto-refresh), and currently active **AWS CLI profile + region** with a quick-switch submenu.
  - Opens a live configuration dropdown with service status, Master Bypass toggle, Awake presets, Cleaning Mode trigger, direct launchers (Command Bar, Clipboard, Screen Ruler, Always on Top, Power Tools), recent notifications, and Open Settings / Reload.
- [X] **Mac-Style Notification HUD & Dynamic Island**:
  - Non-intrusive D-Bus eavesdropping on `org.freedesktop.Notifications` to capture incoming desktop notifications.
  - Compact floating top-bar notification capsule + expandable **Notification Drawer** (`knobu notifications`) with timestamps, app icon, Do Not Disturb toggle, and "Clear All".
- [X] **CI/CD Pipeline**: Automated Debian package build (`.deb`), automated testing, and GitHub release deployment.

---

## Milestone 2: Per-App Volume Mixer & Sound Suite 🔄 ✅

*Inspired by Vorssaint Sound Mixer & PowerToys Video Conference Mute*

- [X] **Per-App Volume Mixer**:
  - Independent volume sliders for each active application stream via PipeWire (`wpctl`).
  - Audio boost past 100% (up to 150%) per application.
  - Quick mute per app (`knobu streams` + Sound Suite UI).
- [X] **Global Microphone Mute**:
  - Global shortcut (`Super+Shift+A`) to toggle default input source mute (`knobu mic-mute`).
  - Visual OSD and live mic status.
- [X] **Output Device Switcher**:
  - Hotkey (`Super+Shift+O`) and CLI (`knobu audio-switch`) to cycle output devices.
  - Auto-lower speaker volume on headphone disconnect to protect hearing.
- [X] **Music App Blocker**:
  - Configurable setting to prevent unintended media player launches on Bluetooth reconnect.

---

## Milestone 3: Clipboard History, Paste Plain & URL Cleaner ✅

*Inspired by Vorssaint Clipboard & PowerToys Clipboard History*

- [X] **Clipboard History (`Super+V`)**:
  - Background monitor tracking copied text with SQLite persistence (`~/.local/share/knobu/clipboard.db`).
  - Searchable GTK4 floating popup with pinned favorites, preview, delete, and clear.
  - Auto-paste into previous window via `uinput` virtual keystroke.
- [X] **Paste as Plain Text (`Super+Shift+V`)**:
  - Strips rich text formatting, fonts, and HTML tags before pasting clean text.
- [X] **URL Cleaner**:
  - Automatically strips tracking parameters (`utm_*`, `fbclid`, `gclid`, `mc_eid`, `si`, `igshid`) on copy.

---

## Milestone 4: Command Bar (PowerToys Run for Linux) ✅

*Inspired by Vorssaint Command Bar & PowerToys Run*

- [X] **Centered Search Omnibar (`Alt+Space`)**:
  - Fast desktop application launcher scanning `.desktop` files with fuzzy matching.
  - Safe mathematical expression calculator (AST-based arithmetic, powers, percentages, math functions, constants).
  - Direct shell command executor (prefixed with `>`).
  - Filesystem path navigator (typing `~/` or `/` navigates folders and opens files).
  - Web & quick search (direct URLs and `? <query>` web searches in default browser).
  - Quick system commands (Lock, Sleep, Restart, Shutdown, and Knobu module launchers).
  - Zero-conflict `Alt+Space` handling: kernel-level exclusive `evdev` grabbing and automatic OS-level shortcut override for GNOME and KDE window manager shortcuts.
  - Native GTK4/Adwaita Settings Dashboard for provider selection, max results, and manual OS shortcut management.
- [X] Unit and currency converter (e.g., `100 USD in EUR`, `50 miles in km`, `100 C in F`, `16 GB in MB`).
- [X] Emoji search and picker (prefixed with `:`, e.g., `:fire`, `:rocket`, `:check`).
- [X] Open windows switcher and tab finder (prefixed with `<`, e.g., `< code`, `< browser`).
- [X] Instant toggle-to-close behavior: pressing `Alt+Space` while open immediately dismisses the launcher.

---

## Milestone 5: Window Management — FancyZones & Always on Top 🪟 ✅

*Inspired by Vorssaint WindowLayout, PowerToys FancyZones & PowerToys Always on Top*

- [X] **Unified Desktop Window Bridge**:
  - KWin D-Bus (`qdbus`) for KDE Plasma and `wmctrl` / EWMH backend for X11/XWayland (`knobu always-on-top`, `knobu snap`).
- [X] **Always on Top (`Super+Alt+T`)**:
  - Pin or unpin the active window above all other windows (`toggle,above`) from a global `evdev` shortcut with excluded-apps list and OSD feedback.
- [X] **Custom Zone Grids (FancyZones)**:
  - 2-column, 3-column, 2x2 grid, priority-grid, and left-main layouts with configurable zone padding/gaps.
  - Interactive visual Layout Editor overlay (`Super+Shift+Grave`, `knobu fancyzones`).
- [X] **Zone Snapping**:
  - Snap active windows into defined zones via keyboard shortcuts (`Super+Alt+Left/Right`) or clicking zones in the overlay.
- [X] **Window Maximize**:
  - Maximize window (`Super+Alt+Up`) to fill active screen area cleanly without fullscreen displacement.

---

## Milestone 6: Keyboard & Mouse Utilities ⌨️🖱️ ✅

*Inspired by Vorssaint Keyboard & Mouse Tools*

- [X] **Text Snippets Expansion**:
  - Evdev abbreviation engine expanding triggers (e.g., `;email` -> full email address) with dynamic date/time variables (`{date}`, `{time}`, `{datetime}`, `{year}`, `{month}`, `{day}`).
- [X] **Quit & Close Protection**:
  - Require hold (0.5s) or double-press for `Ctrl+Q` or `Ctrl+W` in designated apps to prevent accidental loss of work.
- [X] **Hardware Debounce Filter**:
  - Software debouncing for worn mouse switches (double-click filtering) and mechanical key chatter.
- [X] **Smooth & Independent Scrolling**:
  - Per-device scroll direction inversion (invert mouse wheel independently of touchpad).
  - Smooth scroll acceleration and speed multiplier adjustments.

---

## Milestone 7: System Monitor & Hardware Alerts 📊 ✅

*Inspired by Vorssaint System Monitor & Menu Bar Readouts*

- [X] **Hardware Resource Monitoring**:
  - Real-time CPU usage (overall & per-core), memory pressure, network bandwidth, battery state, and thermal sensors (`knobu sysmon` + System Monitor UI).
- [X] **Top Bar Metrics**:
  - Optional compact RAM metric readout directly in the top notification tray header.
- [X] **Health Alerts**:
  - Configurable notifications for sustained CPU load (>90%), memory pressure (>95%), and low battery (<15%) with alert cooldown.

---

## Milestone 8: Everyday Power Tools & System Maintenance 🛠️ ✅

*Inspired by Vorssaint Cleaner, Port Manager & Media Tools*

- [X] **Port Manager**:
  - Inspect listening TCP/UDP ports (`ss -tulpn`) with 1-click process termination.
- [X] **Cleaning Mode**:
  - Fullscreen lock overlay that disables all keyboard and mouse inputs to allow wiping hardware safely.
- [X] **Cleaner & Uninstaller**:
  - Safe cleanup of user caches (`~/.cache`), crash dumps, and package manager residue (`apt clean`).
- [X] **Media Tools**:
  - Quick local video compression, GIF creation, and batch image format conversion via `ffmpeg`.

---

## Milestone 9: Developer PowerToys & Pointer Utilities 🎯 ✅

*Inspired by Microsoft PowerToys Environment Variables, Mouse Utilities, Hosts File Editor, Screen Ruler & File Locksmith*

- [X] **Environment Variables Manager**:
  - Visual editor for user environment variables persisted via XDG/systemd (`~/.config/environment.d/90-knobu.conf`) and synced live into active Wayland/X11 sessions (`systemctl --user set-environment` / `dbus-update-activation-environment`).
  - Toggleable variable profiles, live read-only view of inherited System variables, and `PATH` segment helpers.
- [X] **Mouse Highlighter & Find My Mouse**:
  - **Find My Mouse (`Super+Alt+F` / Shake)**: Shake mouse or trigger spotlight overlay (`knobu find-mouse`) plus synced GNOME `locate-pointer` Ctrl locator ring.
- [X] **Hosts File Editor**:
  - Safe visual `/etc/hosts` editor to add, filter, and toggle domain/IP entries on or off, saving via `pkexec` with automatic backup.
- [X] **Screen Ruler & File Locksmith**:
  - **Screen Ruler (`Super+Shift+M`)**: Capture silent screenshot (`capture.py`) and measure pixel distances, spacing guides, and bounding boxes with copy-to-clipboard.
  - **File Locksmith**: Inspect processes holding open file descriptors on any chosen file or directory (`/proc/*/fd`) with 1-click process termination.
  - **Image Resizer**: Batch scale presets (`Small`, `Medium`, `Large`, `50%`) integrated into Media Tools.

---

## Milestone 10: Cloud, Networking & AWS DevOps Toolkit ☁️🌐 ✅

*Tailored for Cloud & DevOps Engineers (AWS CLI, Network Diagnostics, Docker & Kubernetes Contexts)*

- [X] **Network & IP Inspector**:
  - Live detection of active Wi-Fi SSID / Ethernet / VPN (`nmcli` + `ip -j`), Private IPv4/IPv6, Gateway, and cached Public IP (with tray readout, auto-refresh on menu open, and discrete 1-click copy).
- [X] **In-App Networking Diagnostics**:
  - **DNS Lookup**: Query `A`, `AAAA`, `CNAME`, `MX`, `TXT`, `NS` records via `dig` (and socket fallback) with custom resolver selector.
  - **SSL/TLS Certificate Inspector**: Check expiry countdown days, issuer, and SANs for any `host:port` via native SSL/socket inspection.
  - **TCP Port Ping & HTTP Timing**: Check `host:port` reachability latency, HTTP status code and latency probes, and pure-Python CIDR subnet calculator (`netmask`, `broadcast`, `usable hosts`).
- [X] **AWS CLI Configuration & Active Profile Manager**:
  - Parse `~/.aws/config` & `~/.aws/credentials` (masked secrets), display the **currently active `AWS_PROFILE` & region**, and inspect SSO/role configuration.
  - **1-Click Profile Switcher** (Settings UI + Tray Menu): updates `AWS_PROFILE` & `AWS_DEFAULT_REGION` via `~/.config/environment.d/90-knobu.conf` + `systemctl --user set-environment`.
  - **Live Identity & SSO**: Verify credentials via `aws sts get-caller-identity` (Account ID & ARN) directly in UI and via `knobu aws-whoami`.
- [X] **Container & Infra Context Quick View**:
  - View/switch active `kubectl` context (`kubectl config current-context`) and view running `docker ps` containers with CLI inspection (`knobu containers`).

---

## Milestone 11: Rule-Based Automation Engine (Mac Shortcuts Style) ⚡ ✅

*Inspired by macOS Shortcuts, Automator & AppleScript Triggers ("When X happens -> Do Y")*

- [X] **Trigger Listeners (Daemon-Integrated)**:
  - Network/Wi-Fi SSID change, Power/Battery threshold, and Cron/Time schedules (`knobu automations`, `knobu run-automation`).
- [X] **Conditional Actions**:
  - Chain actions: switch theme (light/dark), toggle Awake, toggle Master Bypass (gaming), run shell script, or send notification.
- [X] **Automation Builder UI**:
  - Visual "When [Trigger] -> If [Condition] -> Then [Action]" rule editor with enable/disable switches, execution history log, and "Run Now" test button (`knobu automations`).

---

## Milestone 12: Extended Microsoft PowerToys for Linux 🧩 ✅

*Remaining high-value PowerToys utilities adapted cleanly for Wayland & X11*

- [X] **Advanced Paste (Clipboard Transforms)**:
  - Format JSON, strip formatting, Base64 encode/decode, URL decode, and convert casing (`snake_case` / `camelCase` / `UPPER`) directly inside `Super+V` Clipboard History.
- [X] **Light Switch (Auto Dark/Light Theme)**:
  - Switch GNOME (`color-scheme`) / KDE (`plasma-apply-colorscheme`) theme automatically by schedule or sunrise/sunset (`knobu theme`).
- [X] **Shortcut Guide (`Super+Shift+?`)**:
  - Interactive cheat-sheet overlay listing all configured Knobu and desktop shortcuts (`knobu shortcut-guide`).
- [X] **Workspaces Launcher**:
  - Save named app + layout groups ("Dev Ops", "Review") and launch them together in one click (`knobu workspace`).
- [X] **ZoomIt & Quick Accent**:
  - Screen freeze-zoom & pen/arrow/box annotation overlay (`knobu zoomit`), plus Quick Accent character picker (`knobu quick-accent`).

---

## Milestone 13: Cloud Sync, System Tools & Wayland Window Bridge 🚀 ✅

*Architecture restructuring, enterprise cloud backup, native Wayland window controls, and static docs portal*

- [X] **Architecture Reorganization**:
  - **DevOps on Cloud**: Relocate Port Manager (`knobu ports`) and Hosts File Editor (`/etc/hosts`) into DevOps on Cloud.
  - **Cloud Integrations**: Add active AWS CLI profile switcher and Kubernetes context switcher (`kubectl config use-context`) directly in UI and CLI.
  - **System Tools (New Category)**: Separate System Tools from Power Tools, housing System Cleaner (`~/.cache`, crash dumps, apt), Package Uninstaller, Environment Variables Manager, and File Locksmith.
  - **Universal Bypass Mode**: Add per-feature bypass switches across every module in UI and config for seamless OS troubleshooting.
- [X] **Native Wayland Window Management & Pointer Fixes**:
  - **Wayland Window Bridge**: Bundle native GNOME Shell Extension (`knobu-window-bridge@knobu.org`) providing D-Bus controls for Always on Top (`Super+Alt+T`), FancyZones window snapping, and clean window maximizing under native Wayland.
  - **Find My Mouse Spotlight Fix**: Replace static screenshot center circles with live dynamic cursor coordinates and native GNOME `locate-pointer` ripple rings.
- [X] **Automation Engine Expansion & Recommendations**:
  - Expand triggers (Wi-Fi connect/disconnect, VPN, battery thresholds, process launch/exit, screen locks, schedules).
  - Expand conditions (Wi-Fi SSID lists, battery ranges, power sources, running processes, time windows).
  - Predefined Recommendation Templates (DevOps Workday, Gaming Passthrough, Low Battery Saver, Secure Screen Lock).
- [X] **GitHub Gist Cloud Backup & Synchronization**:
  - Authenticated GitHub Gist cloud backup supporting personal access tokens (PAT).
  - Automated background sync on configuration changes or periodic schedules, plus manual 1-click push/pull sync.
- [X] **Static Documentation Website (GitHub Pages)**:
  - Complete, self-contained, responsive static documentation site in `docs-site/` ready for self-hosted GitHub Pages deployment.
- [X] **Comprehensive Issue & Bug Tracking**:
  - Maintain centralized bug tracking in `BUGS.md` with root causes, affected environments, and verification criteria.

---

## Milestone 14: Desktop Customization, Appearance & System Preferences Suite 🎨 ✅

*Deep desktop personalization, display geometry, sound customization, and startup app controls*

- [X] **Startup Applications Manager**:
  - Full management of login startup applications (`~/.config/autostart` and `/etc/xdg/autostart`).
  - Toggle autostart entries on/off, add custom startup applications (`Exec`, `Name`, `Icon`), and remove entries.
- [X] **Typography & System Fonts**:
  - System font chooser (`font-name`) and Document font chooser (`document-font-name`).
  - Monospace font chooser (`monospace-font-name`) for terminals and IDEs.
  - Font scaling factor adjustments, antialiasing options (`rgba`, `grayscale`, `none`), and font hinting levels (`slight`, `medium`, `full`).
- [X] **Appearance & Desktop Theming**:
  - **Cursor Themes & Sizing**: Choose from installed cursor themes and set hardware cursor size (24, 32, 48, 64 px).
  - **Icon Themes**: Switch system-wide icon theme sets across standard and user icon paths.
  - **Legacy Applications (GTK Theme)**: Configure legacy GTK3/GTK4 theme overrides (`gtk-theme`).
  - **Desktop Background (Wallpaper)**: Wallpaper picker with independent Light Mode and Dark Mode pairing (`picture-uri` & `picture-uri-dark`), and placement options (`zoom`, `centered`, `scaled`, `spanned`).
- [X] **Display Resolution, Zoom & Scaling Adjustments**:
  - Read active monitors and supported display resolution modes via native Mutter D-Bus (`org.gnome.Mutter.DisplayConfig`) and `xrandr`.
  - Adjust screen resolutions, aspect ratios, and fractional scaling/zoom ratios (100%, 125%, 150%, 175%, 200%) with a 15-second safety revert confirmation dialog.
- [X] **Sound Profiles & Notification Ringtones**:
  - System sound theme selector (`theme-name` in `/usr/share/sounds/`).
  - Toggle system event alerts and input feedback sounds.
  - Custom notification ringtone sound picker (`.ogg`/`.wav`) with live playback preview.
- [X] **Notification Preferences**:
  - Global notification banner toggles and lock-screen visibility controls.
  - Per-application notification permission management (`org.gnome.desktop.notifications`).

---

## Milestone 15: Full Rust Rewrite 🦀 (In Progress — Phased Migration)

*Rewrite the Knobu daemon, CLI, and GTK4/libadwaita UI in Rust for lower memory usage, single-binary distribution, and native `evdev`/`uinput`/D-Bus performance.*

- [X] **Core & Config**:
  - `serde` + `toml` configuration management with atomic writes, JSON backup/restore, and full UTF-8/emoji round-trip (`src/config.rs`).
  - Systemd user service (`src/service.rs`), CLI (`clap` in `src/cli.rs`), signal-aware daemon (`src/daemon.rs`), and structured logging (`tracing`).
- [~] **Input & Daemon Modules**:
  - Core logic ported & tested in Rust (39 passing unit tests): `awake` (wired to daemon), `clipboard` (SQLite via bundled `rusqlite`, URL cleaner, Advanced Paste transforms), `commandbar` (safe math evaluator + unit converter), `notifications` (SQLite history store), `cloud_backup` (`0600` sync config + bundle builder), `touchpad` (`GestureRecognizer` state machine), `powertools` (`devops`, `aws_cli`, `ports`, `cron`, `envvars`, `hosts`, `locksmith`, `network`, `cleaner`, `media`, `theme`, `workspaces`), `sysmon`, `sound` (`wpctl`), `windows` (`zones`), `keyboard` (snippets + quit guard), `automation`, and hardware `Debouncer`.
  - Remaining: live `evdev`/`uinput` grab loops, `zbus` D-Bus monitors, full `commandbar` app/emoji/window providers, TLS HTTP client for Gist push/pull & SSL cert inspection, `system_prefs`, and removing `src/knobu/*.py`.
- [~] **Desktop UI**:
  - `gtk4-rs` + `libadwaita` (`v1_5`) native app (`src/ui.rs`) with 8 wired windows: Settings (`Dashboard`, `Modules`, `System Monitor`, `DevOps & Ports`, `About`), **Command Bar**, **Clipboard History**, **Notification Center**, **FancyZones**, **Shortcut Guide**, **Cleaning Mode**, and **Quick Accent** — zero warnings.
  - Native `ksni 0.3` (pure-Rust `zbus`) system tray (`src/tray.rs`) wired into the daemon with live Network/IP, AWS profile, Master Bypass toggle, Awake submenu, and quick launchers.
  - Remaining: pixel overlays (Screen Ruler, Color Picker, Text Extractor, ZoomIt), live `evdev`/`uinput` grab loops, and retiring `src/knobu/*.py` once full parity is verified.

