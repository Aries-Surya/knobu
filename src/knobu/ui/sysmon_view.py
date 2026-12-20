"""Interactive Windows Task Manager-style live graphs & process view for System Monitor."""

from __future__ import annotations

from collections import deque
import subprocess
import threading

from gi.repository import Adw, GLib, Gtk

from knobu.modules.powertools import kill_process
from knobu.modules.sysmon import SystemMetrics, collect_metrics


def _list_top_processes(query: str = "", limit: int = 25) -> list[tuple[int, str, float, float]]:
    """Return top processes sorted by CPU usage: (pid, name, cpu_pct, mem_pct)."""
    try:
        r = subprocess.run(
            ["ps", "-eo", "pid,comm,pcpu,pmem", "--sort=-pcpu", "--no-headers"],
            capture_output=True,
            text=True,
            timeout=2,
            check=False,
        )
        if r.returncode != 0:
            return []
    except (OSError, subprocess.TimeoutExpired):
        return []

    q = query.strip().lower()
    out: list[tuple[int, str, float, float]] = []
    for line in r.stdout.splitlines():
        parts = line.split(None, 3)
        if len(parts) < 4:
            continue
        try:
            pid = int(parts[0])
            name = parts[1]
            cpu = float(parts[2])
            mem = float(parts[3])
        except ValueError:
            continue
        if q and q not in name.lower() and q not in str(pid):
            continue
        out.append((pid, name, cpu, mem))
        if len(out) >= limit:
            break
    return out


class LiveGraph(Gtk.DrawingArea):
    """Rolling Task Manager-style Cairo area graph supporting 1 or 2 series."""

    def __init__(
        self,
        color: tuple[float, float, float],
        *,
        secondary_color: tuple[float, float, float] | None = None,
        max_val: float | None = 100.0,
        height: int = 128,
        maxlen: int = 60,
    ) -> None:
        super().__init__(hexpand=True, content_height=height)
        self._color = color
        self._color2 = secondary_color
        self._fixed_max = max_val
        self._series1: deque[float] = deque([0.0] * maxlen, maxlen=maxlen)
        self._series2: deque[float] = deque([0.0] * maxlen, maxlen=maxlen)
        self._maxlen = maxlen
        self.set_draw_func(self._draw)

    def push(self, val1: float, val2: float = 0.0) -> None:
        self._series1.append(max(0.0, float(val1)))
        if self._color2 is not None:
            self._series2.append(max(0.0, float(val2)))
        self.queue_draw()

    def _draw_series(self, cr, w: int, h: int, vals: deque[float], max_v: float, color) -> None:
        r, g, b = color
        n = len(vals)
        if n < 2 or max_v <= 0:
            return
        step = w / (self._maxlen - 1)
        pts = [(i * step, h - (min(v, max_v) / max_v) * (h - 6) - 3) for i, v in enumerate(vals)]

        # Filled area
        cr.move_to(pts[0][0], h)
        for x, y in pts:
            cr.line_to(x, y)
        cr.line_to(pts[-1][0], h)
        cr.close_path()
        cr.set_source_rgba(r, g, b, 0.22)
        cr.fill()

        # Crisp line stroke
        cr.move_to(pts[0][0], pts[0][1])
        for x, y in pts[1:]:
            cr.line_to(x, y)
        cr.set_source_rgba(r, g, b, 0.95)
        cr.set_line_width(2.0)
        cr.stroke()

    def _draw(self, _area, cr, w: int, h: int) -> None:
        if w <= 0 or h <= 0:
            return
        # Background
        radius = 10
        cr.new_sub_path()
        cr.arc(w - radius, radius, radius, -1.5708, 0)
        cr.arc(w - radius, h - radius, radius, 0, 1.5708)
        cr.arc(radius, h - radius, radius, 1.5708, 3.1416)
        cr.arc(radius, radius, radius, 3.1416, 4.7124)
        cr.close_path()
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.18)
        cr.fill_preserve()
        cr.clip()

        # Subtle gridlines
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.07)
        cr.set_line_width(1.0)
        for i in range(1, 4):
            y = h * i / 4.0
            cr.move_to(0, y)
            cr.line_to(w, y)
            cr.stroke()
        for i in range(1, 6):
            x = w * i / 6.0
            cr.move_to(x, 0)
            cr.line_to(x, h)
            cr.stroke()

        if self._fixed_max is not None:
            max_v = self._fixed_max
        else:
            peak = max(max(self._series1, default=0.0), max(self._series2, default=0.0))
            max_v = max(100.0, peak * 1.2)

        if self._color2 is not None:
            self._draw_series(cr, w, h, self._series2, max_v, self._color2)
        self._draw_series(cr, w, h, self._series1, max_v, self._color)


