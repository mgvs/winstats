pub mod amd;
pub mod battery;
pub mod controls;
pub mod cpu;
pub mod disks;
pub mod dns;
pub mod displays;
pub mod drives;
pub mod emi;
pub mod power;
pub mod powermodel;
pub mod powerflow;
pub mod gpu;
pub mod gpuperf;
pub mod gpustats;
pub mod intel;
pub mod mem;
pub mod net;
pub mod npu;
pub mod nvidia;
pub mod ping;
pub mod pdh;
pub mod processes;
pub mod quick;
pub mod sleepdrain;
pub mod smbios;
pub mod sysinfo;

use crate::util::{pcwstr, wide};
use std::collections::VecDeque;
use std::ops::{Deref, DerefMut};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

/// samples kept per history chart: a stretched chart on a vertical taskbar shows a few minutes
pub const HISTORY: usize = 360;

/// Everything the widgets and the popups read: current values, histories, hardware lists.
/// Filled by the local collector (`Metrics`) or by a remote agent's snapshots; the drawing code
/// does not know which.
#[derive(Default, Clone)]
pub struct MetricsData {
    pub mem: mem::Mem,
    pub cpu_cores: Vec<f32>,
    pub cpu_total: f32,
    pub cpu_system: f32,
    pub cpu_user: f32,
    pub cpu_name: String,
    /// EfficiencyClass per displayed core; all equal on non-hybrid CPUs
    pub cpu_classes: Vec<u8>,
    /// package (socket) index per displayed core
    pub cpu_packages: Vec<u8>,
    /// true for a displayed core that is an SMT / Hyper-Threading sibling of an earlier one
    pub cpu_smt: Vec<bool>,
    /// OS index of each displayed core (display order may group P-cores first)
    pub cpu_ids: Vec<u16>,
    pub cpu_sockets: usize,
    /// model name per socket (local only; drawn when there are several)
    pub cpu_socket_names: Vec<String>,
    pub cpu_history: VecDeque<f32>,
    /// (kernel, programs) share of the CPU along `cpu_history`
    pub cpu_split_history: VecDeque<(f32, f32)>,
    /// load history of every core, by its OS index (`cpu_ids`)
    pub core_histories: Vec<VecDeque<f32>>,
    /// samples taken so far (one per history push): a held popup chart counts what it skipped
    pub samples: u64,
    /// when the last sample came, and the usual time between samples (ms): how long ago a
    /// point of a history chart was
    pub last_sample: Option<std::time::Instant>,
    pub sample_ms: f32,
    /// a held popup chart's view only: how many samples it lags behind the live histories
    pub charts_behind: usize,
    pub mem_history: VecDeque<f32>,
    /// what the memory in use was made of, 0..1 of all of it: programs, kernel and drivers, the
    /// rest. Empty until something asked for it (`Metrics::want_mem_parts`) or the memory popup
    /// was open.
    pub mem_parts_history: VecDeque<[f32; 3]>,
    pub net_rx: f64,
    pub net_tx: f64,
    pub net_total_rx: u64,
    pub net_total_tx: u64,
    pub net_iface: String,
    pub net_ip: String,
    /// every hardware interface with its own rate (refreshed while the popup is open)
    pub net_ifaces: Vec<net::NetIface>,
    pub net_history: VecDeque<(f32, f32)>,
    /// host the latency probe targets; empty = no probe (remote machines)
    pub net_ping_host: String,
    /// ms, from the ICMP probe while the popup is open
    pub net_latency: Option<f32>,
    pub net_jitter: Option<f32>,
    /// the second ping target and its readings (empty = none)
    pub net_ping_host2: String,
    pub net_latency2: Option<f32>,
    pub net_jitter2: Option<f32>,
    /// DNS of the active interface (local, read while the network popup is open)
    pub dns: Option<dns::DnsState>,
    /// a DNS change is being applied (elevated command running)
    pub dns_busy: bool,
    /// the user's own servers for the Custom choice (from the config)
    pub dns_custom: String,
    /// DNS response times (ms, None = no answer), measured when the network popup opens
    pub dns_speed: Vec<(std::net::IpAddr, Option<f32>)>,
    /// that measurement is still going
    pub dns_speed_running: bool,
    /// DNS is intercepted on this network (an address without a server answered)
    pub dns_intercepted: Option<bool>,
    /// WinStats keeps the PC and screen awake
    pub keep_awake: bool,
    /// screen-off timeouts of the power plan, seconds (on AC, on battery)
    pub screen_off: Option<(u32, u32)>,
    /// standbys on battery, oldest first
    pub sleeps: Vec<sleepdrain::SleepEvent>,
    pub disk_read: f64,
    pub disk_write: f64,
    pub disk_history: VecDeque<(f32, f32)>,
    /// (read, write) of every physical disk, by its place in `disks`; filled only while the
    /// per-disk counters are read
    pub disk_histories: Vec<VecDeque<(f32, f32)>>,
    pub disk_free: u64,
    pub disk_total: u64,
    pub drives: Vec<drives::Drive>,
    pub gpu: Option<f32>,
    pub gpu_history: VecDeque<f32>,
    /// dedicated video memory in use of the shown adapter, 0..1 of its size, along `gpu_history`;
    /// empty where the adapter does not report it
    pub vram_history: VecDeque<f32>,
    pub gpu_name: String,
    pub gpu_adapters: Vec<gpu::AdapterInfo>,
    pub gpu_primary: Option<gpu::AdapterInfo>,
    /// temperature, clocks and power of the primary adapter (popup only), where reported
    pub gpu_perf: gpuperf::Perf,
    /// load of each kind of engine of the primary adapter, 0..1, in a fixed order; empty without
    /// the GPU Engine counters
    pub gpu_engines: Vec<(gpu::Engine, f32)>,
    /// their histories (starting over with another adapter)
    pub engine_histories: Vec<(gpu::Engine, VecDeque<f32>)>,
    /// load of the busiest NPU / compute accelerator, 0..1 (local only)
    pub npu: Option<f32>,
    pub npu_history: VecDeque<f32>,
    /// their memory in use along `npu_history`, 0..1 (see `npu::mem_fraction`)
    pub npu_mem_history: VecDeque<f32>,
    pub npus: Vec<npu::Accelerator>,
    /// load and memory per app on them (popup only)
    pub top_npu: Vec<processes::ProcInfo>,
    /// the machine has an NPU or a compute-only accelerator and the counters to watch it
    pub npu_available: bool,
    /// physical disks with model/bus/size; rates filled while the popup is open
    pub disks: Vec<disks::PhysicalDisk>,
    pub mem_modules: Vec<smbios::MemModule>,
    pub mem_summary: Option<String>,
    /// memory channels in use, from the module locators in SMBIOS
    pub mem_channels: Option<usize>,
    pub vram_used: u64,
    pub vram_budget: u64,
    pub vram_total: u64,
    pub battery: Option<battery::Battery>,
    pub battery_detail: Option<battery::BatteryDetail>,
    /// full battery / power telemetry from the power worker (local machine only)
    pub power_tel: Option<std::sync::Arc<power::Telemetry>>,
    /// battery level and power on a 30 s grid, oldest first (local machine only)
    pub power_history: std::sync::Arc<Vec<power::HistPoint>>,
    pub top_cpu: Vec<processes::ProcInfo>,
    pub top_mem: Vec<processes::ProcInfo>,
    pub top_io: Vec<processes::ProcInfo>,
    /// GPU load and memory per app (popup only; Windows 10 1709+ GPU counters)
    pub top_gpu: Vec<processes::ProcInfo>,
    pub top_n: usize,
    /// memory breakdown for the popup (details only)
    pub mem_processes: u64,
    pub mem_kernel_paged: u64,
    pub mem_kernel_nonpaged: u64,
    pub mem_cache: u64,
    /// false when the PDH "GPU Engine" counters do not exist (pre-Windows 10 or no driver support)
    pub gpu_available: bool,
    /// false on machines without a battery
    pub battery_available: bool,
    /// remote machine's name; empty for the local machine
    pub host: String,
    /// remote machine not reachable right now (its last values stay)
    pub offline: bool,
    /// CPU package temperature where the source has one
    pub cpu_temp: Option<f32>,
    /// current clock per displayed core, MHz; empty when unknown
    pub cpu_freq: Vec<u32>,
    /// 1, 5, 15 minute load averages (Unix agents)
    pub load_avg: Vec<f32>,
    /// machine fans an agent reads (Linux hwmon, Mac SMC); empty locally
    pub fans: Vec<Fan>,
    /// power rails / whole-machine power an agent reads (Jetson INA3221, Mac SMC); empty locally
    pub power: Vec<Power>,
    /// popup details; empty / None / 0 where unknown
    pub sys: SysDetails,
    /// a remote machine's system ("Ubuntu 24.04.3 LTS"), kernel, architecture and agent;
    /// empty for the local machine
    pub os: OsInfo,
}

