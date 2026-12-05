//! NPUs and compute-only accelerators: devices Windows schedules like a GPU (MCDM, the compute
//! driver model) that draw nothing, such as an Intel AI Boost NPU or a data-centre card switched
//! to compute mode (an H100 in MCDM). DXGI lists graphics adapters only, and DXCore keeps NPUs
//! from ordinary apps; the kernel's own adapter list has them when asked for compute-only ones,
//! which is where Task Manager finds them. Their load and memory come from the same GPU Engine /
//! GPU Adapter Memory counters as a GPU's, by LUID.
//!
//! The D3DKMT entry points are looked up at run time: D3DKMTEnumAdapters3 is missing before
//! Windows 10 2004, where there is simply no accelerator to show.

use windows::Win32::Foundation::LUID;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{s, w};

/// What the device says it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AccelKind {
    /// a neural processing unit
    #[default]
    Npu,
    /// a compute accelerator, or a GPU without graphics (MCDM)
    Compute,
}

#[derive(Clone, Debug, Default)]
pub struct Accelerator {
    pub name: String,
    pub kind: AccelKind,
    pub vendor_id: u32,
    pub device_id: u32,
    /// as in the "luid_0x..._0x..." part of the GPU Engine counter instances
    pub luid: u64,
    /// "32.0.100.5600"
    pub driver: String,
    /// memory of its own, bytes (0 for an NPU that works in system memory)
    pub dedicated: u64,
    /// system memory it may use, bytes
    pub shared: u64,
    /// busiest engine, 0..1; None until the counters have a sample
    pub load: Option<f32>,
    /// memory in use, bytes, from the adapter memory counters
    pub dedicated_used: Option<u64>,
    pub shared_used: Option<u64>,
}

impl Accelerator {
    pub fn vendor(&self) -> &'static str {
        match self.vendor_id {
            0x10DE => "NVIDIA",
            0x1002 | 0x1022 => "AMD",
            0x8086 => "Intel",
            0x5143 => "Qualcomm",
            _ => "",
        }
    }

    /// (memory in use, what it may use), bytes: its own memory where it has some, otherwise the
    /// system memory it shares (an NPU). None until the counters have it.
    pub fn memory(&self) -> Option<(u64, u64)> {
        if self.dedicated > 0 {
            Some((self.dedicated_used?, self.dedicated))
        } else {
            Some((self.shared_used?, self.shared))
        }
    }
}

/// Memory in use over what the accelerators may use together, 0..1 (see `Accelerator::memory`).
pub fn mem_fraction(list: &[Accelerator]) -> Option<f32> {
    let (used, total) = list.iter().filter_map(Accelerator::memory).fold((0u64, 0u64), |s, m| (s.0 + m.0, s.1 + m.1));
    (total > 0).then(|| (used as f64 / total as f64).clamp(0.0, 1.0) as f32)
}

// KMTQUERYADAPTERINFOTYPE
const KMTQAITYPE_GETSEGMENTSIZE: i32 = 3;
const KMTQAITYPE_ADAPTERTYPE: i32 = 15;
const KMTQAITYPE_PHYSICALADAPTERDEVICEIDS: i32 = 31;
const KMTQAITYPE_KMD_DRIVER_VERSION: i32 = 49;
const KMTQAITYPE_DRIVER_DESCRIPTION: i32 = 65;

// D3DKMT_ADAPTERTYPE bits
const TYPE_SOFTWARE: u32 = 1 << 2;
const TYPE_COMPUTE_ONLY: u32 = 1 << 11;

/// D3DKMT_ENUMADAPTERS3
#[repr(C)]
struct EnumAdapters3 {
    /// D3DKMT_ENUMADAPTERS_FILTER: bit 0 IncludeComputeOnly, bit 1 IncludeDisplayOnly
    filter: u64,
    count: u32,
    adapters: *mut AdapterInfo,
}

/// D3DKMT_ADAPTERINFO
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AdapterInfo {
    adapter: u32,
    luid: LUID,
    sources: u32,
    precise_present: i32,
}

#[repr(C)]
struct QueryAdapterInfo {
    adapter: u32,
    kind: i32,
    data: *mut core::ffi::c_void,
    size: u32,
}

/// D3DKMT_QUERY_DEVICE_IDS
#[repr(C)]
#[derive(Default)]
struct DeviceIds {
    physical_adapter: u32,
    vendor: u32,
    device: u32,
    sub_vendor: u32,
    sub_system: u32,
    revision: u32,
    bus_type: u32,
}

type EnumFn = unsafe extern "system" fn(*mut EnumAdapters3) -> i32;
type QueryFn = unsafe extern "system" fn(*const QueryAdapterInfo) -> i32;
type CloseFn = unsafe extern "system" fn(*const u32) -> i32;

struct Kmt {
    enumerate: EnumFn,
    query: QueryFn,
    close: CloseFn,
}

impl Kmt {
    fn load() -> Option<Self> {
        unsafe {
            let gdi = LoadLibraryW(w!("gdi32.dll")).ok()?;
            Some(Self {
                enumerate: std::mem::transmute(GetProcAddress(gdi, s!("D3DKMTEnumAdapters3"))?),
                query: std::mem::transmute(GetProcAddress(gdi, s!("D3DKMTQueryAdapterInfo"))?),
                close: std::mem::transmute(GetProcAddress(gdi, s!("D3DKMTCloseAdapter"))?),
            })
        }
    }

    fn query<T>(&self, adapter: u32, kind: i32, data: &mut T) -> bool {
        let q = QueryAdapterInfo { adapter, kind, data: data as *mut T as _, size: std::mem::size_of::<T>() as u32 };
        unsafe { (self.query)(&q) == 0 }
    }

