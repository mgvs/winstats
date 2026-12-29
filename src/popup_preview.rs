//! The popups outside their window: a made-up machine for what this one does not have, the live
//! preview of the settings window and the pictures of the graph kinds there.

use super::*;
use crate::metrics::{gpu, power, processes::ProcInfo};
use std::collections::HashSet;
use std::sync::Arc;

/// A gentle load curve with two peaks, `n` samples.
fn curve(n: usize, base: f32, peaks: &[(f32, f32, f32)], ripple: f32) -> VecDeque<f32> {
    (0..n)
        .map(|i| {
            let x = i as f32 / n as f32;
            let noise = ((i as f32 * 0.83).sin() + (i as f32 * 1.91).sin() * 0.6 + (i as f32 * 0.29).cos()) * ripple;
            let hills: f32 = peaks.iter().map(|(at, height, width)| height * (-((x - at) / width).powi(2)).exp()).sum();
            (base + hills + noise).clamp(0.0, 1.0)
        })
        .collect()
}

const GIB: u64 = 1 << 30;

fn proc(pid: u32, name: &str, cpu: f32, mem_mb: u64, io: f64, load: f32, vram_mb: u64) -> ProcInfo {
    ProcInfo { pid, name: name.into(), cpu, mem: mem_mb << 20, io, gpu: load, vram: vram_mb << 20, system: false }
}