#[derive(Default, Clone)]
pub struct OsInfo {
    pub release: String,
    pub kernel: String,
    pub arch: String,
    pub agent: String,
}

#[derive(Default, Clone)]
pub struct Power {
    pub id: String,
    /// W
    pub w: f32,
}

#[derive(Default, Clone)]
pub struct Fan {
    pub id: String,
    pub rpm: Option<u32>,
    /// PWM duty, 0..1
    pub duty: Option<f32>,
}

/// Extra popup rows, all local-only and read while a popup is open (the CPU facts once).
#[derive(Default, Clone)]
pub struct SysDetails {
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    pub uptime_secs: u64,
    pub ctx_switches: Option<f64>,
    pub interrupts: Option<f64>,
    pub dpc_time: Option<f32>,
    pub interrupt_time: Option<f32>,
    pub perf_limit: Option<f32>,
    pub cpu: sysinfo::CpuInfo,
    pub pagefile_used: u64,
    pub pagefile_total: u64,
    pub hw_reserved: u64,
}

impl MetricsData {
    /// Where to draw a divider in the core charts: before core i when its socket or its
    /// efficiency class differs from core i-1.
    pub fn cpu_breaks(&self) -> Vec<bool> {
        (0..self.cpu_cores.len())
            .map(|i| {
                i > 0
                    && (self.cpu_classes.get(i) != self.cpu_classes.get(i - 1)
                        || self.cpu_packages.get(i) != self.cpu_packages.get(i - 1))
            })
            .collect()
    }

    /// Average current clock in MHz over the displayed cores of `class` (None = all cores).
    pub fn cpu_clock(&self, class: Option<u8>) -> Option<u32> {
        let mut sum = 0u64;
        let mut n = 0u64;
        for (i, f) in self.cpu_freq.iter().enumerate() {
            if *f == 0 || class.map_or(false, |c| self.cpu_classes.get(i).cloned().unwrap_or(0) != c) {
                continue;
            }
            sum += *f as u64;
            n += 1;
        }
        if n > 0 {
            Some((sum / n) as u32)
        } else {
            None
        }
    }

