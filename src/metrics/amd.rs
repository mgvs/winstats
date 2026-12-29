//! AMD extras from ADL (atiadlxx.dll, installed with every Radeon driver back to Windows 7):
//! temperature, hot spot, board power, fan, clocks and the PCIe link through the Overdrive 5 / 6 /
//! N calls, as LibreHardwareMonitor reads them. On Windows 7 (no D3DKMT perf data) this is the
//! only GPU sensor source. Every call is optional; a failing one only leaves its value empty.

use super::gpuperf::Perf;
use windows::Win32::Foundation::HMODULE;
use windows::core::PCSTR;

type Context = *mut core::ffi::c_void;

/// AdapterInfo (Windows layout)
#[repr(C)]
struct AdapterInfo {
    size: i32,
    adapter_index: i32,
    udid: [u8; 256],
    bus_number: i32,
    device_number: i32,
    function_number: i32,
    vendor_id: i32,
    adapter_name: [u8; 256],
    display_name: [u8; 256],
    present: i32,
    exist: i32,
    driver_path: [u8; 256],
    driver_path_ext: [u8; 256],
    pnp_string: [u8; 256],
    os_display_index: i32,
}

/// ADLPMActivity
#[repr(C)]
#[derive(Default)]
struct Activity {
    size: i32,
    engine_clock: i32,
    memory_clock: i32,
    vddc: i32,
    activity_percent: i32,
    current_performance_level: i32,
    current_bus_speed: i32,
    current_bus_lanes: i32,
    maximum_bus_lanes: i32,
    reserved: i32,
}

/// ADLTemperature
#[repr(C)]
#[derive(Default)]
struct Temperature {
    size: i32,
    temperature: i32,
}

/// ADLFanSpeedValue
#[repr(C)]
#[derive(Default)]
struct FanSpeed {
    size: i32,
    speed_type: i32,
    fan_speed: i32,
    flags: i32,
}

/// ADLODNPerformanceStatus (Overdrive N: Polaris and newer)
#[repr(C)]
#[derive(Default)]
struct OdnStatus {
    core_clock: i32,
    memory_clock: i32,
    dcef_clock: i32,
    gfx_clock: i32,
    uvd_clock: i32,
    vce_clock: i32,
    activity_percent: i32,
    core_level: i32,
    memory_level: i32,
    dcef_level: i32,
    gfx_level: i32,
    uvd_level: i32,
    vce_level: i32,
    bus_speed: i32,
    bus_lanes: i32,
    max_bus_lanes: i32,
    vddc: i32,
    vddci: i32,
}

/// ADLODNFanControl
#[repr(C)]
#[derive(Default)]
struct OdnFan {
    mode: i32,
    fan_control_mode: i32,
    speed_mode: i32,
    speed: i32,
    target_speed: i32,
    target_temperature: i32,
    min_performance_clock: i32,
    min_fan_limit: i32,
}

const FAN_PERCENT: i32 = 1;
const FAN_RPM: i32 = 2;
/// ADLODNTemperatureType
const ODN_EDGE: i32 = 1;
const ODN_HOTSPOT: i32 = 7;

type MallocCb = unsafe extern "system" fn(i32) -> *mut core::ffi::c_void;
type FnCreate = unsafe extern "C" fn(MallocCb, i32, *mut Context) -> i32;
type FnDestroy = unsafe extern "C" fn(Context) -> i32;
type FnCount = unsafe extern "C" fn(Context, *mut i32) -> i32;
type FnInfo = unsafe extern "C" fn(Context, *mut AdapterInfo, i32) -> i32;
type FnCaps = unsafe extern "C" fn(Context, i32, *mut i32, *mut i32, *mut i32) -> i32;
type FnTemp5 = unsafe extern "C" fn(Context, i32, i32, *mut Temperature) -> i32;
type FnActivity = unsafe extern "C" fn(Context, i32, *mut Activity) -> i32;
type FnFan5 = unsafe extern "C" fn(Context, i32, i32, *mut FanSpeed) -> i32;
type FnPower6 = unsafe extern "C" fn(Context, i32, i32, *mut i32) -> i32;
type FnTempN = unsafe extern "C" fn(Context, i32, i32, *mut i32) -> i32;
type FnStatusN = unsafe extern "C" fn(Context, i32, *mut OdnStatus) -> i32;
type FnFanN = unsafe extern "C" fn(Context, i32, *mut OdnFan) -> i32;
/// ADL2_OverdriveN_SystemClocks_Get / _MemoryClocks_Get: the DPM levels (ADLODNPerformanceLevels)
type FnLevelsN = unsafe extern "C" fn(Context, i32, *mut OdnLevels) -> i32;