/// A machine with one of everything, always the same.
pub fn sample() -> MetricsData {
    let n = 72;
    let mut m = MetricsData { samples: 1000, sample_ms: 1000.0, last_sample: Some(Instant::now()), top_n: 8, gpu_available: true, npu_available: true, battery_available: true, ..Default::default() };
    // processor: 6 P and 8 E cores
    m.cpu_name = "Intel(R) Core(TM) Ultra 5 235".into();
    m.cpu_history = curve(n, 0.24, &[(0.31, 0.45, 0.05), (0.71, 0.55, 0.06)], 0.02);
    m.cpu_total = 0.35;
    if let Some(v) = m.cpu_history.back_mut() {
        *v = 0.35;
    }
    m.cpu_split_history = m.cpu_history.iter().map(|v| (v * 0.24, v * 0.76)).collect();
    (m.cpu_system, m.cpu_user) = (0.08, 0.27);
    m.cpu_cores = vec![0.24, 0.20, 0.11, 0.24, 0.21, 0.41, 0.01, 0.17, 0.18, 0.20, 0.02, 0.09, 0.06, 0.21];
    m.cpu_classes = (0..14).map(|i| (i < 6) as u8).collect();
    m.cpu_packages = vec![0; 14];
    m.cpu_smt = vec![false; 14];
    m.cpu_ids = (0..14).collect();
    m.cpu_sockets = 1;
    m.cpu_freq = (0..14).map(|i| if i < 6 { 4600 } else { 3900 }).collect();
    m.core_histories = (0..14)
        .map(|i| {
            let mut h = curve(n, m.cpu_cores[i] * 0.7, &[(0.2 + i as f32 * 0.05, 0.6 - i as f32 * 0.03, 0.05), (0.75 - i as f32 * 0.02, 0.5, 0.04)], 0.03);
            *h.back_mut().unwrap() = m.cpu_cores[i];
            h
        })
        .collect();
    m.sys.processes = 209;
    m.sys.threads = 2991;
    m.sys.handles = 98_412;
    m.sys.uptime_secs = 3 * 86_400 + 4 * 3600;
    m.sys.ctx_switches = Some(24_180.0);
    m.sys.interrupts = Some(11_302.0);
    m.sys.cpu.cache = [1_200 << 10, 18 << 20, 24 << 20];
    m.sys.cpu.base_mhz = Some(3400);
    m.sys.cpu.max_mhz = Some(5000);
    m.sys.cpu.features = "AVX2 \u{00B7} AES \u{00B7} SHA".into();
    m.sys.cpu.virtualization = Some(true);
    // memory
    m.mem.total = 31 * GIB + GIB / 5;
    m.mem.used = 14 * GIB + GIB / 10;
    m.mem.pct = 0.45;
    m.mem.commit_used = 13 * GIB + GIB * 4 / 5;
    m.mem.commit_total = 33 * GIB + GIB / 2;
    m.mem_history = (0..n).map(|i| if i < 40 { 0.435 } else { 0.45 }).collect();
    m.mem_processes = 8 * GIB + GIB / 10;
    m.mem_kernel_paged = GIB;
    m.mem_kernel_nonpaged = GIB / 2;
    m.mem_cache = 5 * GIB + GIB * 4 / 5;
    m.mem_summary = Some("DDR5 6400 MT/s, 1 \u{00D7} 32.0 GB".into());
    m.mem_parts_history = (0..n).map(|i| [0.21 + i as f32 * 0.0007, 0.045, 0.135 + (i as f32 * 0.09).sin() * 0.01]).collect();
    m.sys.pagefile_used = 9 << 20;
    m.sys.pagefile_total = 2 * GIB + GIB / 2;
    m.sys.hw_reserved = 856 << 20;
    // graphics
    let mut card = gpu::AdapterInfo { name: "NVIDIA GeForce RTX 4070".into(), vendor_id: 0x10DE, device_id: 0x2786, dedicated: 12 * GIB, driver: "32.0.15.6094".into(), luid: 1, enabled: true, load: Some(0.56), dedicated_used: Some(5 * GIB + GIB * 2 / 5), shared_used: None, ..Default::default() };
    card.perf.temp = Some(61.0);
    card.perf.core_mhz = Some(2475);
    card.perf.mem_mhz = Some(10_501);
    card.perf.power_w = Some(142.0);
    card.perf.power_limit_w = Some(200.0);
    card.perf.fan_pct = Some(38);
    card.perf.hotspot = Some(72.0);
    m.gpu_name = card.name.clone();
    m.gpu_perf = card.perf;
    m.gpu_primary = Some(card.clone());
    m.gpu_adapters = vec![card];
    m.gpu = Some(0.56);
    m.gpu_history = curve(n, 0.5, &[(0.5, 0.2, 0.06), (0.9, 0.06, 0.05)], 0.03);
    m.vram_history = (0..n).map(|i| if i < 27 { 0.36 } else { 0.45 }).collect();
    let engines = [(gpu::Engine::Graphics, 0.56), (gpu::Engine::Compute, 0.07), (gpu::Engine::Copy, 0.03), (gpu::Engine::Decode, 0.19), (gpu::Engine::Encode, 0.35)];
    m.gpu_engines = engines.to_vec();
    m.engine_histories = engines.iter().enumerate().map(|(i, (e, v))| (*e, curve(n, *v, &[(0.3 + i as f32 * 0.12, 0.2, 0.03)], 0.02))).collect();
    // NPU
    m.npus = vec![crate::metrics::npu::Accelerator { name: "Intel(R) AI Boost".into(), kind: Default::default(), vendor_id: 0x8086, device_id: 0x7D1D, luid: 9, driver: "32.0.100.3104".into(), dedicated: 0, shared: 47 * GIB + GIB / 5, load: Some(0.41), dedicated_used: None, shared_used: Some(GIB + GIB / 10) }];
    m.npu = Some(0.41);
    m.npu_history = (0..n).map(|i| if (24..38).contains(&i) { 0.63 + (i as f32).sin() * 0.03 } else if i > 54 { 0.42 + (i as f32).cos() * 0.02 } else { 0.02 }).collect();
    m.npu_mem_history = (0..n).map(|i| if i < 24 { 0.004 } else { 0.023 }).collect();
    // network
    m.net_iface = "Ethernet".into();
    m.net_ip = "192.168.1.30/24".into();
    m.net_history = curve(n, 0.02, &[(0.25, 0.85, 0.035), (0.68, 0.42, 0.09)], 0.004).iter().zip(curve(n, 0.02, &[(0.28, 0.12, 0.05), (0.81, 0.32, 0.03)], 0.004)).map(|(a, b)| (a * 30e6, b * 30e6)).collect();
    (m.net_rx, m.net_tx) = (1.6e6, 0.9e6);
    (m.net_total_rx, m.net_total_tx) = (12 * GIB + GIB * 2 / 5, 3 * GIB + GIB * 4 / 5);
    m.net_ping_host = "1.1.1.1".into();
    (m.net_latency, m.net_jitter) = (Some(1.4), Some(0.2));
    m.dns = Some(crate::metrics::dns::DnsState { alias: "Ethernet".into(), servers: vec![std::net::Ipv4Addr::new(192, 168, 1, 1).into()], automatic: true });
    m.net_ifaces = vec![crate::metrics::net::NetIface { alias: "Ethernet".into(), description: "Intel(R) Ethernet I219-LM".into(), kind: "Ethernet", up: true, rx_bps: 1.6e6, tx_bps: 0.9e6, ip: "192.168.1.30/24".into(), mac: "A4:6B:B6:12:34:56".into(), speed: 1_000_000_000, enabled: true, ..Default::default() }];
    // disks
    let disk = |model: &str, bus: &'static str, size: u64, temp: f32, active: f32| crate::metrics::disks::PhysicalDisk { model: model.into(), bus, size, temp: Some(temp), read_bps: 4.2e6, write_bps: 7.8e6, active: Some(active), latency_ms: Some(0.4), iops: Some(150.0), ssd: Some(true), trim: Some(true), serial: "S7YCNJ0X".into(), firmware: "0B2QNXH7".into(), enabled: true, ..Default::default() };
    m.disks = vec![disk("Samsung SSD 9100 PRO 2TB", "NVMe", 2_000_398_934_016, 42.0, 0.11), disk("WDC WD40EFRX", "SATA", 4_000_787_030_016, 36.0, 0.03)];
    let (r, w) = (curve(n, 0.02, &[(0.2, 0.3, 0.03), (0.6, 0.8, 0.035)], 0.004), curve(n, 0.03, &[(0.25, 0.28, 0.06), (0.64, 0.4, 0.06)], 0.01));
    m.disk_history = r.iter().zip(&w).map(|(a, b)| (a * 95e6, b * 95e6)).collect();
    m.disk_histories = vec![m.disk_history.iter().map(|v| (v.0, v.1 * 0.3)).collect(), curve(n, 0.0, &[(0.7, 0.3, 0.03)], 0.002).iter().map(|v| (v * 60e6, v * 20e6)).collect()];
    (m.disk_read, m.disk_write) = (4.2e6, 7.8e6);
    let drive = |name: &str, label: &str, free: u64, total: u64| crate::metrics::drives::Drive { name: name.into(), label: label.into(), kind: "", fs: "NTFS".into(), readonly: false, free, total };
    m.drives = vec![drive("C:", "Windows", 293 * GIB, 1862 * GIB), drive("D:", "Data", 1126 * GIB, 3726 * GIB)];
    // processes
    let list = [
        proc(4, "rustrover64.exe", 0.184, 2867, 6.1e6, 0.38, 1434),
        proc(8, "firefox.exe", 0.072, 1229, 3.2e6, 0.14, 391),
        proc(12, "MsMpEng.exe", 0.021, 398, 1.9e6, 0.04, 239),
        proc(16, "dwm.exe", 0.013, 339, 0.4e6, 0.03, 210),
        proc(20, "explorer.exe", 0.006, 317, 0.2e6, 0.01, 97),
        proc(24, "claude.exe", 0.004, 280, 0.1e6, 0.01, 80),
        proc(28, "svchost.exe", 0.003, 190, 32e3, 0.0, 40),
        proc(32, "winstats.exe", 0.002, 12, 1e3, 0.0, 12),
    ];
    m.top_cpu = list.to_vec();
    m.top_mem = list.to_vec();
    m.top_io = list.to_vec();
    m.top_gpu = list.to_vec();
    m.top_npu = vec![proc(40, "python.exe", 0.0, 0, 0.0, 0.38, 1126), proc(44, "ms-teams.exe", 0.0, 0, 0.0, 0.03, 86)];
    sample_battery(&mut m);
    m
}