    /// True when the CPU has cores of different efficiency classes (P/E).
    pub fn cpu_hybrid(&self) -> bool {
        self.cpu_classes.iter().any(|c| *c != self.cpu_classes[0])
    }

    /// (P-core count, E-core count, P load, E load). P = highest efficiency class.
    pub fn cpu_pe(&self) -> (usize, usize, f32, f32) {
        let top = self.cpu_classes.iter().cloned().max().unwrap_or(0);
        let mut p = (0usize, 0f32);
        let mut e = (0usize, 0f32);
        for (i, v) in self.cpu_cores.iter().enumerate() {
            if self.cpu_classes.get(i).cloned().unwrap_or(top) == top {
                p.0 += 1;
                p.1 += v;
            } else {
                e.0 += 1;
                e.1 += v;
            }
        }
        (p.0, e.0, if p.0 > 0 { p.1 / p.0 as f32 } else { 0.0 }, if e.0 > 0 { e.1 / e.0 as f32 } else { 0.0 })
    }
}

/// The local machine: Windows collectors plus the `MetricsData` they fill. Derefs to the data
/// so drawing code takes `&MetricsData` and callers pass `&Metrics` unchanged.
pub struct Metrics {
    pub data: MetricsData,
    cpu: cpu::Cpu,
    net: net::Net,
    pdh: Option<pdh::Pdh>,
    gpu_dev: gpu::Gpu,
    /// the adapters switched off (config `gpu_disabled`), for when the list changes
    gpu_disabled: Vec<String>,
    /// GPU load from D3DKMT statistics where the GPU Engine counters are missing (Windows 7)
    gpu_stats: Option<gpustats::GpuStatsWorker>,
    procs: processes::Processes,
    disk_letter: String,
    /// Display order: hardware index of each displayed core (P-cores first, then E-cores).
    /// Windows numbers cores in die order, which interleaves P and E clusters on Arrow Lake.
    cpu_order: Vec<usize>,
    /// read the per-disk counters every tick (sharing needs them), not only for the popup
    pub want_per_disk: bool,
    /// keep the memory composition history with the popup closed too (a graph shows it)
    pub want_mem_parts: bool,
    /// last read of the programs' memory for it
    mem_parts_at: Option<std::time::Instant>,
    /// the adapter `engine_histories` belongs to
    engines_of: Option<u64>,
    /// the local GPU popup is open: read the GPU sensors, processes and vendor libraries
    pub gpu_details: bool,
    /// the local NPU popup is open: list the processes on the accelerators
    pub npu_details: bool,
    /// the local battery popup is open: read the power settings and GPU power states
    pub control_details: bool,
    /// popup-only counters; opened the first time a popup shows details
    details: Option<pdh::Details>,
    /// the details query could not be opened: do not retry every tick
    details_failed: bool,
    /// last disk temperature read: disks are asked every few seconds only
    disk_temp_at: Option<std::time::Instant>,
    /// process lists refresh on their own, slower clock (config `proc_update_ms`) so the rows
    /// stay readable while the charts move fast
    pub proc_interval_ms: u32,
    proc_at: Option<std::time::Instant>,
    /// the process lists were just refreshed: the GPU list follows on this tick
    procs_fresh: bool,
    /// battery / energy meter worker; None on machines without a battery
    pub power_mon: Option<power::PowerMonitor>,
    /// reads the battery popup's firmware and power settings off the UI thread
    controls: controls::ControlsWorker,
    /// load history of every adapter by LUID: switching adapters in the popup shows the chosen
    /// one's own past instead of continuing the previous one's line
    gpu_histories: std::collections::HashMap<u64, VecDeque<f32>>,
    /// the same for the dedicated video memory in use, 0..1
    vram_histories: std::collections::HashMap<u64, VecDeque<f32>>,
    /// the GPU process list by video memory instead of load
    gpu_by_vram: bool,
    /// the last per-process GPU load and memory by adapter: another adapter chosen in the popup
    /// gets its list at once
    gpu_procs: Option<(std::collections::HashMap<(u32, u64), f32>, std::collections::HashMap<(u32, u64), (u64, u64)>)>,
    /// which processes run a compute runtime that bypasses the GPU Engine counters
    hip: processes::HipCache,
}

impl Deref for Metrics {
    type Target = MetricsData;
    fn deref(&self) -> &MetricsData {
        &self.data
    }
}

impl DerefMut for Metrics {
    fn deref_mut(&mut self) -> &mut MetricsData {
        &mut self.data
    }
}

