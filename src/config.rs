//! User configuration: %APPDATA%\winstats\config.toml

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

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
        let mut charts = self.charts.clone();
        if self.mem_breakdown_bar {
            // before the graphs could be chosen the breakdown had a switch of its own
            charts.entry("mem".into()).or_insert_with(|| "bar".into());
        }
        crate::popup::Prefs { hidden: self.popup_hidden.iter().cloned().collect(), charts, look: self.popup_look.clone(), top: self.top_processes as usize }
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