fn sample_battery(m: &mut MetricsData) {
    use crate::metrics::powerflow::Split;
    use power::{Cell, HistPoint, MeterChannel, MeterRole, Telemetry, HIST_STEP};
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let points = 6 * 3600 / HIST_STEP;
    let hist: Vec<HistPoint> = (0..points)
        .map(|i| {
            let x = i as f32 / points as f32;
            let (level, watts) = match x {
                x if x < 0.31 => (0.62 - x * 1.26, -14.0 - (x * 30.0).sin() * 2.0),
                x if x < 0.86 => (0.23 + (x - 0.31) * 1.39, 26.0 - (x - 0.31) * 8.0),
                x => (0.995 - (x - 0.86) * 1.2, -14.2 - (x * 40.0).sin()),
            };
            let total = 14.2 + (x * 25.0).sin() * 1.5;
            HistPoint { at: now - (points - i) * HIST_STEP, level, watts, split: Split { total, parts: [3.1, 1.2, 1.6, 4.1, 1.4, total - 11.4] } }
        })
        .collect();
    let meter = |name: &str, watts: f32, role: MeterRole| MeterChannel { name: name.into(), watts, role };
    m.power_history = Arc::new(hist);
    m.battery = Some(crate::metrics::battery::Battery { level: 0.82, charging: false, on_ac: false, remaining_secs: Some(4 * 3600 + 180) });
    m.screen_off = Some((600, 300));
    m.sleeps = vec![crate::metrics::sleepdrain::SleepEvent { from: now - 40_000, to: now - 22_600, pct_from: 0.86, pct_to: 0.84, mwh_from: Some(60_200), mwh_to: Some(58_800) }];
    m.power_tel = Some(Arc::new(Telemetry {
        at_unix: now,
        level: Some(0.82),
        on_ac: Some(false),
        remaining_secs: Some(4 * 3600 + 180),
        cells: vec![Cell { capacity_mwh: Some(57_400), full_mwh: Some(70_000), design_mwh: Some(75_000), voltage_mv: Some(15_420), rate_mw: Some(-14_200), cycles: Some(148), ..Default::default() }],
        meters: vec![meter("RAPL_Package0_PKG", 5.9, MeterRole::CpuPackage), meter("RAPL_Package0_PP0", 3.1, MeterRole::Other), meter("RAPL_Package0_PP1", 1.2, MeterRole::Other)],
        learning: Some(crate::metrics::powermodel::Learning { n: 64, min_points: 20, min_per_state: 10, ready: true, panels: vec![("ABC1234#1".into(), 38, 26)], errors: vec![6.2, 4.8, 5.1, 3.0, 2.2, 2.6, 1.7, 1.2, 1.5, 1.4], rms: Some(1.4), checks: 21, ..Default::default() }),
        parts: Some(crate::metrics::powermodel::Parts { screens: 4.1, conversion: 1.4, base: 2.8 }),
        ..Default::default()
    }));
}