impl Metrics {
    pub fn new(disk_letter: &str, top_n: usize, net_disabled: &[String], disks_disabled: &[String]) -> Self {
        let cpu = cpu::Cpu::new();
        let cores = cpu.cores.len();
        let gpu_dev = gpu::Gpu::new(&[]);
        let pdh = pdh::Pdh::new();
        // WINSTATS_WIN7_GPU: take the Windows 7 path (no GPU Engine counters) for testing
        let pdh_gpu = pdh.as_ref().map(|p| p.gpu_available()).unwrap_or(false) && std::env::var_os("WINSTATS_WIN7_GPU").is_none();
        let gpu_stats = if pdh_gpu { None } else { gpustats::GpuStats::new(&gpu_dev.all_luids()).map(gpustats::GpuStatsWorker::start) };
        if gpu_stats.is_some() {
            crate::log!("GPU load from D3DKMT statistics");
        }
        let gpu_available = pdh_gpu || gpu_stats.is_some();
        // their load is in the same counters
        let npus = if pdh_gpu { npu::enumerate(&gpu_dev.all_luids()) } else { Vec::new() };
        for a in &npus {
            crate::log!("accelerator: {} ({:?}, {:04X}:{:04X})", a.name, a.kind, a.vendor_id, a.device_id);
        }
        let battery_available = battery::read().is_some();
        let cpu_order: Vec<usize> = (0..cores).collect();
        let mem_modules = smbios::memory_modules();
        let mem_summary = smbios::summary(&mem_modules);
        let mem_channels = smbios::channels(&mem_modules);
        let data = MetricsData {
            cpu_name: cpu.name.clone(),
            cpu_classes: cpu.classes.clone(),
            cpu_packages: cpu.packages.clone(),
            cpu_smt: cpu.smt.clone(),
            cpu_ids: (0..cores as u16).collect(),
            cpu_sockets: cpu.packages.iter().cloned().max().map(|m| m as usize + 1).unwrap_or(1),
            cpu_socket_names: cpu.socket_names.clone(),
            gpu_name: gpu_dev.name.clone(),
            gpu_adapters: gpu_dev.adapters.clone(),
            gpu_primary: gpu_dev.primary().cloned(),
            disks: disks::with_disabled(disks::enumerate(), disks_disabled),
            mem_modules,
            mem_summary,
            mem_channels,
            vram_total: gpu_dev.vram_total,
            top_n: top_n.max(1),
            sys: SysDetails { cpu: sysinfo::cpu_info(), ..Default::default() },
            gpu_available,
            npu_available: !npus.is_empty(),
            npus,
            battery_available,
            ..Default::default()
        };
        Self {
            data,
            cpu,
            net: net::Net::new(net_disabled),
            pdh,
            gpu_dev,
            gpu_disabled: Vec::new(),
            gpu_stats,
            procs: processes::Processes::new(cores, top_n),
            disk_letter: disk_letter.to_string(),
            cpu_order,
            want_per_disk: false,
            want_mem_parts: false,
            mem_parts_at: None,
            engines_of: None,
            gpu_details: false,
            npu_details: false,
            details: None,
            details_failed: false,
            disk_temp_at: None,
            proc_interval_ms: 2000,
            proc_at: None,
            procs_fresh: false,
            control_details: false,
            controls: controls::ControlsWorker::start(),
            // batteries and / or energy meters (CPU package power on desktops too)
            power_mon: (battery_available || emi::Meters::available()).then(|| power::PowerMonitor::start(1000)),
            gpu_histories: Default::default(),
            vram_histories: Default::default(),
            gpu_by_vram: false,
            gpu_procs: None,
            hip: Default::default(),
        }
    }

    /// Display order of cores: hardware order, or P-cores first then E-cores.
    pub fn set_group_pe(&mut self, group: bool) {
        let n = self.cpu.cores.len();
        self.cpu_order = (0..n).collect();
        if group {
            // socket first, then P-cores before E-cores within it
            let cpu = &self.cpu;
            self.cpu_order.sort_by_key(|&i| (cpu.packages.get(i).cloned().unwrap_or(0), std::cmp::Reverse(cpu.classes.get(i).cloned().unwrap_or(0)), i));
        }
        self.data.cpu_classes = self.cpu_order.iter().map(|&i| self.cpu.classes.get(i).cloned().unwrap_or(0)).collect();
        self.data.cpu_packages = self.cpu_order.iter().map(|&i| self.cpu.packages.get(i).cloned().unwrap_or(0)).collect();
        self.data.cpu_smt = self.cpu_order.iter().map(|&i| self.cpu.smt.get(i).cloned().unwrap_or(false)).collect();
        self.data.cpu_ids = self.cpu_order.iter().map(|&i| i as u16).collect();
        self.data.cpu_cores = self.cpu_order.iter().map(|&i| self.cpu.cores.get(i).cloned().unwrap_or(0.0)).collect();
    }

    pub fn set_net_disabled(&mut self, disabled: &[String]) {
        self.net.set_disabled(disabled);
        self.data.net_ifaces = self.net.ifaces.clone();
    }

    pub fn set_gpu_disabled(&mut self, disabled: &[String]) {
        self.gpu_disabled = disabled.to_vec();
        self.gpu_dev.set_disabled(disabled);
        self.show_gpus();
    }

    /// A graphics card came, went, or came back after a driver update: `moved` is what
    /// `Gpu::rescan` found.
    fn gpus_changed(&mut self, moved: Vec<(u64, u64)>) {
        for h in [&mut self.gpu_histories, &mut self.vram_histories] {
            for (old, new) in &moved {
                if let Some(past) = h.remove(old) {
                    h.insert(*new, past);
                }
            }
            h.retain(|l, _| self.gpu_dev.adapters.iter().any(|a| a.luid == *l));
        }
        if let Some(st) = &self.gpu_stats {
            st.set_adapters(self.gpu_dev.all_luids());
        }
        let names: Vec<&str> = self.gpu_dev.adapters.iter().map(|a| a.name.as_str()).collect();
        crate::log!("graphics adapters changed: {names:?}, shown: {}", self.gpu_dev.name);
        self.show_gpus();
    }