/// ADLODNPerformanceLevels with room for 16 levels of (clock in 10 kHz, voltage, enabled)
#[repr(C)]
struct OdnLevels {
    size: i32,
    mode: i32,
    count: i32,
    levels: [[i32; 3]; 16],
}

impl OdnLevels {
    fn new() -> Self {
        Self { size: std::mem::size_of::<Self>() as i32, mode: 0, count: 16, levels: [[0; 3]; 16] }
    }

    /// The top enabled level, MHz: the stock boost clock.
    fn max_mhz(&self) -> Option<u32> {
        let n = (self.count.clamp(0, 16)) as usize;
        self.levels[..n].iter().filter(|l| l[2] != 0 && l[0] > 0 && l[0] < 5_000_000).map(|l| (l[0] / 100) as u32).max()
    }
}

/// ADLPMLogDataOutput: (supported, value) per ADLSensorType, the sensor log of the
/// Overdrive 8 cards (RDNA), which answer the older Overdrive calls with errors
#[repr(C)]
struct PmLog {
    size: i32,
    sensors: [[i32; 2]; 256],
}

impl PmLog {
    fn new() -> Box<Self> {
        Box::new(Self { size: std::mem::size_of::<Self>() as i32, sensors: [[0; 2]; 256] })
    }

    fn get(&self, sensor: usize) -> Option<i32> {
        self.sensors.get(sensor).filter(|s| s[0] != 0).map(|s| s[1])
    }
}

type FnPmLog = unsafe extern "C" fn(Context, i32, *mut PmLog) -> i32;

/// ADLSensorType indices
const PM_GFXCLK: usize = 1;
const PM_TEMP_EDGE: usize = 8;
const PM_TEMP_MEM: usize = 9;
const PM_FAN_RPM: usize = 14;
const PM_FAN_PCT: usize = 15;
const PM_ACTIVITY_GFX: usize = 19;
const PM_TEMP_HOTSPOT: usize = 27;
const PM_BUS_LANES: usize = 41;
/// W: the chip alone (older cards) and the whole board (RDNA 3 and newer)
const PM_ASIC_POWER: usize = 23;
const PM_BOARD_POWER: usize = 73;

/// ADL hands out memory through this callback; the few small blocks are never freed.
unsafe extern "system" fn adl_malloc(size: i32) -> *mut core::ffi::c_void {
    use windows::Win32::System::Memory::{GetProcessHeap, HEAP_ZERO_MEMORY, HeapAlloc};
    match GetProcessHeap() {
        Ok(h) => HeapAlloc(h, HEAP_ZERO_MEMORY, size.max(1) as usize),
        Err(_) => std::ptr::null_mut(),
    }
}

pub struct Amd {
    ctx: Context,
    destroy: Option<FnDestroy>,
    temp5: Option<FnTemp5>,
    activity: Option<FnActivity>,
    fan5: Option<FnFan5>,
    power6: Option<FnPower6>,
    temp_n: Option<FnTempN>,
    status_n: Option<FnStatusN>,
    fan_n: Option<FnFanN>,
    core_levels_n: Option<FnLevelsN>,
    mem_levels_n: Option<FnLevelsN>,
    pmlog: Option<FnPmLog>,
    /// (PCI bus, ADL adapter index, Overdrive version)
    gpus: Vec<(i32, i32, i32)>,
}

// The context is made with ADL_THREADING_LOCKED (the 1 passed to ADL2_Main_Control_Create):
// ADL serialises the calls itself, so the handle may move to another thread.
unsafe impl Send for Amd {}