/// `m` where it has something to show for `kind`, else None: the sample stands in.
pub fn has_data(m: &MetricsData, kind: Kind) -> bool {
    match kind {
        Kind::Cpu => m.cpu_history.len() > 5,
        Kind::Mem => m.mem.total > 0 && m.mem_history.len() > 5,
        Kind::Gpu => m.gpu.is_some() && m.gpu_history.len() > 5,
        Kind::Npu => !m.npus.is_empty(),
        Kind::Net => !m.net_ifaces.is_empty(),
        Kind::Disk => !m.disks.is_empty(),
        Kind::Battery => m.power_tel.as_ref().map_or(false, |t| !t.cells.is_empty()),
    }
}

/// What drawing a popup outside its window needs to keep between frames.
/// A "More" line of a drawn popup: x, y, w, h and the fold it opens.
pub type More = (i32, i32, i32, i32, String);

#[derive(Default)]
pub struct Stage {
    icons: crate::procicon::IconCache,
    locks: Vec<Lock>,
    frozen: Option<Vec<ProcInfo>>,
}

impl Stage {
    /// Draw the popup of `kind` `w` px wide (its padding and background included) on `c`, as the
    /// settings have it. Returns the height, everything it could show and its "More" lines.
    #[allow(clippy::too_many_arguments)]
    pub fn popup(&mut self, c: &mut Canvas, t: &Theme, kind: Kind, m: &MetricsData, w: i32, prefs: &Prefs, flipped: &HashSet<String>, order: &[String], expanded: &HashSet<String>) -> (i32, Vec<Item>, Vec<More>) {
        let pad = t.s(PAD_DIP);
        let mut content = Canvas::new();
        let mut tall = t.s(1000.0);
        let (used, items, hits) = loop {
            content.resize(w - pad * 2, tall);
            content.clear();
            let mut ui = Ui::new(&mut content, t, w - pad * 2, &mut self.icons, &mut self.locks, &mut self.frozen, expanded, flipped, order, prefs);
            ui.gear = true;
            ui.time_from(m);
            draw_kind(&mut ui, kind, m);
            let (y, items, hits) = (ui.y, std::mem::take(&mut ui.items), std::mem::take(&mut ui.hits));
            if y > tall && tall < 20_000 {
                tall = y + t.s(16.0);
                continue;
            }
            break (y, items, hits);
        };
        let h = used + pad * 2;
        c.resize(w, h);
        c.clear();
        let r = t.s(RADIUS_DIP) as f32;
        let bg = t.style.popup_fill(t.light).map(|c| crate::canvas::mix_color(Color { a: 255, ..c.0 }, if t.light { Color::rgb(255, 255, 255) } else { Color::rgb(0x30, 0x34, 0x3A) }, 0.45)).unwrap_or(if t.light { Color::rgb(0xF6, 0xF8, 0xFB) } else { Color::rgb(0x2A, 0x2C, 0x30) });
        c.fill_round_rect(0, 0, w, h, r, bg);
        c.stroke_round_rect_r(0, 0, w, h, r, t.dim.alpha(0.35));
        c.blit_rect(&content, 0, 0, w - pad * 2, used, pad, pad);
        let more = hits
            .into_iter()
            .filter_map(|h| match h.action {
                Action::Expand(k) if k.starts_with("more:") => Some((h.x + pad, h.y + pad, h.w, h.h, k)),
                _ => None,
            })
            .collect();
        (h, items, more)
    }