    /// Hand the adapters and the chosen one to the data.
    fn show_gpus(&mut self) {
        let d = &mut self.data;
        d.gpu_name = self.gpu_dev.name.clone();
        d.gpu_adapters = self.gpu_dev.adapters.clone();
        d.gpu_primary = self.gpu_dev.primary().cloned();
        d.gpu_perf = self.gpu_dev.primary().map(|a| a.perf).unwrap_or_default();
        if let (None, Some(p)) = (&self.gpu_stats, &self.pdh) {
            d.gpu_engines = self.gpu_dev.engines(&p.gpu_engines);
        }
        d.vram_total = self.gpu_dev.vram_total;
        d.vram_used = self.gpu_dev.vram_used;
        d.vram_budget = self.gpu_dev.vram_budget;
        if let Some(h) = d.gpu_primary.as_ref().and_then(|p| self.gpu_histories.get(&p.luid)) {
            d.gpu_history = h.clone();
        }
        d.vram_history = d.gpu_primary.as_ref().and_then(|p| self.vram_histories.get(&p.luid)).cloned().unwrap_or_default();
        // the process list follows the chosen adapter
        self.rebuild_gpu_procs();
    }

    pub fn set_disks_disabled(&mut self, disabled: &[String]) {
        self.data.disks = disks::with_disabled(std::mem::take(&mut self.data.disks), disabled);
    }

    pub fn set_top_n(&mut self, n: usize) {
        self.procs.top_n = n.max(1);
        self.data.top_n = self.procs.top_n;
    }

    /// Read the controls now, on this thread (on opening, and right after a setting changed).
    pub fn read_controls(&mut self) {
        let s = controls::read();
        self.controls.put(s.clone());
        self.apply_controls(s);
    }

    fn apply_controls(&mut self, s: controls::Snapshot) {
        self.gpu_dev.set_power_states(&s.gpu_states);
        self.data.screen_off = s.screen_off;
    }

    /// Called when the popup opens so the first per-process sample is not garbage.
    pub fn begin_details(&mut self) {
        self.procs.reset();
        self.procs.update();
        // the first sample has no rates yet: the next tick refreshes the lists at once
        self.proc_at = None;
        self.update_details();
    }

    /// SYS / USER filter of the process lists; the next tick rebuilds them.
    pub fn set_proc_filter(&mut self, system: bool, user: bool) {
        self.procs.show_system = system;
        self.procs.show_user = user;
        self.proc_at = None;
    }

    /// The GPU process list of the adapter the popup shows, from the last per-process readings.
    fn rebuild_gpu_procs(&mut self) {
        let Some((load, mem)) = &self.gpu_procs else { return };
        let filter = (self.procs.show_system, self.procs.show_user);
        let luid = self.gpu_dev.primary().map(|a| a.luid);
        self.data.top_gpu = processes::top_gpu(load, mem, &self.procs.names, filter, self.data.top_n, self.gpu_by_vram, luid);
    }

    /// Order of the GPU process list: by video memory or by load. The current list is re-sorted
    /// at once; the next sample picks its top by the new order.
    pub fn set_gpu_by_vram(&mut self, by_vram: bool) {
        self.gpu_by_vram = by_vram;
        processes::sort_gpu(&mut self.data.top_gpu, by_vram);
    }

    /// Rebuild the process lists now (after a filter change), without a new chart sample.
    pub fn refresh_processes(&mut self) {
        self.procs.update();
        self.proc_at = Some(std::time::Instant::now());
        let d = &mut self.data;
        d.top_cpu = self.procs.top_cpu.clone();
        d.top_mem = self.procs.top_mem.clone();
        d.top_io = self.procs.top_io.clone();
        // the GPU list follows on the next tick
        d.top_gpu.clear();
        self.procs_fresh = false;
        self.proc_at = None;
    }

    /// The interfaces changed (adapter plugged / unplugged, link up / down): re-sample now
    /// rather than on the next tick.
    pub fn refresh_net(&mut self) {
        self.net.update();
        self.net.update_details();
        let d = &mut self.data;
        d.net_iface = self.net.iface_name.clone();
        d.net_ip = self.net.iface_ip.clone();
        d.net_ifaces = self.net.ifaces.clone();
    }

