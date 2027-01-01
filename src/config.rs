//! User configuration: %APPDATA%\winstats\config.toml

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::widgets::Kind;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Where the strip goes: "right" (left of the system tray), "left" (left edge of the taskbar)
    pub position: String,
    /// Monitor device interface for the strip. Empty follows the primary taskbar.
    pub monitor: String,
    /// Extra pixels (DIP) to shift the strip away from the edge it is attached to.
    pub offset: i32,
    /// Widgets in display order.
    pub widgets: Vec<String>,
    /// Refresh interval in milliseconds.
    pub update_ms: u32,
    /// Draw a 3-letter vertical label next to chart widgets.
    pub labels: bool,
    /// Colour cpu bars by utilisation (green/yellow/red) instead of a single accent colour.
    pub utilization_colors: bool,
    /// Drive letter for the disk widget free-space readout.
    pub disk: String,
    /// Accent colour: palette name ("system", "blue", "green", ...) or hex like "#2E7CF6".
    pub accent: String,
    /// Box outlines and labels of the widgets, for a light and a dark taskbar: palette name or
    /// "#RRGGBB"; empty = the theme's grey.
    pub outline_light: String,
    pub outline_dark: String,
    /// Per-module colour mode: module (cpu, gpu, mem, disk, net) -> "accent" | "utilization" | "mono" | palette name | hex.
    pub colors: BTreeMap<String, String>,
    /// Force theme: "auto" | "dark" | "light"
    pub theme: String,
    /// Popup background: "more" (thinner than the system material) | "system" | "less" | "solid"
    pub popup_opacity: String,
    /// Text size multiplier for widgets: 0.85 | 1.0 | 1.15 | 1.3
    pub font_scale: f32,
    /// Show P-cores first, then E-cores, instead of the hardware order Windows uses.
    pub group_pe_cores: bool,
    /// Draw a divider between P and E cores in the bar chart and the popup.
    pub split_pe_cores: bool,
    /// Width of line/network/disk chart widgets in DIP: 34 | 48 | 64 | 96
    pub chart_width: u32,
    /// Width of one core bar in the CPU bar chart, the same for every machine: "small" | "medium" | "large"
    pub bar_width: String,
    /// Rows in the popup process lists: 5 | 10 | 15 | 20
    pub top_processes: u32,
    /// How often the popup process lists refresh, ms (the charts follow `update_ms`)
    pub proc_update_ms: u32,
    /// Process lists show system processes (services, other accounts) / the user's own
    pub proc_show_system: bool,
    pub proc_show_user: bool,
    /// Popups whose "More" rows are open, e.g. "more:cpu"
    pub popup_more: Vec<String>,
    /// "Where the memory goes" in the memory popup as one bar instead of the pie chart
    pub mem_breakdown_bar: bool,
    /// The battery widget's layout: "horizontal", "compact", "vertical", "vertical_pct"
    pub battery_view: String,
    /// The GPU popup's process list ordered by video memory instead of GPU load
    pub gpu_procs_by_vram: bool,
    /// How many times winstats has started (the agent hint waits for the second start)
    pub launches: u32,
    /// The "watch other computers too?" question was asked
    pub agent_hint_shown: bool,
    /// The NPU widget was put on the strip once (a configuration from before the NPU module gets
    /// it on the first start on a machine with an NPU; removed after that, it stays away)
    pub npu_shown: bool,
    /// This machine's popup rows ("cpu.idle", "gpu.load") whose place is flipped from the
    /// default: shown with the fold closed instead of only under "More", or the other way round.
    /// Each remote machine has its own (`RemoteCfg::popup_rows`).
    pub popup_rows: Vec<String>,
    /// Order of this machine's popup rows the user dragged ("cpu.load", "cpu.uptime", ...); rows
    /// not listed follow the listed row they come after by default
    pub popup_order: Vec<String>,
    /// Popup rows and blocks switched off altogether ("cpu.idle", "net.ping"): not shown, not
    /// even under "More". For every machine.
    pub popup_hidden: Vec<String>,
    /// How the popup graphs are drawn: graph ("load", "cores", "gpu", ...) -> kind ("columns",
    /// "ring", ...), or "off". Graphs not listed look as they do by default.
    pub charts: BTreeMap<String, String>,
    /// Colours, fill, grid and process rows of the popups, by module
    pub popup_look: BTreeMap<String, PopupLook>,
    /// Vertical taskbar: chart widgets (by name, e.g. "cpu_line", "node1/net_chart") drawn across
    /// the full width of the taskbar, which shows a longer history.
    pub stretched: Vec<String>,
    /// UI language: "auto" (Windows UI language) or a locale code such as "en", "de", "zh-Hant".
    pub language: String,
    /// Network interfaces (by alias, e.g. "Wi-Fi") left out of the widget and the chart.
    pub net_disabled: Vec<String>,
    /// Network speed display: "bytes" (B/s, binary prefixes) | "bits" (bps, decimal prefixes).
    /// Applies to local and remote widgets and popups; other values use bytes.
    pub net_unit: String,
    /// Put upload above download in local and remote network speed widgets.
    pub net_upload_first: bool,
    /// Temperature display: "celsius" (°C) | "fahrenheit" (°F). Applies to the CPU, GPU and
    /// disk temperatures in the popups, local and remote; other values use celsius. Sensors
    /// and the remote protocol always speak Celsius; the conversion happens at display time.
    pub temp_unit: String,
    /// Physical disks (by model) left out of the widget and the chart.
    pub disks_disabled: Vec<String>,
    /// Video adapters (by name) left out of the GPU load; the popup shows the first enabled one.
    pub gpu_disabled: Vec<String>,
    /// Series drawn in the network popup chart (clicking Download / Upload toggles them).
    pub net_chart_rx: bool,
    pub net_chart_tx: bool,
    /// Host the network popup pings for the latency and jitter rows; empty switches it off.
    pub ping_host: String,
    /// A second host pinged alongside the first (empty = none).
    pub ping_host2: String,
    /// The user's own DNS servers for the network popup's "Custom" choice, comma separated.
    pub dns_custom: String,
    /// Listen for winstats-agent beacons on the network (Remote menu).
    pub discovery: bool,
    /// Remote machines by key; widgets refer to them as "<key>/<widget>".
    pub remotes: BTreeMap<String, RemoteCfg>,
    /// Act as an agent: announce this machine and serve its metrics to other winstats.
    pub share: bool,
    /// identity used when sharing; generated once
    pub share_id: String,
    /// name announced when sharing; empty = computer name
    pub share_name: String,
    pub share_port: u16,
    /// masters must present this token when sharing is on; empty = anyone on the network
    pub share_token: String,
    /// How the strip is hosted: "auto" (floating on Windows 7, embedded otherwise),
    /// "embedded" (child of the taskbar) or "floating" (always-on-top window over the taskbar).
    pub mode: String,
    /// Smooth popup animations (the battery power flow); off also when Windows turns animation
    /// effects off or energy saver is on.
    pub animations: bool,
    /// Look of the strip and the popups: "windows" (like the taskbar) | "vivid" | "mono" | "classic"
    pub style: String,
    /// Hours of history in the battery popup charts: 1 | 6 | 24
    pub battery_history_hours: u32,
    /// Moving flows and glides: "auto" (as Windows' animation effects), "on", "off"
    pub animation_mode: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            position: "right".into(),
            monitor: String::new(),
            offset: 0,
            widgets: vec![
                "cpu_bars".into(),
                "cpu_line".into(),
                "mem".into(),
                "gpu".into(),
                "npu".into(),
                "net".into(),
                "disk".into(),
                "battery".into(),
            ],
            update_ms: 1000,
            labels: true,
            utilization_colors: false,
            disk: "C:".into(),
            accent: "blue".into(),
            outline_light: String::new(),
            outline_dark: String::new(),
            colors: BTreeMap::new(),
            theme: "auto".into(),
            popup_opacity: "system".into(),
            font_scale: 1.0,
            group_pe_cores: false,
            split_pe_cores: true,
            chart_width: 34,
            bar_width: "small".into(),
            mode: "auto".into(),
            top_processes: 8,
            proc_update_ms: 2000,
            proc_show_system: true,
            proc_show_user: true,
            popup_more: Vec::new(),
            mem_breakdown_bar: false,
            battery_view: "horizontal".into(),
            gpu_procs_by_vram: false,
            launches: 0,
            agent_hint_shown: false,
            npu_shown: false,
            popup_rows: Vec::new(),
            popup_order: Vec::new(),
            popup_hidden: Vec::new(),
            charts: BTreeMap::new(),
            popup_look: BTreeMap::new(),
            stretched: Vec::new(),
            language: "auto".into(),
            net_disabled: Vec::new(),
            net_unit: "bytes".into(),
            net_upload_first: false,
            temp_unit: "celsius".into(),
            disks_disabled: Vec::new(),
            gpu_disabled: Vec::new(),
            net_chart_rx: true,
            net_chart_tx: true,
            ping_host: "1.1.1.1".into(),
            ping_host2: String::new(),
            dns_custom: String::new(),
            discovery: false,
            remotes: BTreeMap::new(),
            share: false,
            share_id: String::new(),
            share_name: String::new(),
            share_port: 47778,
            share_token: String::new(),
            animations: true,
            style: "windows".into(),
            battery_history_hours: 6,
            animation_mode: "auto".into(),
        }
    }
}