    /// The picture of one kind of a graph: the real one, small, of the sample machine. The size
    /// is that of `c`.
    pub fn picture(&mut self, c: &mut Canvas, t: &Theme, group: &Group, id: &str, m: &MetricsData, prefs: &Prefs) {
        // drawn as the popup draws it 300 wide, scaled by its theme alone
        let mut small = t.clone();
        small.scale = c.w as f32 / 300.0;
        small.font_scale = 1.0;
        small.split_pe = true;
        let mut prefs = prefs.clone();
        prefs.charts.insert(group.key.into(), id.into());
        let (none, empty) = (HashSet::new(), HashSet::new());
        let w = c.w;
        let mut ui = Ui::new(c, &small, w, &mut self.icons, &mut self.locks, &mut self.frozen, &none, &empty, &[], &prefs);
        ui.kind = group.kind;
        ui.bare = true;
        ui.time_from(m);
        match group.key {
            "load" => ui.load_graph(m),
            "cores" => ui.cores_graph(m),
            "gpu" => ui.gpu_graph(m),
            "npu" => ui.npu_graph(m),
            "usage" => ui.usage_graph(m),
            "mem" => ui.mem_graph(m),
            "net" => ui.net_graph(m),
            "disk" => ui.disk_graph(m),
            _ => battery_view::picture(&mut ui, group.key, m),
        }
    }
}