def _metric_card(
    title: str,
    color: tuple[float, float, float],
    *,
    secondary_color: tuple[float, float, float] | None = None,
    max_val: float | None = 100.0,
) -> tuple[Gtk.Box, Gtk.Label, Gtk.Label, LiveGraph]:
    card = Gtk.Box(
        orientation=Gtk.Orientation.VERTICAL,
        spacing=8,
        hexpand=True,
        valign=Gtk.Align.FILL,
        css_classes=["card", "bento-card"],
    )
    head = Gtk.Box(spacing=8)
    title_lbl = Gtk.Label(label=title, xalign=0, hexpand=True, css_classes=["heading"])
    val_lbl = Gtk.Label(label="—", xalign=1, css_classes=["title-3"])
    head.append(title_lbl)
    head.append(val_lbl)
    sub_lbl = Gtk.Label(label="Sampling...", xalign=0, css_classes=["caption", "dim-label"])
    graph = LiveGraph(color, secondary_color=secondary_color, max_val=max_val)
    card.append(head)
    card.append(sub_lbl)
    card.append(graph)
    return card, val_lbl, sub_lbl, graph


def build_sysmon_dashboard(page: Gtk.Widget) -> Gtk.Box:
    """Build the interactive live System Monitor dashboard (graphs, cores, battery, processes)."""
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)

    # Top controls bar
    ctrl = Gtk.Box(spacing=12, css_classes=["card", "bento-card"])
    ctrl.append(Gtk.Label(label="Live Performance Dashboard", xalign=0, hexpand=True, css_classes=["title-4"]))
    status_lbl = Gtk.Label(label="Live · 1.5s interval", css_classes=["caption", "dim-label"])
    pause_btn = Gtk.ToggleButton(icon_name="media-playback-pause-symbolic", tooltip_text="Pause/Resume live updates",
                                 css_classes=["flat"])
    refresh_btn = Gtk.Button(icon_name="view-refresh-symbolic", tooltip_text="Sample now", css_classes=["flat"])
    ctrl.append(status_lbl)
    ctrl.append(pause_btn)
    ctrl.append(refresh_btn)
    root.append(ctrl)

    # 2x2 live graph Bento grid
    graph_grid = Gtk.Grid(
        column_spacing=16,
        row_spacing=16,
        column_homogeneous=True,
        row_homogeneous=False,
        hexpand=True,
    )
    cpu_card, cpu_val, cpu_sub, cpu_graph = _metric_card("CPU Utilization", (0.21, 0.52, 0.89), max_val=100.0)
    mem_card, mem_val, mem_sub, mem_graph = _metric_card("Memory Usage", (0.57, 0.25, 0.67), max_val=100.0)
    tmp_card, tmp_val, tmp_sub, tmp_graph = _metric_card("Thermal Peak", (0.90, 0.38, 0.0), max_val=110.0)
    net_card, net_val, net_sub, net_graph = _metric_card(
        "Network Throughput",
        (0.18, 0.76, 0.49),
        secondary_color=(0.20, 0.82, 0.78),
        max_val=None,
    )
    graph_grid.attach(cpu_card, 0, 0, 1, 1)
    graph_grid.attach(mem_card, 1, 0, 1, 1)
    graph_grid.attach(tmp_card, 0, 1, 1, 1)
    graph_grid.attach(net_card, 1, 1, 1, 1)
    root.append(graph_grid)

    # Per-core bars + Power & Battery row
    mid_grid = Gtk.Grid(
        column_spacing=16,
        row_spacing=16,
        column_homogeneous=True,
        row_homogeneous=False,
        hexpand=True,
    )

    cores_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, css_classes=["card", "bento-card"])
    cores_card.append(Gtk.Label(label="Per-Core CPU Load", xalign=0, css_classes=["heading"]))
    cores_grid = Gtk.Grid(column_spacing=12, row_spacing=6, column_homogeneous=True, hexpand=True)
    core_bars: list[tuple[Gtk.Label, Gtk.ProgressBar]] = []
    cores_card.append(cores_grid)
    mid_grid.attach(cores_card, 0, 0, 1, 1)

    bat_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, css_classes=["card", "bento-card"])
    bat_head = Gtk.Box(spacing=8)
    bat_head.append(Gtk.Label(label="Power and Battery", xalign=0, hexpand=True, css_classes=["heading"]))
    bat_val = Gtk.Label(label="—", xalign=1, css_classes=["title-3"])
    bat_head.append(bat_val)
    bat_sub = Gtk.Label(label="Checking power supply...", xalign=0, css_classes=["caption", "dim-label"])
    bat_bar = Gtk.ProgressBar(hexpand=True)
    bat_card.append(bat_head)
    bat_card.append(bat_sub)
    bat_card.append(bat_bar)
    mid_grid.attach(bat_card, 1, 0, 1, 1)
    root.append(mid_grid)

    # Interactive Top Processes list
    proc_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, css_classes=["card", "bento-card"])
    proc_grp = Adw.PreferencesGroup(
        title="Running Processes (Top by CPU)",
        description="Filter active processes and terminate unresponsive tasks.",
    )
    proc_filter = Adw.EntryRow(title="Filter by process name or PID")
    proc_grp.add(proc_filter)
    proc_list = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE, css_classes=["boxed-list"])
    proc_scroll = Gtk.ScrolledWindow(
        hscrollbar_policy=Gtk.PolicyType.NEVER,
        vscrollbar_policy=Gtk.PolicyType.AUTOMATIC,
        max_content_height=260,
        min_content_height=140,
        propagate_natural_height=True,
        margin_top=8,
        child=proc_list,
    )
    proc_grp.add(proc_scroll)
    proc_card.append(proc_grp)
    root.append(proc_card)

    alive = [True]
    sampling = [False]
    proc_rows: list[Gtk.Widget] = []

    def _update_cores(per_core: list[float]) -> None:
        if len(core_bars) != len(per_core):
            child = cores_grid.get_first_child()
            while child is not None:
                nxt = child.get_next_sibling()
                cores_grid.remove(child)
                child = nxt
            core_bars.clear()
            cols = 4 if len(per_core) >= 8 else 2
            for i in range(len(per_core)):
                box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
                lbl = Gtk.Label(label=f"C{i}: 0%", xalign=0, css_classes=["caption", "dim-label"])
                bar = Gtk.ProgressBar(hexpand=True)
                box.append(lbl)
                box.append(bar)
                cores_grid.attach(box, i % cols, i // cols, 1, 1)
                core_bars.append((lbl, bar))
        for i, val in enumerate(per_core):
            lbl, bar = core_bars[i]
            lbl.set_label(f"C{i}: {val:.0f}%")
            bar.set_fraction(max(0.0, min(1.0, val / 100.0)))

    def _update_procs(procs: list[tuple[int, str, float, float]]) -> None:
        for r in proc_rows:
            proc_list.remove(r)
        proc_rows.clear()
        if not procs:
            empty = Adw.ActionRow(use_markup=False, title="No matching processes")
            proc_list.append(empty)
            proc_rows.append(empty)
            return
        for pid, name, cpu, mem in procs:
            row = Adw.ActionRow(
                use_markup=False,
                title=f"{name} (PID {pid})",
                subtitle=f"CPU {cpu:.1f}% · RAM {mem:.1f}%",
            )
            kill_btn = Gtk.Button(
                label="End Task",
                valign=Gtk.Align.CENTER,
                css_classes=["pill", "destructive-action"],
            )

            def on_kill(b, target_pid=pid, r=row):
                b.set_sensitive(False)

                def worker():
                    _ok, msg = kill_process(target_pid)
                    GLib.idle_add(lambda: (r.set_subtitle(msg), False)[-1])

                threading.Thread(target=worker, daemon=True).start()

            kill_btn.connect("clicked", on_kill)
            row.add_suffix(kill_btn)
            proc_list.append(row)
            proc_rows.append(row)

    def apply_sample(m: SystemMetrics, procs: list[tuple[int, str, float, float]]) -> bool:
        if not alive[0]:
            return False
        cpu_val.set_label(f"{m.cpu_percent:.1f}%")
        cpu_sub.set_label(f"{len(m.per_core)} logical cores")
        cpu_graph.push(m.cpu_percent)

        mem_val.set_label(f"{m.mem_percent:.1f}%")
        mem_sub.set_label(f"{m.mem_used_gb:.2f} / {m.mem_total_gb:.2f} GB")
        mem_graph.push(m.mem_percent)

        tmp_val.set_label(f"{m.max_temp_c:.1f} °C")
        tmp_sub.set_label("High thermal load" if m.max_temp_c >= 80 else "Normal operating range")
        tmp_graph.push(m.max_temp_c)

        net_val.set_label(f"↓ {m.net_rx_kbps:.0f} KB/s")
        net_sub.set_label(f"Down: {m.net_rx_kbps:.1f} KB/s · Up: {m.net_tx_kbps:.1f} KB/s")
        net_graph.push(m.net_rx_kbps, m.net_tx_kbps)

        bat_val.set_label(f"{m.battery_percent}%")
        bat_sub.set_label("AC Connected" if m.ac_online else "Discharging on Battery")
        bat_bar.set_fraction(max(0.0, min(1.0, m.battery_percent / 100.0)))

        _update_cores(m.per_core)
        _update_procs(procs)
        sampling[0] = False
        return False

    def trigger_sample(*_args) -> None:
        if not alive[0] or sampling[0]:
            return
        sampling[0] = True
        q = proc_filter.get_text()

        def worker():
            m = collect_metrics(sample_sec=0.15)
            procs = _list_top_processes(q, limit=25)
            GLib.idle_add(apply_sample, m, procs)

        threading.Thread(target=worker, daemon=True).start()

    def on_pause(btn: Gtk.ToggleButton) -> None:
        paused = btn.get_active()
        btn.set_icon_name("media-playback-start-symbolic" if paused else "media-playback-pause-symbolic")
        status_lbl.set_label("Paused" if paused else "Live · 1.5s interval")

    def on_tick() -> bool:
        if not alive[0]:
            return False
        if not pause_btn.get_active():
            trigger_sample()
        return True

    pause_btn.connect("toggled", on_pause)
    refresh_btn.connect("clicked", trigger_sample)
    proc_filter.connect("changed", lambda _e: trigger_sample())
    page.connect("destroy", lambda _w: alive.__setitem__(0, False))

    trigger_sample()
    GLib.timeout_add(1500, on_tick)
    return root