impl Drop for Amd {
    fn drop(&mut self) {
        if let Some(f) = self.destroy {
            unsafe { f(self.ctx) };
        }
    }
}

unsafe fn sym<T: Copy>(lib: HMODULE, name: &[u8]) -> Option<T> {
    let f = windows::Win32::System::LibraryLoader::GetProcAddress(lib, PCSTR(name.as_ptr()))?;
    Some(std::mem::transmute_copy(&f))
}

impl Amd {
    pub fn new() -> Option<Self> {
        #[cfg(target_pointer_width = "64")]
        let Some(lib) = crate::util::load_system_dll(windows::core::w!("atiadlxx.dll")) else {
            crate::log!("adl: atiadlxx.dll not found");
            return None;
        };
        #[cfg(not(target_pointer_width = "64"))]
        let lib = crate::util::load_system_dll(windows::core::w!("atiadlxy.dll")).or_else(|| crate::util::load_system_dll(windows::core::w!("atiadlxx.dll")))?;
        unsafe {
            let create: FnCreate = sym(lib, b"ADL2_Main_Control_Create\0")?;
            let count: FnCount = sym(lib, b"ADL2_Adapter_NumberOfAdapters_Get\0")?;
            let info: FnInfo = sym(lib, b"ADL2_Adapter_AdapterInfo_Get\0")?;
            let caps: Option<FnCaps> = sym(lib, b"ADL2_Overdrive_Caps\0");
            let mut ctx: Context = std::ptr::null_mut();
            let rc = create(adl_malloc, 1, &mut ctx);
            if rc != 0 || ctx.is_null() {
                crate::log!("adl: ADL2_Main_Control_Create failed: {rc}");
                return None;
            }
            let mut n = 0i32;
            if count(ctx, &mut n) != 0 || n <= 0 || n > 256 {
                crate::log!("adl: no adapters ({n})");
                return None;
            }
            let mut list: Vec<AdapterInfo> = (0..n).map(|_| std::mem::zeroed()).collect();
            for a in list.iter_mut() {
                a.size = std::mem::size_of::<AdapterInfo>() as i32;
            }
            if info(ctx, list.as_mut_ptr(), n * std::mem::size_of::<AdapterInfo>() as i32) != 0 {
                return None;
            }
            // one entry per display output: keep the first present AMD one per PCI bus
            let mut gpus: Vec<(i32, i32, i32)> = Vec::new();
            for a in &list {
                // ADL reports the vendor as the decimal number 1002 (some versions as 0x1002)
                if (a.vendor_id != 1002 && a.vendor_id != 0x1002) || gpus.iter().any(|g| g.0 == a.bus_number) {
                    continue;
                }
                let mut version = 0;
                if let Some(caps) = caps {
                    let (mut supported, mut enabled) = (0, 0);
                    if caps(ctx, a.adapter_index, &mut supported, &mut enabled, &mut version) != 0 {
                        version = 0;
                    }
                }
                gpus.push((a.bus_number, a.adapter_index, version));
            }
            let vendors: Vec<i32> = list.iter().map(|a| a.vendor_id).collect();
            crate::log!("adl: {n} adapter entries (vendors {vendors:?}), GPUs (bus, index, overdrive): {gpus:?}");
            if gpus.is_empty() {
                return None;
            }
            Some(Self {
                ctx,
                destroy: sym(lib, b"ADL2_Main_Control_Destroy\0"),
                temp5: sym(lib, b"ADL2_Overdrive5_Temperature_Get\0"),
                activity: sym(lib, b"ADL2_Overdrive5_CurrentActivity_Get\0"),
                fan5: sym(lib, b"ADL2_Overdrive5_FanSpeed_Get\0"),
                power6: sym(lib, b"ADL2_Overdrive6_CurrentPower_Get\0"),
                temp_n: sym(lib, b"ADL2_OverdriveN_Temperature_Get\0"),
                status_n: sym(lib, b"ADL2_OverdriveN_PerformanceStatus_Get\0"),
                fan_n: sym(lib, b"ADL2_OverdriveN_FanControl_Get\0"),
                core_levels_n: sym(lib, b"ADL2_OverdriveN_SystemClocks_Get\0"),
                mem_levels_n: sym(lib, b"ADL2_OverdriveN_MemoryClocks_Get\0"),
                pmlog: sym(lib, b"ADL2_New_QueryPMLogData_Get\0"),
                gpus,
            })
        }
    }