#[cfg(test)]
pub use tests::theme as test_theme;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::ColorMode;

    pub fn theme(light: bool, scale: f32) -> Theme {
        let (text, dim) = if light { (Color::rgb(0x1B, 0x1B, 0x1B), Color::rgba(0x1B, 0x1B, 0x1B, 160)) } else { (Color::rgb(255, 255, 255), Color::rgba(255, 255, 255, 150)) };
        Theme {
            text, dim, accent: if light { Color::rgb(0x00, 0x5F, 0xB8) } else { Color::rgb(0x60, 0xCD, 0xFF) }, outline: None, light, scale, inner_h: 20, labels: true, font_scale: 1.0, split_pe: true, chart_w: 34.0, bar_w: 3.0,
            modes: [ColorMode::Accent; crate::widgets::MODULE_COUNT], label: None, net_rx: true, net_tx: true, net_bits: false, net_upload_first: false, temp_f: false, animate: true, battery_hours: 6, style: crate::style::Style::Windows, battery_view: Default::default(),
        }
    }

    const KINDS: [Kind; 7] = [Kind::Cpu, Kind::Gpu, Kind::Npu, Kind::Mem, Kind::Disk, Kind::Net, Kind::Battery];

    /// Every kind of every graph draws, in the popup and as a picture, and switched off it goes.
    #[test]
    fn every_graph_kind_draws() {
        let m = sample();
        let t = theme(true, 1.0);
        let mut stage = Stage::default();
        let none = HashSet::new();
        for g in GROUPS {
            let mut heights = Vec::new();
            for id in g.kinds.iter().map(|k| k.0).chain(["off"]) {
                let mut prefs = Prefs::default();
                prefs.charts.insert(g.key.into(), id.into());
                let mut c = Canvas::new();
                let (h, items, _) = stage.popup(&mut c, &t, g.kind, &m, 360, &prefs, &none, &[], &none);
                assert!(h > 100, "{} {id}", g.key);
                assert!(!items.is_empty(), "{} {id}: no rows", g.key);
                heights.push(h);
                let mut c = Canvas::new();
                c.resize(130, 66);
                c.clear();
                if id != "off" {
                    stage.picture(&mut c, &t, g, id, &m, &prefs);
                    assert!(c.used_height() > 30, "{} {id}: empty picture", g.key);
                }
            }
            assert!(heights.last().unwrap() < heights.iter().max().unwrap(), "{}: still there when off", g.key);
        }
    }

    /// Switched-off rows are gone, folded ones wait under "More", blocks obey the order.
    #[test]
    fn rows_follow_the_settings() {
        let m = sample();
        let t = theme(true, 1.0);
        let mut stage = Stage::default();
        let none = HashSet::new();
        let mut c = Canvas::new();
        let (full, items, _) = stage.popup(&mut c, &t, Kind::Cpu, &m, 360, &Prefs::default(), &none, &[], &none);
        assert!(items.iter().any(|i| i.key == "cpu.idle" && !i.on && !i.hidden));
        let mut prefs = Prefs::default();
        prefs.hidden.insert("cpu.system_user".into());
        let (less, items, _) = stage.popup(&mut c, &t, Kind::Cpu, &m, 360, &prefs, &none, &[], &none);
        assert!(less < full);
        // still listed, for the settings to switch it on again
        assert!(items.iter().any(|i| i.key == "cpu.system_user" && i.hidden));
        prefs.look.insert("cpu".into(), crate::config::PopupLook { processes: Some(0), ..Default::default() });
        let (no_list, ..) = stage.popup(&mut c, &t, Kind::Cpu, &m, 360, &prefs, &none, &[], &none);
        assert!(no_list < less - 100);
    }

    /// `cargo test popup_previews -- --ignored`: every popup and every graph kind to
    /// target/previews/new_*.bmp.
    #[test]
    #[ignore]
    fn popup_previews() {
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("previews");
        std::fs::create_dir_all(&out).unwrap();
        crate::i18n::set_language("ru");
        let m = sample();
        let mut stage = Stage::default();
        let none = HashSet::new();
        for light in [true, false] {
            let t = theme(light, 1.0);
            let bg = if light { Color::rgb(0xD5, 0xE2, 0xF3) } else { Color::rgb(0x14, 0x1A, 0x26) };
            let name = if light { "light" } else { "dark" };
            for kind in KINDS {
                for (open, w) in [(false, if kind == Kind::Battery { 830 } else { 360 }), (true, 360)] {
                    let expanded: HashSet<String> = if open { [format!("more:{}", kind.key()), "dns".into(), "model".into(), format!("disk:{}", m.disks[0].model)].into() } else { HashSet::new() };
                    let mut c = Canvas::new();
                    stage.popup(&mut c, &t, kind, &m, w, &Prefs::default(), &none, &[], &expanded);
                    c.save_bmp(&out.join(format!("new_{}_{}{name}.bmp", kind.key(), if open { "open_" } else { "" })), bg).unwrap();
                }
            }
            // all kinds of all graphs, as popups' tops and as pictures
            for g in GROUPS {
                let mut sheet = Canvas::new();
                sheet.resize(380 * g.kinds.len() as i32, 900);
                sheet.clear();
                for (i, (id, _)) in g.kinds.iter().enumerate() {
                    let mut prefs = Prefs::default();
                    prefs.charts.insert(g.key.into(), (*id).into());
                    if i == 2 {
                        prefs.look.insert(g.kind.key().into(), crate::config::PopupLook { palette: 1, fill: "flat".into(), ..Default::default() });
                    }
                    let mut c = Canvas::new();
                    let (h, ..) = stage.popup(&mut c, &t, g.kind, &m, 360, &prefs, &none, &[], &none);
                    sheet.blit_rect(&c, 0, 0, 360, h.min(780), 380 * i as i32, 0);
                    let mut c = Canvas::new();
                    c.resize(260, 122);
                    c.clear();
                    stage.picture(&mut c, &t, g, id, &m, &prefs);
                    sheet.blit_rect(&c, 0, 0, 260, 122, 380 * i as i32, 778);
                }
                sheet.save_bmp(&out.join(format!("graphs_{}_{name}.bmp", g.key)), bg).unwrap();
            }
        }
        crate::i18n::set_language("en");
    }
}