/// How one module's popup is drawn (the settings window).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PopupLook {
    /// colour pair of the graphs: 0 = the module's own colours, else `popup::PAIRS`
    pub palette: u8,
    /// area under the lines: "gradient" | "flat" | "none"
    pub fill: String,
    /// quiet grid lines behind the graphs
    pub grid: bool,
    /// rows of the process list; 0 = no list, unset = `Config::top_processes`
    pub processes: Option<u32>,
}

impl Default for PopupLook {
    fn default() -> Self {
        Self { palette: 0, fill: "gradient".into(), grid: true, processes: None }
    }
}

/// One remote machine (a winstats-agent).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteCfg {
    /// the agent's installation id from its beacon; the binding survives renames and new IPs
    pub id: String,
    /// last name the agent announced
    pub name: String,
    /// "host:port"; learned from the beacon, or typed in for machines discovery cannot reach
    pub address: String,
    pub enabled: bool,
    /// vertical label next to this machine's widgets (up to 4 characters)
    pub label: String,
    pub token: String,
    /// colour mode per module, like `colors`
    pub colors: BTreeMap<String, String>,
    pub net_disabled: Vec<String>,
    pub disks_disabled: Vec<String>,
    /// vertical label next to this machine's widgets on / off (the global `labels` still rules)
    pub labels: bool,
    /// divider between P and E cores (and clusters) in this machine's bar chart
    pub split_pe: bool,
    /// P-cores first, then E-cores, instead of the hardware order the agent reports
    pub group_pe: bool,
    /// this machine's popup rows shown or folded away against the default, like `Config::popup_rows`
    pub popup_rows: Vec<String>,
    /// this machine's order of the popup rows, like `Config::popup_order`
    pub popup_order: Vec<String>,
    /// this machine's battery widget layout, like `Config::battery_view`
    pub battery_view: String,
    /// this machine's popup graphs, like `Config::charts`; unset = the same as this PC's
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charts: Option<BTreeMap<String, String>>,
    /// this machine's popup colours, fill, grid and process rows, like `Config::popup_look`;
    /// unset = the same as this PC's
    #[serde(skip_serializing_if = "Option::is_none")]
    pub popup_look: Option<BTreeMap<String, PopupLook>>,
    /// this machine's popup rows switched off, like `Config::popup_hidden`; unset = this PC's
    #[serde(skip_serializing_if = "Option::is_none")]
    pub popup_hidden: Option<Vec<String>>,
    /// the preset this machine follows: machines with the same name share their module
    /// settings, a change on one is copied to the others. Empty = settings of its own.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub preset: String,
}