    /// Graphics engine activity of the GPU on PCI `bus`, 0..1, from the Overdrive 8 sensor log.
    /// Work submitted straight to the hardware queues (ROCm/HIP compute) never passes the
    /// Windows scheduler, so the GPU Engine counters read 0 % while the card runs flat out.
    pub fn activity(&self, bus: u32) -> Option<f32> {
        let f = self.pmlog?;
        let &(_, idx, version) = self.gpus.iter().find(|g| g.0 == bus as i32)?;
        if version < 8 {
            return None;
        }
        let mut d = PmLog::new();
        if unsafe { f(self.ctx, idx, &mut *d) } != 0 {
            return None;
        }
        d.get(PM_ACTIVITY_GFX).filter(|v| (0..=100).contains(v)).map(|v| v as f32 / 100.0)
    }

    /// Raw answers of every call for the first GPU (`winstats --diag`).
    pub fn probe(&self) -> String {
        let Some(&(bus, idx, version)) = self.gpus.first() else { return "no GPU".into() };
        let ctx = self.ctx;
        let mut out = format!("bus {bus} index {idx} overdrive {version}\n");
        unsafe {
            if let Some(f) = self.temp5 {
                let mut t = Temperature { size: std::mem::size_of::<Temperature>() as i32, ..Default::default() };
                out += &format!("od5 temperature: rc {} value {}\n", f(ctx, idx, 0, &mut t), t.temperature);
            }
            if let Some(f) = self.activity {
                let mut a = Activity { size: std::mem::size_of::<Activity>() as i32, ..Default::default() };
                let rc = f(ctx, idx, &mut a);
                out += &format!(
                    "od5 activity: rc {rc} engine {} memory {} activity {}% bus {} lanes {}/{}\n",
                    a.engine_clock, a.memory_clock, a.activity_percent, a.current_bus_speed, a.current_bus_lanes, a.maximum_bus_lanes
                );
            }
            if let Some(f) = self.fan5 {
                for kind in [FAN_PERCENT, FAN_RPM] {
                    let mut s = FanSpeed { size: std::mem::size_of::<FanSpeed>() as i32, speed_type: kind, ..Default::default() };
                    out += &format!("od5 fan {kind}: rc {} value {}\n", f(ctx, idx, 0, &mut s), s.fan_speed);
                }
            }
            if let Some(f) = self.power6 {
                // 0 total, 1 PPT, 2 socket, 3 chip (ADLODNCurrentPowerType); value in 1/256 W
                for kind in 0..4 {
                    let mut v = 0;
                    let rc = f(ctx, idx, kind, &mut v);
                    out += &format!("od6 power {kind}: rc {rc} value {v} = {:.1} W\n", v as f32 / 256.0);
                }
            }
            if let Some(f) = self.temp_n {
                for kind in [ODN_EDGE, ODN_HOTSPOT] {
                    let mut v = 0;
                    out += &format!("odn temperature {kind}: rc {} value {}\n", f(ctx, idx, kind, &mut v), v);
                }
            }
            if let Some(f) = self.status_n {
                let mut s = OdnStatus::default();
                let rc = f(ctx, idx, &mut s);
                out += &format!("odn status: rc {rc} core {} memory {} activity {}% lanes {}/{}\n", s.core_clock, s.memory_clock, s.activity_percent, s.bus_lanes, s.max_bus_lanes);
            }
            if let Some(f) = self.fan_n {
                let mut s = OdnFan::default();
                out += &format!("odn fan: rc {} mode {} speed {}\n", f(ctx, idx, &mut s), s.speed_mode, s.speed);
            }
            if let Some(f) = self.pmlog {
                let mut d = PmLog::new();
                let t = std::time::Instant::now();
                let rc = f(ctx, idx, &mut *d);
                out += &format!("pmlog: rc {rc} in {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
                for (i, s) in d.sensors.iter().enumerate() {
                    if s[0] != 0 {
                        out += &format!(" {i}={}", s[1]);
                    }
                }
                out += "\n";
            }
            for (name, f) in [("core", self.core_levels_n), ("memory", self.mem_levels_n)] {
                if let Some(f) = f {
                    let mut l = OdnLevels::new();
                    let rc = f(ctx, idx, &mut l);
                    let n = l.count.clamp(0, 16) as usize;
                    out += &format!("odn {name} levels: rc {rc} count {} {:?} max {:?}\n", l.count, &l.levels[..n], l.max_mhz());
                }
            }
        }
        out
    }

    /// Add what ADL knows about the GPU on PCI `bus` (None: the only AMD GPU).
    pub fn fill(&self, bus: Option<u32>, p: &mut Perf) {
        let gpu = match bus {
            Some(b) => self.gpus.iter().find(|g| g.0 == b as i32),
            None if self.gpus.len() == 1 => self.gpus.first(),
            None => None,
        };
        let Some(&(_, idx, version)) = gpu else { return };
        let ctx = self.ctx;
        let celsius = |milli: i32| -> Option<f32> {
            let c = milli as f32 / 1000.0;
            // a missing sensor reads as thousands of degrees on some cards
            (c > 0.0 && c < 150.0).then_some(c)
        };
        unsafe {
            if p.temp.is_none() {
                if let Some(f) = self.temp5 {
                    let mut t = Temperature { size: std::mem::size_of::<Temperature>() as i32, ..Default::default() };
                    if f(ctx, idx, 0, &mut t) == 0 {
                        p.temp = celsius(t.temperature);
                    }
                }
            }
            if version >= 7 {
                if let Some(f) = self.temp_n {
                    let mut v = 0;
                    if p.temp.is_none() && f(ctx, idx, ODN_EDGE, &mut v) == 0 {
                        p.temp = celsius(v);
                    }
                    let mut v = 0;
                    if f(ctx, idx, ODN_HOTSPOT, &mut v) == 0 {
                        // Polaris has no junction sensor and repeats the edge reading there
                        p.hotspot = celsius(v).filter(|h| Some(*h) != p.temp).or(p.hotspot);
                    }
                }
                // clocks and link of the Overdrive N cards, which answer the Overdrive 5
                // activity call with nothing useful
                if let Some(f) = self.status_n {
                    let mut s = OdnStatus::default();
                    if f(ctx, idx, &mut s) == 0 {
                        // 10 kHz units
                        let mhz = |v: i32| (v > 0 && v < 5_000_000).then(|| (v / 100) as u32);
                        // the top of the clock tables is the maximum, beside the current one
                        let top = |f: Option<FnLevelsN>| -> Option<u32> {
                            let f = f?;
                            let mut l = OdnLevels::new();
                            (f(ctx, idx, &mut l) == 0).then(|| l.max_mhz()).flatten()
                        };
                        if p.core_mhz.is_none() {
                            p.core_mhz = mhz(s.core_clock);
                            p.core_max_mhz = top(self.core_levels_n);
                        }
                        if p.mem_mhz.is_none() {
                            p.mem_mhz = mhz(s.memory_clock);
                            p.mem_max_mhz = top(self.mem_levels_n);
                        }
                        if p.pcie_width.is_none() && (1..=32).contains(&s.bus_lanes) {
                            p.pcie_width = Some(s.bus_lanes as u32);
                            if (1..=32).contains(&s.max_bus_lanes) {
                                p.pcie_max_width = Some(s.max_bus_lanes as u32);
                            }
                        }
                    }
                }
                if let Some(f) = self.fan_n {
                    let mut s = OdnFan::default();
                    if f(ctx, idx, &mut s) == 0 {
                        match s.speed_mode {
                            FAN_PERCENT if (0..=100).contains(&s.speed) => p.fan_pct = Some(s.speed as u32),
                            FAN_RPM if s.speed >= 0 => p.set_fans([s.speed as u32], false),
                            _ => {}
                        }
                    }
                }
            }
            // Overdrive 8 (RDNA): the sensor log, where the older calls fail
            if let (true, Some(f)) = (version >= 8, self.pmlog) {
                let mut d = PmLog::new();
                if f(ctx, idx, &mut *d) == 0 {
                    let deg = |s: usize| d.get(s).filter(|v| (1..150).contains(v)).map(|v| v as f32);
                    p.temp = p.temp.or_else(|| deg(PM_TEMP_EDGE));
                    p.hotspot = deg(PM_TEMP_HOTSPOT).filter(|h| Some(*h) != p.temp).or(p.hotspot);
                    p.mem_temp = deg(PM_TEMP_MEM).or(p.mem_temp);
                    if p.core_mhz.is_none() {
                        p.core_mhz = d.get(PM_GFXCLK).filter(|v| (1..5000).contains(v)).map(|v| v as u32);
                    }
                    if let Some(v) = d.get(PM_FAN_PCT).filter(|v| (0..=100).contains(v)) {
                        p.fan_pct = Some(v as u32);
                    }
                    // the log says which sensors exist: its 0 is a stopped fan
                    p.set_fans(d.get(PM_FAN_RPM).filter(|v| *v >= 0).map(|v| v as u32), true);
                    if p.power_w.is_none() {
                        let w = |s: usize| d.get(s).filter(|v| (1..1500).contains(v)).map(|v| v as f32);
                        p.power_w = w(PM_BOARD_POWER).or_else(|| w(PM_ASIC_POWER));
                    }
                    if p.pcie_width.is_none() {
                        p.pcie_width = d.get(PM_BUS_LANES).filter(|v| (1..=32).contains(v)).map(|v| v as u32);
                    }
                }
            }
            if let Some(f) = self.activity {
                let mut a = Activity { size: std::mem::size_of::<Activity>() as i32, ..Default::default() };
                if f(ctx, idx, &mut a) == 0 {
                    // clocks in units of 10 kHz
                    let mhz = |v: i32| (v > 0 && v < 5_000_000).then(|| (v / 100) as u32);
                    if p.core_mhz.is_none() {
                        p.core_mhz = mhz(a.engine_clock);
                    }
                    if p.mem_mhz.is_none() {
                        p.mem_mhz = mhz(a.memory_clock);
                    }
                    // bus speed in MT/s per lane: 2500, 5000, 8000, 16000, 32000
                    let gen = match a.current_bus_speed {
                        2500 => Some(1),
                        5000 => Some(2),
                        8000 => Some(3),
                        16000 => Some(4),
                        32000 => Some(5),
                        _ => None,
                    };
                    if let (Some(g), true) = (gen, (1..=32).contains(&a.current_bus_lanes)) {
                        p.pcie_gen = Some(g);
                        p.pcie_width = Some(a.current_bus_lanes as u32);
                        if (1..=32).contains(&a.maximum_bus_lanes) {
                            p.pcie_max_width = Some(a.maximum_bus_lanes as u32);
                        }
                    }
                }
            }
            if let Some(f) = self.fan5 {
                for kind in [FAN_PERCENT, FAN_RPM] {
                    let mut s = FanSpeed { size: std::mem::size_of::<FanSpeed>() as i32, speed_type: kind, ..Default::default() };
                    if f(ctx, idx, 0, &mut s) == 0 {
                        match kind {
                            FAN_PERCENT if (0..=100).contains(&s.fan_speed) => p.fan_pct = Some(s.fan_speed as u32),
                            FAN_RPM if s.fan_speed >= 0 => p.set_fans([s.fan_speed as u32], false),
                            _ => {}
                        }
                    }
                }
            }
            if version >= 6 {
                if let Some(f) = self.power6 {
                    // total board power in 1/256 W
                    let mut v = 0;
                    if f(ctx, idx, 0, &mut v) == 0 && v > 0 {
                        let w = (v >> 8) as f32;
                        if w > 0.0 && w < 2000.0 {
                            p.power_w = Some(w);
                        }
                    }
                }
            }
        }
    }
}