    fn update_details(&mut self) {
        if self.details.is_none() && !self.details_failed {
            self.details = pdh::Details::new();
            self.details_failed = self.details.is_none();
        }
        let sample = self.details.as_mut().map(|x| x.update()).unwrap_or_default();
        let d = &mut self.data;
        d.sys.uptime_secs = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000;
        d.sys.ctx_switches = sample.ctx_switches;
        d.sys.interrupts = sample.interrupts;
        d.sys.dpc_time = sample.dpc_time;
        d.sys.interrupt_time = sample.interrupt_time;
        d.sys.perf_limit = sample.perf_limit;
        d.cpu_temp = sample.zone_temp;
        (d.sys.pagefile_used, d.sys.pagefile_total) = sysinfo::page_file();
        if d.sys.hw_reserved == 0 && d.mem.total > 0 {
            d.sys.hw_reserved = sysinfo::hardware_reserved(d.mem.total);
        }
        if self.disk_temp_at.map_or(true, |t| t.elapsed().as_secs() >= 10) {
            self.disk_temp_at = Some(std::time::Instant::now());
            for disk in d.disks.iter_mut() {
                disk.temp = disks::temperature(disk.index);
            }
        }
        for (index, busy, queue, ms, iops) in &sample.disks {
            if let Some(disk) = d.disks.iter_mut().find(|disk| disk.index == *index) {
                disk.active = Some(*busy);
                disk.queue = Some(*queue);
                disk.latency_ms = Some(*ms);
                disk.iops = Some(*iops);
            }
        }
        if self.gpu_details {
            if self.procs_fresh {
                let filter = (self.procs.show_system, self.procs.show_user);
                let load = match (self.gpu_stats.as_mut(), self.pdh.as_ref()) {
                    (Some(st), _) => Some(st.by_pid(self.procs.names.keys().cloned().collect())),
                    (None, Some(p)) => Some(p.gpu_by_pid()),
                    _ => None,
                };
                if let Some(mut load) = load {
                    processes::add_hidden_gpu_load(&mut load, &sample.gpu_proc_mem, &self.gpu_dev.hw_loads, &mut self.hip);
                    // the list of the adapter the popup shows; kept for another one chosen there
                    let luid = self.gpu_dev.primary().map(|a| a.luid);
                    d.top_gpu = processes::top_gpu(&load, &sample.gpu_proc_mem, &self.procs.names, filter, d.top_n, self.gpu_by_vram, luid);
                    self.gpu_procs = Some((load, sample.gpu_proc_mem.clone()));
                }
            }
            self.gpu_dev.set_adapter_mem(&sample.gpu_adapter_mem);
        }
        if self.npu_details && self.procs_fresh {
            if let Some(p) = self.pdh.as_ref() {
                let filter = (self.procs.show_system, self.procs.show_user);
                let npus = &d.npus;
                d.top_npu = processes::top_gpu_in(&p.gpu_by_pid(), &sample.gpu_proc_mem, &self.procs.names, filter, d.top_n, false, |l| npus.iter().any(|a| a.luid == l));
            }
        }
        self.net.update_details();
        d.net_iface = self.net.iface_name.clone();
        d.net_ip = self.net.iface_ip.clone();
        d.net_ifaces = self.net.ifaces.clone();
        if self.gpu_details {
            // DXGI usage wakes a sleeping Optimus GPU and takes hundreds of ms: only for the GPU
            // popup, and only where the adapter memory counters are missing
            if self.gpu_dev.primary().map_or(false, |a| a.dedicated_used.is_none()) {
                self.gpu_dev.update();
            }
            self.gpu_dev.update_perf();
        } else {
            self.gpu_dev.stop_perf();
        }
        d.gpu_perf = self.gpu_dev.primary().map(|a| a.perf).unwrap_or_default();
        d.gpu_adapters = self.gpu_dev.adapters.clone();
        d.vram_used = self.gpu_dev.vram_used;
        d.vram_budget = self.gpu_dev.vram_budget;
        d.drives = drives::list();
        d.battery_detail = battery::detail();
        if let Some(p) = self.pdh.as_ref() {
            for (index, r, w) in p.per_disk() {
                if let Some(disk) = d.disks.iter_mut().find(|disk| disk.index == index) {
                    disk.read_bps = r;
                    disk.write_bps = w;
                }
            }
        }
    }