impl Default for RemoteCfg {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            address: String::new(),
            enabled: false,
            label: String::new(),
            token: String::new(),
            colors: BTreeMap::new(),
            net_disabled: Vec::new(),
            disks_disabled: Vec::new(),
            labels: true,
            split_pe: true,
            group_pe: false,
            popup_rows: Vec::new(),
            popup_order: Vec::new(),
            battery_view: "horizontal".into(),
            charts: None,
            popup_look: None,
            popup_hidden: None,
            preset: String::new(),
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        crate::util::config_dir().join("config.toml")
    }

    /// Load the config; write a default file if none exists.
    pub fn load() -> Config {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(s) => match toml::from_str::<Config>(&s) {
                Ok(c) => c,
                Err(e) => {
                    crate::log!("config parse error: {e}; using defaults");
                    Config::default()
                }
            },
            Err(_) => {
                let c = Config::default();
                c.save();
                c
            }
        }
    }

    /// How the popups are drawn.
    pub fn popup_prefs(&self) -> crate::popup::Prefs {
        self.popup_prefs_for(None)
    }

    /// How the popups of a machine are drawn: this PC's (None) or a remote one's, which
    /// follows this PC's where it has no settings of its own.
    pub fn popup_prefs_for(&self, machine: Option<&str>) -> crate::popup::Prefs {
        let rc = machine.and_then(|k| self.remotes.get(k));
        let mut charts = rc.and_then(|r| r.charts.clone()).unwrap_or_else(|| self.charts.clone());
        if self.mem_breakdown_bar {
            // before the graphs could be chosen the breakdown had a switch of its own
            charts.entry("mem".into()).or_insert_with(|| "bar".into());
        }
        let hidden = rc.and_then(|r| r.popup_hidden.as_ref()).unwrap_or(&self.popup_hidden);
        let look = rc.and_then(|r| r.popup_look.clone()).unwrap_or_else(|| self.popup_look.clone());
        crate::popup::Prefs { hidden: hidden.iter().cloned().collect(), charts, look, top: self.top_processes as usize }
    }

    /// A remote machine whose popup settings are about to change gets its own copy of this
    /// PC's first, so the change stays with it.
    pub fn own_popup_prefs(&mut self, key: &str) {
        let (charts, look, hidden) = (self.charts.clone(), self.popup_look.clone(), self.popup_hidden.clone());
        if let Some(rc) = self.remotes.get_mut(key) {
            rc.charts.get_or_insert(charts);
            rc.popup_look.get_or_insert(look);
            rc.popup_hidden.get_or_insert(hidden);
        }
    }

    /// Everything one module of a machine is set to: its widgets on the strip and how its
    /// popup looks. None = this PC; None back for a remote machine that is not configured.
    pub fn module_settings(&self, machine: Option<&str>, kind: Kind) -> Option<ModuleSettings> {
        let prefix = format!("{}.", kind.key());
        let names: Vec<&str> = crate::widgets::CATALOG.iter().filter(|(k, ..)| *k == kind).map(|(_, n, _)| *n).collect();
        let src = machine.unwrap_or("");
        let widgets = self
            .widgets
            .iter()
            .filter_map(|w| {
                let (s, n) = crate::widgets::split_name(w);
                (s == src && names.contains(&n)).then(|| n.to_string())
            })
            .collect();
        let prefs = self.popup_prefs_for(machine);
        let graphs: Vec<&str> = crate::popup::GROUPS.iter().filter(|g| g.kind == kind).map(|g| g.key).collect();
        let charts = prefs.charts.iter().filter(|(g, _)| graphs.contains(&g.as_str())).map(|(g, v)| (g.clone(), v.clone())).collect();
        let look = prefs.look.get(kind.key()).cloned();
        let mut hidden: Vec<String> = prefs.hidden.iter().filter(|h| h.starts_with(&prefix)).cloned().collect();
        hidden.sort();
        let (color, battery_view, split_pe, group_pe, rows, order) = match machine {
            None => (self.colors.get(kind.key()).cloned(), self.battery_view.clone(), self.split_pe_cores, self.group_pe_cores, &self.popup_rows, &self.popup_order),
            Some(k) => {
                let rc = self.remotes.get(k)?;
                (rc.colors.get(kind.key()).cloned(), rc.battery_view.clone(), rc.split_pe, rc.group_pe, &rc.popup_rows, &rc.popup_order)
            }
        };
        let pick = |list: &Vec<String>| list.iter().filter(|r| r.starts_with(&prefix)).cloned().collect();
        // "accent" is what no entry means too
        let color = color.filter(|c| c != "accent");
        Some(ModuleSettings { kind, widgets, color, battery_view, split_pe, group_pe, charts, look, hidden, rows: pick(rows), order: pick(order) })
    }

    /// Give one module of a machine the settings `m` holds (from `module_settings`). Widgets
    /// of a module the machine cannot feed are left out when `feeds` is false.
    pub fn set_module_settings(&mut self, machine: Option<&str>, m: &ModuleSettings, feeds: bool) {
        let kind = m.kind;
        let prefix = format!("{}.", kind.key());
        let names: Vec<&str> = crate::widgets::CATALOG.iter().filter(|(k, ..)| *k == kind).map(|(_, n, _)| *n).collect();
        let dst = machine.unwrap_or("").to_string();
        self.widgets.retain(|w| {
            let (s, n) = crate::widgets::split_name(w);
            !(s == dst && names.contains(&n))
        });
        if feeds {
            for n in &m.widgets {
                let full = if dst.is_empty() { n.clone() } else { format!("{dst}/{n}") };
                crate::widgets::toggle_widget(&mut self.widgets, &full);
            }
        }
        let graphs: Vec<&str> = crate::popup::GROUPS.iter().filter(|g| g.kind == kind).map(|g| g.key).collect();
        let swap = |list: &mut Vec<String>, new: &[String]| {
            list.retain(|r| !r.starts_with(&prefix));
            list.extend(new.iter().cloned());
        };
        let put = |charts: &mut BTreeMap<String, String>, look: &mut BTreeMap<String, PopupLook>, hidden: &mut Vec<String>| {
            charts.retain(|g, _| !graphs.contains(&g.as_str()));
            charts.extend(m.charts.iter().cloned());
            match &m.look {
                Some(l) => look.insert(kind.key().to_string(), l.clone()),
                None => look.remove(kind.key()),
            };
            swap(hidden, &m.hidden);
        };
        match machine {
            None => {
                set_or_clear(&mut self.colors, kind.key(), m.color.as_deref());
                match kind {
                    Kind::Battery => self.battery_view = m.battery_view.clone(),
                    Kind::Cpu => {
                        self.split_pe_cores = m.split_pe;
                        self.group_pe_cores = m.group_pe;
                    }
                    _ => {}
                }
                put(&mut self.charts, &mut self.popup_look, &mut self.popup_hidden);
                swap(&mut self.popup_rows, &m.rows);
                swap(&mut self.popup_order, &m.order);
            }
            Some(k) => {
                self.own_popup_prefs(k);
                let Some(rc) = self.remotes.get_mut(k) else { return };
                set_or_clear(&mut rc.colors, kind.key(), m.color.as_deref());
                match kind {
                    Kind::Battery => rc.battery_view = m.battery_view.clone(),
                    Kind::Cpu => {
                        rc.split_pe = m.split_pe;
                        rc.group_pe = m.group_pe;
                    }
                    _ => {}
                }
                if let (Some(c), Some(l), Some(h)) = (rc.charts.as_mut(), rc.popup_look.as_mut(), rc.popup_hidden.as_mut()) {
                    put(c, l, h);
                }
                swap(&mut rc.popup_rows, &m.rows);
                swap(&mut rc.popup_order, &m.order);
            }
        }
    }

    /// The other remote machines that follow the same preset as `key`.
    pub fn preset_mates(&self, key: &str) -> Vec<String> {
        let Some(p) = self.remotes.get(key).map(|r| r.preset.clone()).filter(|p| !p.is_empty()) else { return Vec::new() };
        self.remotes.iter().filter(|(k, r)| k.as_str() != key && r.preset == p).map(|(k, _)| k.clone()).collect()
    }

    /// The preset names in use, sorted.
    pub fn presets(&self) -> Vec<String> {
        let mut v: Vec<String> = self.remotes.values().map(|r| r.preset.clone()).filter(|p| !p.is_empty()).collect();
        v.sort();
        v.dedup();
        v
    }

    /// After a change on `key`: the machines of its preset get the same module settings.
    /// `feeds(machine, kind)` tells whether a machine can show a module at all.
    pub fn sync_preset(&mut self, key: &str, feeds: &dyn Fn(&str, Kind) -> bool) {
        let mates = self.preset_mates(key);
        if mates.is_empty() {
            return;
        }
        for kind in crate::widgets::MODULES {
            let Some(m) = self.module_settings(Some(key), *kind) else { continue };
            for mate in &mates {
                self.set_module_settings(Some(mate), &m, feeds(mate, *kind));
            }
        }
    }

    /// Process rows to sample: as many as the longest list shows.
    pub fn process_rows(&self) -> usize {
        self.popup_look.values().filter_map(|l| l.processes).chain([self.top_processes]).max().unwrap_or(8).clamp(1, 50) as usize
    }

    /// Write the config back (comments in the file are not preserved).
    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match toml::to_string_pretty(self) {
            Ok(s) => {
                let header = "# winstats configuration\n# widgets: cpu_bars, cpu_line, cpu_mini, gpu, gpu_line, npu, npu_line, mem,\n#          mem_line, disk, disk_chart, net, net_chart, battery\n\n";
                if let Err(e) = std::fs::write(&path, format!("{header}{s}")) {
                    crate::log!("config save failed: {e}");
                }
            }
            Err(e) => crate::log!("config serialize failed: {e}"),
        }
    }

    pub fn accent_color(&self) -> crate::canvas::Color {
        crate::widgets::named_color(&self.accent).unwrap_or(crate::widgets::BLUE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_servers() -> Config {
        let mut cfg = Config::default();
        for k in ["a", "b", "c"] {
            cfg.remotes.insert(k.into(), RemoteCfg { name: k.into(), enabled: true, ..Default::default() });
        }
        cfg.widgets = vec!["cpu_bars".into(), "mem".into(), "a/cpu_line".into(), "a/mem".into(), "b/cpu_line".into(), "c/net".into()];
        cfg
    }

    #[test]
    fn a_module_copies_from_machine_to_machine() {
        let mut cfg = two_servers();
        cfg.remotes.get_mut("a").unwrap().colors.insert("cpu".into(), "mono".into());
        cfg.remotes.get_mut("a").unwrap().popup_rows.push("cpu.idle".into());
        cfg.popup_hidden.push("mem.free".into());
        let m = cfg.module_settings(Some("a"), Kind::Cpu).unwrap();
        assert_eq!(m.widgets, vec!["cpu_line"]);
        cfg.set_module_settings(Some("b"), &m, true);
        let b = &cfg.remotes["b"];
        assert_eq!(b.colors.get("cpu").map(String::as_str), Some("mono"));
        assert_eq!(b.popup_rows, vec!["cpu.idle"]);
        // b now has popup settings of its own, taken from this PC's for the other modules
        assert_eq!(b.popup_hidden.as_deref(), Some(&["mem.free".to_string()][..]));
        assert!(cfg.widgets.contains(&"b/cpu_line".into()));
        // the memory widget of b was not touched: only the CPU was copied
        assert!(!cfg.widgets.contains(&"b/mem".into()));
        // to this PC: its own CPU widgets give way to a's
        cfg.set_module_settings(None, &m, true);
        assert!(cfg.widgets.contains(&"cpu_line".into()) && !cfg.widgets.contains(&"cpu_bars".into()));
        assert!(cfg.widgets.contains(&"mem".into()));
    }

    #[test]
    fn a_machine_that_cannot_show_a_module_gets_no_widgets_of_it() {
        let mut cfg = two_servers();
        cfg.widgets.push("a/gpu".into());
        let m = cfg.module_settings(Some("a"), Kind::Gpu).unwrap();
        cfg.set_module_settings(Some("b"), &m, false);
        assert!(!cfg.widgets.iter().any(|w| w == "b/gpu"));
    }

    #[test]
    fn a_preset_carries_a_change_to_its_machines() {
        let mut cfg = two_servers();
        cfg.remotes.get_mut("a").unwrap().preset = "Servers".into();
        cfg.remotes.get_mut("c").unwrap().preset = "Servers".into();
        assert_eq!(cfg.preset_mates("a"), vec!["c".to_string()]);
        assert_eq!(cfg.presets(), vec!["Servers".to_string()]);
        cfg.remotes.get_mut("a").unwrap().split_pe = false;
        cfg.sync_preset("a", &|_, _| true);
        let c = &cfg.remotes["c"];
        assert!(!c.split_pe);
        assert!(cfg.widgets.contains(&"c/cpu_line".into()) && cfg.widgets.contains(&"c/mem".into()));
        // c's network widget went with the module settings of a, which has none
        assert!(!cfg.widgets.contains(&"c/net".into()));
        // b follows no preset and stays as it was
        assert!(cfg.widgets.contains(&"b/cpu_line".into()) && cfg.remotes["b"].split_pe);
    }

    /// Thousands of random copies, links, unlinks and widget changes: the widget list keeps no
    /// duplicates or orphans, and the machines of a preset always match after a sync.
    #[test]
    fn random_copies_and_presets_keep_the_config_sound() {
        let mut cfg = two_servers();
        cfg.remotes.insert("d".into(), RemoteCfg { name: "d".into(), enabled: true, ..Default::default() });
        let machines: [Option<&str>; 5] = [None, Some("a"), Some("b"), Some("c"), Some("d")];
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let feeds = |m: &str, k: Kind| !(m == "d" && k == Kind::Gpu) && k != Kind::Npu;
        for step in 0..5000 {
            let kind = crate::widgets::MODULES[next(crate::widgets::MODULES.len())];
            match next(6) {
                0 => {
                    let (from, to) = (machines[next(5)], machines[next(5)]);
                    if let Some(m) = cfg.module_settings(from, kind) {
                        let f = to.map_or(true, |t| feeds(t, kind));
                        cfg.set_module_settings(to, &m, f);
                        // as the copy page does: the target's preset follows it
                        if let Some(t) = to {
                            cfg.sync_preset(t, &feeds);
                        }
                    }
                }
                1 => {
                    let k = ["a", "b", "c", "d"][next(4)];
                    let p = ["", "P1", "P2"][next(3)];
                    cfg.remotes.get_mut(k).unwrap().preset = p.into();
                    cfg.sync_preset(k, &feeds);
                }
                2 => {
                    let m = machines[next(5)];
                    let names: Vec<&str> = crate::widgets::CATALOG.iter().filter(|(k, ..)| *k == kind).map(|(_, n, _)| *n).collect();
                    let n = names[next(names.len())];
                    let full = m.map_or(n.to_string(), |k| format!("{k}/{n}"));
                    crate::widgets::toggle_widget(&mut cfg.widgets, &full);
                    if let Some(k) = m {
                        cfg.sync_preset(k, &feeds);
                    }
                }
                3 => {
                    let k = ["a", "b", "c", "d"][next(4)];
                    cfg.own_popup_prefs(k);
                    let rc = cfg.remotes.get_mut(k).unwrap();
                    rc.charts.as_mut().unwrap().insert("load".into(), ["columns", "ring", "split"][next(3)].into());
                    rc.popup_rows.push(format!("{}.idle", kind.key()));
                    rc.popup_rows.dedup();
                    cfg.sync_preset(k, &feeds);
                }
                4 => {
                    let k = ["a", "b", "c", "d"][next(4)];
                    let rc = cfg.remotes.get_mut(k).unwrap();
                    rc.split_pe = !rc.split_pe;
                    cfg.sync_preset(k, &feeds);
                }
                _ => {
                    let k = ["a", "b", "c", "d"][next(4)];
                    cfg.remotes.get_mut(k).unwrap().colors.insert(kind.key().into(), ["mono", "accent", "utilization"][next(3)].into());
                    cfg.sync_preset(k, &feeds);
                }
            }
            // no duplicates, no widget of a machine that is not there
            let mut seen = std::collections::HashSet::new();
            for w in &cfg.widgets {
                assert!(seen.insert(w.clone()), "step {step}: duplicate {w}");
                let (src, _) = crate::widgets::split_name(w);
                assert!(src.is_empty() || cfg.remotes.contains_key(src), "step {step}: orphan {w}");
            }
            let keys: Vec<String> = cfg.remotes.keys().cloned().collect();
            let before = cfg.widgets.clone();
            crate::widgets::normalize(&mut cfg.widgets, &keys);
            assert_eq!(before, cfg.widgets, "step {step}: normalize dropped widgets");
            // every preset: its machines agree on every module they can show
            for k in &keys {
                for mate in cfg.preset_mates(k) {
                    for kind in crate::widgets::MODULES.iter().filter(|kd| feeds(k, **kd) && feeds(&mate, **kd)) {
                        let (x, y) = (cfg.module_settings(Some(k), *kind).unwrap(), cfg.module_settings(Some(&mate), *kind).unwrap());
                        assert_eq!(x, y, "step {step}: {k} and {mate} differ in {kind:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_remote_machine_draws_like_this_pc_until_it_has_its_own() {
        let mut cfg = two_servers();
        cfg.charts.insert("load".into(), "columns".into());
        assert_eq!(cfg.popup_prefs_for(Some("a")).chart("load"), "columns");
        cfg.own_popup_prefs("a");
        cfg.remotes.get_mut("a").unwrap().charts.as_mut().unwrap().insert("load".into(), "ring".into());
        assert_eq!(cfg.popup_prefs_for(Some("a")).chart("load"), "ring");
        assert_eq!(cfg.popup_prefs_for(None).chart("load"), "columns");
        // the new fields stay out of the file while unset
        let text = toml::to_string(&cfg.remotes["b"]).unwrap();
        assert!(!text.contains("charts") && !text.contains("preset"));
    }

    #[test]
    fn old_configs_default_to_byte_rates() {
        let cfg: Config = toml::from_str("update_ms = 2000\nwidgets = [\"net\", \"disk\"]").unwrap();
        assert_eq!(cfg.net_unit, "bytes");
        assert!(!cfg.net_upload_first);
        assert_eq!(cfg.update_ms, 2000);
        assert_eq!(cfg.widgets, vec!["net", "disk"]);
    }

    #[test]
    fn network_units_survive_config_round_trip() {
        for unit in ["bytes", "bits"] {
            let cfg: Config = toml::from_str(&format!("net_unit = \"{unit}\"")).unwrap();
            let saved = toml::to_string_pretty(&cfg).unwrap();
            let loaded: Config = toml::from_str(&saved).unwrap();
            assert_eq!(loaded.net_unit, unit);
        }
    }

    #[test]
    fn network_speed_order_survives_config_round_trip() {
        for upload_first in [false, true] {
            let cfg: Config = toml::from_str(&format!("net_upload_first = {upload_first}")).unwrap();
            let loaded: Config = toml::from_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
            assert_eq!(loaded.net_upload_first, upload_first);
        }
    }

    #[test]
    fn old_configs_get_battery_defaults() {
        let cfg: Config = toml::from_str("update_ms = 2000").unwrap();
        assert!(cfg.animations);
        assert_eq!(cfg.battery_history_hours, 6);
    }

    #[test]
    fn old_configs_default_to_celsius() {
        let cfg: Config = toml::from_str("update_ms = 2000\nwidgets = [\"cpu\", \"gpu\"]").unwrap();
        assert_eq!(cfg.temp_unit, "celsius");
        assert_eq!(cfg.update_ms, 2000);
    }

    #[test]
    fn temperature_units_survive_config_round_trip() {
        for unit in ["celsius", "fahrenheit"] {
            let cfg: Config = toml::from_str(&format!("temp_unit = \"{unit}\"")).unwrap();
            let saved = toml::to_string_pretty(&cfg).unwrap();
            let loaded: Config = toml::from_str(&saved).unwrap();
            assert_eq!(loaded.temp_unit, unit);
        }
    }
}

/// One module of one machine: what `Config::module_settings` reads and
/// `Config::set_module_settings` writes, to copy a module from machine to machine.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleSettings {
    pub kind: Kind,
    /// widget names without the machine ("cpu_bars"), in strip order
    pub widgets: Vec<String>,
    pub color: Option<String>,
    pub battery_view: String,
    pub split_pe: bool,
    pub group_pe: bool,
    /// the module's popup graphs: graph -> kind
    pub charts: Vec<(String, String)>,
    pub look: Option<PopupLook>,
    /// popup rows of the module switched off, folded the other way, in order
    pub hidden: Vec<String>,
    pub rows: Vec<String>,
    pub order: Vec<String>,
}

fn set_or_clear(map: &mut BTreeMap<String, String>, key: &str, value: Option<&str>) {
    match value {
        Some(v) if v != "accent" => {
            map.insert(key.to_string(), v.to_string());
        }
        _ => {
            map.remove(key);
        }
    }
}