    /// Every adapter the kernel has, compute-only ones included; the handles are the caller's
    /// to close.
    fn adapters(&self) -> Vec<AdapterInfo> {
        let mut buf = vec![AdapterInfo::default(); 64];
        let mut e = EnumAdapters3 { filter: 1, count: buf.len() as u32, adapters: buf.as_mut_ptr() };
        if unsafe { (self.enumerate)(&mut e) } != 0 {
            return Vec::new();
        }
        buf.truncate((e.count as usize).min(64));
        buf
    }

    /// "Intel(R) AI Boost"; empty when the driver does not say.
    fn description(&self, adapter: u32) -> String {
        let mut d = vec![0u16; 4096];
        let q = QueryAdapterInfo { adapter, kind: KMTQAITYPE_DRIVER_DESCRIPTION, data: d.as_mut_ptr() as _, size: (d.len() * 2) as u32 };
        if unsafe { (self.query)(&q) } != 0 {
            return String::new();
        }
        let end = d.iter().position(|&c| c == 0).unwrap_or(d.len());
        String::from_utf16_lossy(&d[..end]).trim().to_string()
    }

}

/// Every hardware NPU and compute-only accelerator that is not one of the graphics adapters
/// (`graphics`: their LUIDs from DXGI). Empty before Windows 10 2004.
pub fn enumerate(graphics: &[u64]) -> Vec<Accelerator> {
    let Some(k) = Kmt::load() else { return Vec::new() };
    let mut out: Vec<Accelerator> = Vec::new();
    for info in k.adapters() {
        let h = info.adapter;
        let luid = (info.luid.HighPart as u32 as u64) << 32 | info.luid.LowPart as u64;
        let mut ty = 0u32;
        let compute_only = k.query(h, KMTQAITYPE_ADAPTERTYPE, &mut ty) && ty & TYPE_COMPUTE_ONLY != 0 && ty & TYPE_SOFTWARE == 0;
        if compute_only && !graphics.contains(&luid) && !out.iter().any(|a| a.luid == luid) {
            let mut ids = DeviceIds::default();
            let _ = k.query(h, KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, &mut ids);
            // DedicatedVideoMemorySize, DedicatedSystemMemorySize, SharedSystemMemorySize
            let mut seg = [0u64; 3];
            let _ = k.query(h, KMTQAITYPE_GETSEGMENTSIZE, &mut seg);
            let mut ver = 0i64;
            let driver = if k.query(h, KMTQAITYPE_KMD_DRIVER_VERSION, &mut ver) && ver > 0 {
                let v = ver as u64;
                format!("{}.{}.{}.{}", v >> 48, (v >> 32) & 0xFFFF, (v >> 16) & 0xFFFF, v & 0xFFFF)
            } else {
                String::new()
            };
            let name = k.description(h);
            out.push(Accelerator {
                name: if name.is_empty() { "NPU".into() } else { name },
                // NPUs (Intel AI Boost, AMD XDNA, Qualcomm Hexagon) work in system memory; a
                // compute card has its own
                kind: if seg[0] == 0 { AccelKind::Npu } else { AccelKind::Compute },
                vendor_id: ids.vendor,
                device_id: ids.device,
                luid,
                driver,
                dedicated: seg[0],
                shared: seg[2],
                ..Default::default()
            });
        }
        unsafe {
            (k.close)(&h);
        }
    }
    // NPUs first, then by name, so the order does not depend on the driver's
    out.sort_by(|a, b| (a.kind != AccelKind::Npu, &a.name).cmp(&(b.kind != AccelKind::Npu, &b.name)));
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn memory_share_prefers_its_own_memory() {
        // an NPU in system memory, a compute card with memory of its own
        let npu = super::Accelerator { shared: 40 << 30, shared_used: Some(4 << 30), ..Default::default() };
        assert_eq!(super::mem_fraction(std::slice::from_ref(&npu)), Some(0.1));
        let mut card = super::Accelerator { dedicated: 80 << 30, shared: 40 << 30, shared_used: Some(1 << 30), ..Default::default() };
        // its own memory not read yet: no figure
        assert_eq!(card.memory(), None);
        card.dedicated_used = Some(20 << 30);
        assert_eq!(super::mem_fraction(std::slice::from_ref(&card)), Some(0.25));
        // together: 24 of 120 GB
        assert_eq!(super::mem_fraction(&[npu, card]), Some(0.2));
    }

    #[test]
    #[ignore]
    fn print_accelerators() {
        let g = super::super::gpu::Gpu::new(&[]);
        for a in &g.adapters {
            println!("graphics {:#x} {}", a.luid, a.name);
        }
        for a in super::enumerate(&g.all_luids()) {
            println!("{a:?}");
        }
        let k = super::Kmt::load().expect("d3dkmt");
        {
            let mut buf = vec![super::AdapterInfo::default(); 64];
            let mut e = super::EnumAdapters3 { filter: 1, count: 64, adapters: buf.as_mut_ptr() };
            let rc = unsafe { (k.enumerate)(&mut e) };
            println!("enum3 rc {rc:#x} count {} struct {} info {}", e.count, std::mem::size_of::<super::EnumAdapters3>(), std::mem::size_of::<super::AdapterInfo>());
        }
        for info in k.adapters() {
            let h = info.adapter;
            let mut ty = 0u32;
            let ok = k.query(h, super::KMTQAITYPE_ADAPTERTYPE, &mut ty);
            let mut ver = 0i64;
            let vok = k.query(h, super::KMTQAITYPE_KMD_DRIVER_VERSION, &mut ver);
            println!("luid {:#x}:{:#x} type ok {ok} {ty:#06x} '{}' kmd ver ok {vok} {:#x}", info.luid.HighPart, info.luid.LowPart, k.description(h), ver);
            unsafe {
                (k.close)(&h);
            }
        }
    }
}