    pub fn update(&mut self, details: bool) {
        if let Some(moved) = self.gpu_dev.rescan(&self.gpu_disabled) {
            self.gpus_changed(moved);
        }
        // screen timeouts and GPU power states: only while the battery popup shows them, read on
        // the controls thread; only the first tick after opening reads here
        self.controls.set_active(self.control_details, 1000);
        if self.control_details {
            match self.controls.snapshot() {
                Some(s) => self.apply_controls(s),
                None => self.read_controls(),
            }
        }
        let d = &mut self.data;
        self.cpu.update();
        d.cpu_cores = self.cpu_order.iter().map(|&i| self.cpu.cores.get(i).cloned().unwrap_or(0.0)).collect();
        d.cpu_total = self.cpu.total;
        d.cpu_system = self.cpu.system;
        d.cpu_user = self.cpu.user;
        push(&mut d.cpu_history, d.cpu_total);
        d.mark_sample();

        d.mem.update();
        push(&mut d.mem_history, d.mem.pct);

        self.net.update();
        d.net_rx = self.net.rx_bps;
        d.net_tx = self.net.tx_bps;
        d.net_total_rx = self.net.total_rx;
        d.net_total_tx = self.net.total_tx;
        d.net_ifaces = self.net.ifaces.clone();
        push(&mut d.net_history, (d.net_rx as f32, d.net_tx as f32));

        if let Some(st) = self.gpu_stats.as_ref() {
            if !details || !self.gpu_details {
                st.by_pid(Vec::new());
            }
            d.gpu = self.gpu_dev.set_loads(&st.loads());
            d.gpu_adapters = self.gpu_dev.adapters.clone();
        }
        if let Some(p) = self.pdh.as_mut() {
            p.update();
            self.gpu_dev.set_resident(&p.gpu_dedicated);
            if self.gpu_stats.is_none() {
                if d.npus.is_empty() {
                    d.gpu = self.gpu_dev.set_loads(&p.gpu_loads);
                } else {
                    // the accelerators are a module of their own, not a GPU
                    let mut loads = p.gpu_loads.clone();
                    loads.retain(|l, _| !d.npus.iter().any(|a| a.luid == *l));
                    d.gpu = self.gpu_dev.set_loads(&loads);
                }
                d.gpu_engines = self.gpu_dev.engines(&p.gpu_engines);
                d.gpu_adapters = self.gpu_dev.adapters.clone();
            }
            if !d.npus.is_empty() {
                // an accelerator nothing has run on yet has no engine instances: idle
                let sampled = !p.gpu_loads.is_empty();
                for a in d.npus.iter_mut() {
                    a.load = sampled.then(|| p.gpu_loads.get(&a.luid).copied().unwrap_or(0.0));
                    a.dedicated_used = p.gpu_dedicated.get(&a.luid).copied().or(a.dedicated_used);
                    a.shared_used = p.gpu_shared.get(&a.luid).copied().or(a.shared_used);
                }
                d.npu = d.npus.iter().filter_map(|a| a.load).reduce(f32::max);
            }
        }
        if self.control_details && !self.gpu_details {
            // battery popup: is each discrete GPU asleep? Its board power only while it is awake
            // and busy anyway: reading a sleeping (or idle) Optimus GPU wakes it or keeps it up
            let busy = gpu::discrete_indices(&self.gpu_dev.adapters, &d.cpu_name).into_iter().find(|&i| {
                let a = &self.gpu_dev.adapters[i];
                a.d_state == Some(0) && a.load.unwrap_or(0.0) > 0.03
            });
            match busy {
                Some(i) => self.gpu_dev.update_perf_for(i),
                None => self.gpu_dev.stop_perf(),
            }
            d.gpu_adapters = self.gpu_dev.adapters.clone();
        } else if !self.gpu_details {
            self.gpu_dev.stop_perf();
        }
        if let Some(p) = self.pdh.as_mut() {
            let mut raw = p.core_freqs();
            if raw.is_empty() {
                raw = sysinfo::current_clocks();
            }
            d.cpu_freq = if raw.len() >= self.cpu_order.len() { self.cpu_order.iter().map(|&i| raw.get(i).cloned().unwrap_or(0)).collect() } else { Vec::new() };
            if self.want_per_disk || d.disks.iter().any(|disk| !disk.enabled) {
                // some disks are switched off: sum the per-disk counters instead of _Total
                let (mut r, mut w) = (0.0, 0.0);
                for (index, dr, dw) in p.per_disk() {
                    if let Some(disk) = d.disks.iter_mut().find(|disk| disk.index == index) {
                        disk.read_bps = dr;
                        disk.write_bps = dw;
                        if disk.enabled {
                            r += dr;
                            w += dw;
                        }
                    }
                }
                d.disk_read = r;
                d.disk_write = w;
            } else {
                d.disk_read = p.disk_read_bps;
                d.disk_write = p.disk_write_bps;
            }
        }
        push(&mut d.disk_history, (d.disk_read as f32, d.disk_write as f32));
        // the shown adapter's line gets what the widget shows, every other adapter its own load
        let primary = self.gpu_dev.primary().map(|a| a.luid);
        for a in &self.gpu_dev.adapters {
            let v = if Some(a.luid) == primary { d.gpu } else { a.load };
            push(self.gpu_histories.entry(a.luid).or_default(), v.unwrap_or(0.0));
            // video memory in use, for the line over the load chart; an adapter that has never
            // reported it keeps no history (no line), one that skips a reading repeats the last
            let used = a.dedicated_used.filter(|_| a.dedicated > 0).map(|u| (u as f64 / a.dedicated as f64).clamp(0.0, 1.0) as f32);
            let h = self.vram_histories.entry(a.luid).or_default();
            if let Some(v) = used.or_else(|| h.back().copied()) {
                push(h, v);
            }
        }
        d.vram_history = primary.and_then(|l| self.vram_histories.get(&l)).cloned().unwrap_or_default();
        match primary.and_then(|l| self.gpu_histories.get(&l)) {
            Some(h) => d.gpu_history = h.clone(),
            None => push(&mut d.gpu_history, d.gpu.unwrap_or(0.0)),
        }
        if d.npu_available {
            push(&mut d.npu_history, d.npu.unwrap_or(0.0));
            if let Some(f) = npu::mem_fraction(&d.npus) {
                push(&mut d.npu_mem_history, f);
            }
        }

        let path = wide(&format!("{}\\", self.disk_letter.trim_end_matches('\\')));
        let mut free = 0u64;
        let mut total = 0u64;
        if unsafe { GetDiskFreeSpaceExW(pcwstr(&path), None, Some(&mut total), Some(&mut free)) }.is_ok() {
            d.disk_free = free;
            d.disk_total = total;
        }

        d.battery = battery::read();
        if let Some((t, h)) = self.power_mon.as_mut().and_then(|p| p.take()) {
            d.power_tel = Some(t);
            d.power_history = h;
        }
        if !details || !self.gpu_details {
            // the sensor thread reads only while the GPU popup is open
            self.gpu_dev.stop_perf();
        }

        if details {
            let due = self.proc_at.map_or(true, |t| t.elapsed().as_millis() as u64 + 50 >= self.proc_interval_ms as u64);
            self.procs_fresh = due;
            if due {
                self.proc_at = Some(std::time::Instant::now());
                self.procs.update();
                d.top_cpu = self.procs.top_cpu.clone();
                d.top_mem = self.procs.top_mem.clone();
                d.top_io = self.procs.top_io.clone();
                d.mem_processes = self.procs.mem_total;
            }
            d.read_performance_info();
            self.update_details();
        } else if self.want_mem_parts && self.mem_parts_at.map_or(true, |t| t.elapsed().as_secs() >= 5) {
            // the composition graph goes on with the popup closed: the programs' memory only
            // every few seconds, it takes a walk over all processes
            self.mem_parts_at = Some(std::time::Instant::now());
            self.procs.update();
            self.data.mem_processes = self.procs.mem_total;
            self.data.read_performance_info();
        }
        let luid = self.gpu_dev.primary().map(|a| a.luid);
        if luid != self.engines_of {
            self.engines_of = luid;
            self.data.engine_histories.clear();
        }
        let per_disk = details || self.want_per_disk;
        self.data.push_parts(per_disk);
    }
}

impl MetricsData {
    /// Process, thread and handle counts, the kernel pools and the file cache.
    fn read_performance_info(&mut self) {
        use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
        let mut pi = PERFORMANCE_INFORMATION { cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
        if unsafe { GetPerformanceInfo(&mut pi, pi.cb) }.is_ok() {
            self.sys.processes = pi.ProcessCount;
            self.sys.threads = pi.ThreadCount;
            self.sys.handles = pi.HandleCount;
            let page = pi.PageSize as u64;
            self.mem_kernel_paged = pi.KernelPaged as u64 * page;
            self.mem_kernel_nonpaged = pi.KernelNonpaged as u64 * page;
            self.mem_cache = pi.SystemCache as u64 * page;
        }
    }

    /// (programs, kernel and drivers, the rest) of the memory in use, bytes.
    pub fn mem_parts(&self) -> (u64, u64, u64) {
        let kernel = self.mem_kernel_paged + self.mem_kernel_nonpaged;
        let programs = self.mem_processes.min(self.mem.used);
        let kernel = kernel.min(self.mem.used - programs);
        (programs, kernel, self.mem.used - programs - kernel)
    }

    /// The histories behind the detailed graphs, once per sample: kernel / programs, every
    /// core, every GPU engine, the memory's parts and, with `per_disk`, every disk.
    pub fn push_parts(&mut self, per_disk: bool) {
        push(&mut self.cpu_split_history, (self.cpu_system, self.cpu_user));
        for (i, v) in self.cpu_cores.iter().enumerate() {
            let id = self.cpu_ids.get(i).map_or(i, |d| *d as usize);
            if id >= 1024 {
                continue;
            }
            if self.core_histories.len() <= id {
                self.core_histories.resize_with(id + 1, VecDeque::new);
            }
            push(&mut self.core_histories[id], *v);
        }
        for (engine, v) in &self.gpu_engines {
            match self.engine_histories.iter_mut().find(|(e, _)| e == engine) {
                Some((_, h)) => push(h, *v),
                None => self.engine_histories.push((*engine, VecDeque::from([*v]))),
            }
        }
        if self.mem_processes > 0 && self.mem.total > 0 {
            let (a, b, c) = self.mem_parts();
            let f = |v: u64| (v as f64 / self.mem.total as f64) as f32;
            push(&mut self.mem_parts_history, [f(a), f(b), f(c)]);
        }
        if per_disk {
            if self.disk_histories.len() != self.disks.len() {
                self.disk_histories = vec![VecDeque::new(); self.disks.len()];
            }
            for (h, d) in self.disk_histories.iter_mut().zip(&self.disks) {
                push(h, (d.read_bps as f32, d.write_bps as f32));
            }
        }
    }

    /// A sample went into the histories: count it and keep the time between samples (smoothed,
    /// so one late tick does not shift every timestamp).
    pub fn mark_sample(&mut self) {
        let now = std::time::Instant::now();
        if let Some(prev) = self.last_sample {
            let ms = now.duration_since(prev).as_secs_f32() * 1000.0;
            self.sample_ms = if self.sample_ms > 0.0 { self.sample_ms * 0.8 + ms * 0.2 } else { ms };
        }
        self.last_sample = Some(now);
        self.samples += 1;
    }

    /// How long ago sample `i` of an `n`-long history chart was taken, in seconds.
    pub fn sample_age(&self, n: usize, i: usize) -> f32 {
        let since = self.last_sample.map_or(0.0, |t| t.elapsed().as_secs_f32());
        let step = if self.sample_ms > 0.0 { self.sample_ms / 1000.0 } else { 1.0 };
        since + (n.saturating_sub(1 + i) + self.charts_behind) as f32 * step
    }
}

/// Append to a bounded history.
pub fn push<T>(q: &mut VecDeque<T>, v: T) {
    if q.len() >= HISTORY {
        q.pop_front();
    }
    q.push_back(v);
}

#[cfg(test)]
mod parts_tests {
    use super::*;

    #[test]
    fn detailed_histories_follow_the_cores_and_the_memory() {
        let mut d = MetricsData { cpu_cores: vec![0.1, 0.9], cpu_ids: vec![1, 0], cpu_system: 0.1, cpu_user: 0.4, ..Default::default() };
        d.mem.total = 100;
        d.mem.used = 60;
        d.mem_processes = 40;
        d.mem_kernel_paged = 30;
        d.push_parts(false);
        // by OS index, whatever the display order
        assert_eq!(d.core_histories[0].back(), Some(&0.9));
        assert_eq!(d.core_histories[1].back(), Some(&0.1));
        assert_eq!(d.cpu_split_history.back(), Some(&(0.1, 0.4)));
        // the parts never add up to more than the memory in use
        assert_eq!(d.mem_parts(), (40, 20, 0));
        assert!(d.disk_histories.is_empty());
        for _ in 0..HISTORY + 5 {
            d.push_parts(false);
        }
        assert_eq!(d.core_histories[0].len(), HISTORY);
    }
}

#[cfg(test)]
mod gpu_list_tests {
    /// `cargo test watch_adapters -- --ignored --nocapture`: plug a card in or out, or disable
    /// and enable it in Device Manager, within a minute (PROBE_SECS). Prints every change.
    #[test]
    #[ignore]
    fn watch_adapters() {
        let mut m = super::Metrics::new("C:", 5, &[], &[]);
        m.gpu_details = true;
        let secs: u32 = std::env::var("PROBE_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
        let mut last = String::new();
        for i in 0..secs {
            m.update(true);
            let list: Vec<String> = m.gpu_adapters.iter().map(|a| format!("{:#x} {} ({})", a.luid, a.name, a.driver)).collect();
            let now = format!("{list:?}, shown: {}, {:?} \u{b0}C, fans {:?}", m.gpu_name, m.gpu_perf.temp, m.gpu_perf.fans.as_slice());
            if now != last {
                println!("{i} s, history {}: {now}", m.gpu_history.len());
                last = now;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
}
