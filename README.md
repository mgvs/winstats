# winstats

System resource widgets in the style of [exelban/stats](https://github.com/exelban/stats), embedded directly into the
Windows taskbar: the strip becomes a child of `Shell_TrayWnd` and is drawn with per-pixel alpha, so the taskbar
background (including a translucent one) is left untouched.

## Screenshots

The strip next to the system tray (per-core CPU bars with the P/E divider, CPU history, RAM, GPU, network and disk
rates):

![taskbar strip](docs/strip.png)

Click a widget for its popup (the Network one shows the tooltip that opens over a label that did not fit):

| CPU | Network | Memory |
|---|---|---|
| ![CPU popup](docs/popup-cpu.png) | ![Network popup](docs/popup-network.png) | ![Memory popup](docs/popup-memory.png) |

| Disk | GPU | CPU of a remote ARM node |
|---|---|---|
| ![Disk popup](docs/popup-disk.png) | ![GPU popup](docs/popup-gpu.png) | ![CPU popup of an ARM node](docs/popup-remote-cpu.png) |

The battery module is the work of [@harafuhub](https://github.com/harafuhub), thanks a lot
([#11](https://github.com/mgvs/winstats/pull/11))! Here it shows a remote MacBook through its agent, plugged in but
drawing on its battery for the moment: where the power goes, the pack's readings and the history (in Russian; on the
strip the battery widget in its compact layout):

<p align="center"><img src="docs/popup-battery-remote.png" alt="Battery popup of a remote MacBook" width="460"></p>

Right click for the settings menu. The interface comes in 29 languages (see Configuration); the menu in
English and Ukrainian, the popups in Greek and Ukrainian:

| Settings menu, the Settings submenu open | In Ukrainian, with the CPU submenu |
|---|---|
| ![context menu](docs/menu.png) | ![context menu in Ukrainian](docs/menu-uk.png) |

| CPU popup, Greek | Memory popup, Ukrainian |
|---|---|
| ![CPU popup in Greek](docs/popup-cpu-el.png) | ![Memory popup in Ukrainian](docs/popup-memory-uk.png) |

A few other ways to set it up (everything below is picked from the menu or written in the config):

Charts only, no labels, `chart_width = 64`:

![charts only](docs/strip-minimal.png)

Text widgets with the CPU bars grouped into P / E cores, `font_scale = 1.15`:

![text widgets](docs/strip-text.png)

Purple accent, CPU coloured by utilisation, RAM orange, GPU teal, network green, disk pink, `chart_width = 48`:

![custom colours](docs/strip-colours.png)

Monochrome: every module set to `mono`, everything in the text colour:

![monochrome](docs/strip-mono.png)

By utilisation: CPU, RAM and GPU set to `utilization`, green accent; values turn yellow, orange and red as load
rises (RAM at 67% is already yellow here):

![by utilisation](docs/strip-utilization.png)

Grouped by machine, `strip_layout = "grouped"`: one label per machine instead of one per chart, the metric name in the
top-left corner of each chart (*Metric names*) and a wider gap between machines. Settings > Layout switches it, and each
remote machine can keep its own layout:

![grouped by machine](docs/strip-grouped.png)

Framed, `strip_layout = "framed"`: grouped, with one outline around a machine's neighbouring charts and CPU bars and a
thin divider between them:

![framed](docs/strip-framed.png)

<p align="center"><img src="docs/menu-layout.png" alt="Settings > Layout submenu" width="424"></p>

Fewer, denser charts: *Load chart* (CPU submenu) draws CPU, RAM and GPU as lines in one chart, *I/O chart* (Network
submenu) does the same for download, upload and disk activity:

![overlay charts](docs/strip-overlay.png)

A taskbar docked at the left or right edge gets a column instead of a strip: the widgets go into rows as wide as the
taskbar, as many per row as fit, and any chart can be set to *Stretch chart* in its module menu to take what is
left of its row next to the fixed-width widgets. Popups open beside the taskbar. Mixed rows with the CPU and disk
charts stretched, every chart stretched, and the text widgets:

| Combined | Full length | Short |
|---|---|---|
| ![rows of widgets](docs/vertical-rows.png) | ![stretched charts](docs/vertical-charts.png) | ![text widgets](docs/vertical-compact.png) |

![popup beside a vertical taskbar](docs/vertical-popup.png)

## Download

Grab `winstats.exe` (x64), `winstats-x86.exe` (x86) or `winstats-arm64.exe` (ARM64) from the
[latest release](https://github.com/mgvs/winstats/releases/latest) and run it, or the matching
`winstats-<version>-amd64.zip`, `-x86.zip` or `-arm64.zip` with README and LICENSE. No installer, no runtime, a
single executable. The same page has `winstats-agent-<version>.zip` with the agent for the other machines you want to
watch; the [agent quickstart](docs/agent-quickstart.md) installs it there with one command.

Every release also has `SHA256SUMS.txt` with the SHA-256 of each file. To check a download, run
`sha256sum -c SHA256SUMS.txt --ignore-missing` next to it (Git Bash, Linux, macOS has `shasum -a 256 -c`), or compare
the file with `Get-FileHash winstats.exe` in PowerShell.

## Supported systems

| Windows | x64 | x86 | ARM64 | notes |
|---|---|---|---|---|
| 11 | yes | yes | yes | the strip is a child of the taskbar; the centred task list can run over it when many windows are open, see Limitations |
| 10 | yes | yes | yes | child of the taskbar; the task list is shrunk to make room |
| 8 / 8.1 | yes | yes | no | same as 10, no GPU load (the counters appeared in Windows 10) |
| 7 SP1 | yes | yes | no | the strip is an always-on-top window floating over the taskbar (Windows 7 cannot host a layered child); it hides itself while a full-screen Direct3D game or a presentation is in front; no GPU load, no VRAM |

A taskbar docked at the left or right edge is supported as well: the widgets are stacked in rows (see Screenshots).

The hosting mode is picked automatically (`mode = "auto"` in the config): floating on Windows 7, embedded elsewhere.
`mode = "floating"` forces the floating window on any version, which is also a way around the Windows 11 task-list
overlap.

The Windows binaries are built with Rust 1.77, the last toolchain that still runs on Windows 7.

## Build and run

```
cargo build --release                                              # x64
cargo build --release --target i686-pc-windows-msvc                # x86
cargo build --release --target aarch64-pc-windows-msvc             # ARM64

target\release\winstats.exe                                        # x64
target\i686-pc-windows-msvc\release\winstats.exe                   # x86
target\aarch64-pc-windows-msvc\release\winstats.exe                # ARM64
```

`rust-toolchain.toml` pins Rust 1.77 and all three targets; rustup fetches them on the first build.

The log goes to `%APPDATA%\winstats\winstats.log`.

Controls:

- Left click on a widget opens a details popup (like the popover in Stats):
  - CPU: history chart, load/system/user/idle, the current clock (per core class on hybrid CPUs, from the
    `Processor Information` counters like Task Manager), every core, top processes by CPU;
  - Memory: history chart, used/free/commit, DDR type, speed and channel count from SMBIOS, a pie chart of where the memory goes
    (process private sets, kernel pools, driver-locked/shared, available) with a legend that lights up under the
    mouse, file cache, top processes by memory;
  - GPU: history chart, VRAM used/budget, vendor/device id and driver version, every adapter when there are several;
  - Network: interface and IPv4, receive/transmit chart, totals since start, every physical adapter (Ethernet,
    Wi-Fi with the network it is joined to, mobile, Bluetooth) with its own rate and address; clicking an adapter
    takes it out of (or puts it back into) the widget and the chart, switched-off ones are drawn faded; at least one
    adapter always stays on;
  - Disk: read/write chart, every physical disk with model, bus and per-disk rates (clicking a disk takes it out
    of the widget and the chart, like the network adapters; one disk always stays on), top processes by I/O, every drive (fixed, USB, DVD)
    with its file system and free space; read-only media (DVD) show only their capacity; floppy drives are left
    alone so the popup never spins them up;
  - Battery: level, state, time left, power draw, capacity.
  Labels that do not fit are cut with an ellipsis; hovering one shows the full text.
  Widgets of remote machines (see Remote machines below) open the same popups for that machine.
  Clicking again, Esc or a click anywhere else closes the popup.
- Right click opens a Stats-style settings menu: a submenu per module (CPU, GPU, RAM, Disk, Network, Battery) with a
  checkable entry per widget type and a Colour submenu (Accent / By utilisation / Monochrome / palette: System accent,
  Blue, Green, Red, Orange, Yellow, Purple, Pink, Teal, Cyan, Indigo, White, Black), plus Settings with Labels, Metric
  names (CPU / NET / DSK inside the charts and the CPU bars), Layout (Classic / Grouped / Framed, *Label for this PC…*,
  Gap between machines; choosing Grouped or Framed switches Metric names on; greyed out on a vertical taskbar),
  Accent colour, Font size, Chart width (from Extra small up), Bar width (of the CPU core bars, the same for every
  machine), Top processes (5 / 10 / 15 / 20 rows in the popup lists), Position, Update interval, Theme, Language.
  Changes apply immediately and are written to the config; the menu stays open after a toggle, so several settings
  can be changed in one visit (a click outside or Esc closes it), and the palette entries show their colour in the
  check column. Below that: Start with Windows
  (autostart through `HKCU\...\CurrentVersion\Run`), Task Manager, Open config file, Reload config, About winstats
  (version, author, links to the repository and the license), Check for updates, Exit. The update check asks the
  GitHub API for the latest release (once, quietly, 20 s after start, and on demand from the menu); when a newer
  version exists the menu entry turns into "Update available: x.y.z" and opens the download page.
- Double click opens Task Manager.
- Reordering: drag a widget along the strip with the left button (a marker shows where it will land), or use
  Move left / Move right in a module's submenu to shift all of that module's widgets as a block. The order is the
  order of names in `widgets` in the config.

Widget types per module:

| module | widgets |
|---|---|
| CPU | `cpu_bars` (one bar per core), `cpu_line` (history), `cpu_mini` (percent), `load_chart` (CPU, RAM and GPU in one chart) |
| GPU | `gpu` (percent), `gpu_line` (history) |
| NPU | `npu` (percent), `npu_line` (history) |
| RAM | `mem` (percent), `mem_line` (history), `mem_text` (used on top, free below, like the Memory widget in Stats) |
| Disk | `disk` (read/write as numbers), `disk_chart` (chart) |
| Network | `net` (receive/transmit as numbers), `net_chart` (chart), `io_chart` (network and disk in one chart) |
| Battery | `battery` |

Modules the machine cannot feed are greyed out in the menu and left out of the widget list on first start: GPU when
the PDH "GPU Engine" counters do not exist, Battery on machines without one. The NPU module is there only on machines
with an NPU or a compute-only accelerator (an Intel AI Boost, AMD XDNA or Qualcomm Hexagon NPU, a data-centre card
such as an H100 switched to MCDM compute mode); an existing configuration gets its `npu` widget once, on the first
start on such a machine.

## Configuration

`%APPDATA%\winstats\config.toml` is created on first start:

```toml
position = "right"      # "right" = next to the system tray, "left" = left edge of the taskbar
offset = 0              # shift from that edge, in DIP
widgets = ["cpu_bars", "cpu_line", "mem", "gpu", "npu", "net", "disk", "battery"]
update_ms = 1000
labels = true           # vertical CPU / NET / DSK labels like in Stats
strip_layout = "classic" # classic | grouped | framed (label per chart / per machine / per machine, shared outline)
metric_names = false    # metric name (CPU, RAM, NET...) in the top-left corner of each chart and of the CPU bars
pc_label = ""           # this PC's label in grouped and framed (up to 4 characters), "" = from the computer name
group_gap = 12          # grouped and framed layouts: gap between machines in DIP (Small 8 / Medium 12 / Large 18)
stretched = []          # vertical taskbar: charts that fill the rest of their row ("cpu_line", "pi4/net_chart")
disk = "C:"
accent = "blue"         # palette name, "system" (Windows accent colour) or "#RRGGBB"
outline_light = ""      # box outlines and labels on a light taskbar: palette name or "#RRGGBB", "" = grey
outline_dark = ""       # the same on a dark taskbar
theme = "auto"          # auto | dark | light
font_scale = 1.0        # widget text size: 0.85 | 1.0 | 1.15 | 1.3
group_pe_cores = false  # show P-cores first, then E-cores
split_pe_cores = true   # divider between P and E cores
chart_width = 34        # width of chart widgets in DIP: 24 | 34 | 48 | 64 | 96 (Chart width in the menu)
bar_width = "small"     # one core bar in the CPU bar chart, the same for every machine: small | medium | large
mode = "auto"           # auto | embedded | floating (see Supported systems)
top_processes = 5       # rows in the popup process lists: 5 | 10 | 15 | 20
language = "auto"       # "auto" = Windows display language, or a code from the list below
net_disabled = []       # network adapters (by name, e.g. "Wi-Fi") left out of the widget and the chart
net_unit = "bytes"      # "bytes" = B/s (1024-based), "bits" = b/s (1000-based)
net_upload_first = false # true = upload on top, download below in network speed widgets
temp_unit = "celsius"   # "celsius" = °C, "fahrenheit" = °F
disks_disabled = []     # physical disks (by model) left out of the widget and the chart
discovery = false       # listen for winstats-agent beacons (Remote machines menu)
share = false           # serve this machine to other winstats on the network

[colors]                # colour per module: accent | utilization | mono | palette name | "#RRGGBB"
cpu = "utilization"
mem = "mono"
```

Network > Speed units selects bytes per second (the default) or bits per second. The same setting can be written
as `net_unit = "bits"` in the config. It applies to local and remote network widgets, popup download/upload and
interface rates, and chart scale labels: for example, 125,000 bytes/s displays as `1.0 Mb/s`. Disk rates and
transferred-byte totals keep their byte units. Unknown `net_unit` values fall back to bytes per second.

Temperature units selects Celsius (the default) or Fahrenheit for the CPU, GPU and disk temperatures in the
popups, local and remote machines alike; the same setting can be written as `temp_unit = "fahrenheit"` in the
config. Sensors and the remote protocol keep reporting Celsius and the conversion happens at display time.
Unknown `temp_unit` values fall back to Celsius.

Colour modes: `accent` draws charts in the accent colour and numbers in the plain text colour; `utilization` goes
green / yellow / orange / red with the value (darker shades on a light taskbar so they stay readable); `mono` draws
everything in the text colour; a palette name colours both charts and numbers. `utilization_colors = true` from older
configs is still understood as `cpu = "utilization"`.

On hybrid Intel CPUs (P/E cores) the CPU bar chart and the popup separate the groups: E-cores are drawn lighter and
split from the P-cores, and the popup has separate P-cores / E-cores load rows. On multi-socket machines the same
divider separates the sockets and the popup shows the socket count. Core classes and packages come from
`GetLogicalProcessorInformationEx` (first processor group, up to 64 logical CPUs). By default cores follow the Windows numbering (on Arrow Lake that interleaves,
e.g. 2 P, 8 E, 4 P, the same order Task Manager shows). "Group P / E cores" in the CPU submenu (`group_pe_cores = true`)
shows all P-cores first, then E-cores; "Show P / E splitter" (`split_pe_cores`) toggles the divider between the groups.

Languages: the menu and the popups are translated into Bulgarian, Chinese (Simplified and Traditional), Czech, Danish,
Dutch, English (US and UK), Estonian, French (France and Canada), German (Germany and Switzerland), Greek, Hungarian,
Italian, Japanese, Latvian, Lithuanian, Norwegian Bokmål, Polish, Portuguese, Romanian, Russian, Serbian, Spanish,
Swedish, Turkish and Ukrainian. The codes for `language` are the file names in `locales/`; every locale is embedded
in the executable, nothing ships beside it. Strings missing from a locale fall back to English.

Text is rendered by GDI with CLEARTYPE_QUALITY and the RGB coverage is averaged: Segoe UI's gasp table disables
grayscale antialiasing at small sizes, so with ANTIALIASED_QUALITY the small text came out jagged.

Data sources:

| widget | shows | source |
|---|---|---|
| `cpu_bars` | one bar per logical core | `NtQuerySystemInformation(SystemProcessorPerformanceInformation)` |
| `cpu_line` | total CPU load history | same |
| `mem` | used memory in % | `GlobalMemoryStatusEx` |
| `gpu` | GPU load as in Task Manager | PDH `\GPU Engine(*)\Utilization Percentage` |
| `npu` | load of the busiest NPU / compute accelerator | the same counters, for the compute-only adapters `D3DKMTEnumAdapters3` lists (DXGI and DXCore leave NPUs out) |
| `net` | receive/transmit rate over physical adapters | `GetIfTable2` |
| `disk` | read/write over all physical disks | PDH `\PhysicalDisk(_Total)` |
| `battery` | charge and state; hidden without a battery | `GetSystemPowerStatus` |

Popup data: processes through `NtQuerySystemInformation(SystemProcessInformation)`, GPU adapters, VRAM and driver
version through DXGI, memory modules from the SMBIOS table (`GetSystemFirmwareTable`), physical disk models through
`IOCTL_STORAGE_QUERY_PROPERTY` with per-disk PDH rates, the interface IP through `GetAdaptersAddresses`, drives through
`GetLogicalDrives` + `GetVolumeInformationW`, adapters through `GetIfTable2` with Wi-Fi names from `wlanapi`, battery through `CallNtPowerInformation(SystemBatteryState)`. The
changing ones are collected only while the popup is open.

## Remote machines

Other machines on the network can show up in the same strip: a Linux box, a Mac, another Windows PC. Each of them
runs `winstats-agent` (or, on Windows, winstats itself with sharing on); winstats on your desk finds them, connects,
and draws their widgets next to the local ones with their own colours and a label of their own.

![a Linux node next to the local widgets](docs/strip-remote.png)

The Remote machines menu, with one node connected:

![Remote machines menu](docs/menu-remote.png)

How it fits together:

- **Discovery.** Agents announce themselves with a small UDP beacon (multicast `239.255.77.77:47777`, plus a
  broadcast on each of their subnets) every 2 seconds. Nothing is listened for until you turn on *Remote machines >
  Discover agents on the network*; with discovery off winstats does not touch the network, except for machines it
  already knows.
- **Data.** For every machine you connect, winstats opens one TCP connection (port 47778) and receives a snapshot per
  second: CPU total and per core, memory, per-interface and per-disk rates, temperatures, load average, GPU and battery
  where the agent has them. Popups ask for the process list and the drives only while open.
- **Identity.** A machine is remembered by the id its agent generated on first start, not by its name or address, so
  a renamed or re-addressed box picks up its widgets, its place in the strip and its colours when it reappears.
  When a machine stops answering its widgets keep their last values, turn grey after 10 seconds and leave the strip
  after 2 minutes; the order is kept and they come back with the first new data. A machine that shuts down, reboots or
  stops its agent (0.3.1 or newer) says so and leaves the strip at once.

### Setting it up

1. Install the agent on the other machine: one copied command, see the
   [agent quickstart](docs/agent-quickstart.md) (or run `winstats-agent` by hand, see below).
2. Right click the strip, *Remote machines*, tick *Discover agents on the network*. The machines heard appear in the
   same submenu with their OS, architecture and current load; open one and choose *Connect*, then enter the agent's
   token (empty when it has none; *Token…* in the machine's submenu changes it later). A green dot marks the machines
   that are connected and answering.
3. The machine gets a submenu like a local module: CPU / RAM / Disk / Network, plus GPU and Battery when the agent
   reports them, with the widget types, a Colour submenu per module, Show P / E splitter and Group P / E cores when
   the machine has two kinds of cores, Labels, Layout (follow the global setting, Classic, Grouped or Framed; choosing
   Grouped or Framed switches Metric names on; greyed out on a vertical taskbar), Move left / right (the whole machine
   moves as a block), and Forget. It starts with a CPU history and a memory percentage.
4. Click a remote widget for its popup: the same layout as the local ones, with the machine's name in the title,
   the CPU temperature, the load average, the GPU's clock and sensors, the fans and the power draw when the agent
   reports them, and the process lists from that machine (the GPU one where the agent can tell, see below).

The vertical label next to a remote widget is the machine's `label` (up to four characters, by default three derived
from its name; change it with *Edit label…* in the machine's submenu or in the config). Toggling interfaces and disks in the popups works the same way and is stored per machine.

### The agent

**Quick install.** On the other machine, one command downloads the newest agent, starts it now and at every boot,
gives it a token and prints the address and token to enter in winstats; running it again updates the agent. Details,
options and uninstalling: [agent quickstart](docs/agent-quickstart.md).

```bash
curl -fsSL https://raw.githubusercontent.com/mgvs/winstats/main/install/agent.sh | bash    # Linux, macOS
```

```powershell
irm https://raw.githubusercontent.com/mgvs/winstats/main/install/agent.ps1 | iex           # Windows PowerShell
```

`winstats-agent` is one binary per platform; `winstats-agent-<version>.zip` in the
[latest release](https://github.com/mgvs/winstats/releases/latest) holds all of them: `winstats-agent-linux-x86_64`
and `-linux-aarch64` (static, any distribution), `-macos-x86_64` and `-macos-arm64`, `winstats-agent.app` (the same
for both Macs, as an app), and `winstats-agent-windows-x86_64.exe`, `-x86.exe` and `-arm64.exe`; take the one for the
machine and run it (the zip keeps the Unix ones executable). Every release is built by GitHub Actions (`.github/workflows/release.yml`). Other targets build from
source with `cargo build --release -p winstats-agent` (Rust 1.77 or newer). It needs no configuration:

```
winstats-agent                    # run in the foreground (beacons + data on port 47778)
winstats-agent --dump             # print what it would report and exit
winstats-agent discover           # list the agents it hears on the network
winstats-agent watch 10.0.0.5     # connect to an agent and print its frames
winstats-agent install-service    # start at boot; uninstall-service removes it
```

`install-service` writes a systemd unit on Linux (a system service when run with `sudo`, else a user service plus
`loginctl enable-linger`), a LaunchAgent on macOS and a Run key on Windows.

On a Mac, `winstats-agent.app` is the friendlier choice: put it in `/Applications` and run
`/Applications/winstats-agent.app/Contents/MacOS/winstats-agent install-service`; *Login Items* and the "background
item added" notice then show winstats agent with its icon rather than a bare executable. It has no window or Dock
icon, and opening it from the Finder starts the agent in the background. The app is not notarised, so macOS blocks a
downloaded copy on first launch: allow it in *System Settings > Privacy & Security > Open Anyway*, or clear the
download mark with `xattr -dr com.apple.quarantine /Applications/winstats-agent.app`. The config, `agent.toml`, lives in
`~/.config/winstats-agent/` (`%APPDATA%\winstats-agent\` on Windows) and holds the generated `id`, an optional
`name`, `port`, `interval_ms`, `token` and `multicast`. Options on the command line override it.

**What the agent reports.** CPU (with the kernel / user split), memory, network and disks everywhere. Beyond that it
looks in several places, so the same binary covers a desktop, a Jetson and a RISC-V board:

| | Temperatures | GPU (the one with the most video memory) | Fans | Power |
|---|---|---|---|---|
| Linux x86 | hwmon (coretemp, k10temp, nvme), thermal zones (`x86_pkg_temp`, `acpitz`) | NVIDIA through NVML (proprietary driver), AMD through amdgpu sysfs, Intel through DRM fdinfo with the clock from i915 / xe | hwmon (Super I/O, laptops); a card's own fan goes to its GPU | the card's, from NVML or hwmon |
| Linux ARM / RISC-V | hwmon and thermal zones | Jetson and Mali through devfreq (on a Jetson run as root, also the memory clock), Adreno through kgsl, others (panfrost, panthor, v3d, msm, etnaviv) through DRM fdinfo | pwm-fan with its tachometer | INA3221 / INA2xx rails (`VDD_IN`, `VDD_CPU_GPU_CV`, `VDD_SOC` on a Jetson) |
| macOS | SMC (Intel), the SoC's sensors (Apple silicon) | load and memory as Activity Monitor has them; on Apple silicon the clock and the GPU's power from IOReport, on Intel the temperature from SMC | SMC | the whole Mac from SMC; the CPU on Apple silicon where macOS lets the agent read it |

A Mac and a Linux laptop also report the battery; Apple silicon, the clock of each core cluster. Several GPUs are all listed in
the popup title, with readings for the one shown. The GPU process list comes from NVML and DRM fdinfo; Jetson, Mali
on the vendor driver and Macs do not tell which process uses the GPU.

The popups of a remote machine fill the same rows as for this PC where the system has the number:

- **CPU:** processes, threads, open files (as handles), uptime, caches, base / highest clock, instruction sets,
  virtualization, and a section with the operating system ("Ubuntu 24.04.3 LTS"), kernel, architecture and agent
  version. Context switches, interrupts and the time in interrupt (irq) and deferred (softirq) work come from Linux
  only.
- **Memory:** where it goes (processes, kernel, file cache), swap, the real commit charge (Linux), module type and
  speed (System Information on a Mac; SMBIOS on Linux, as root).
- **Disks:** model, bus, serial, firmware, SSD / TRIM, NVMe and `drivetemp` temperatures, activity, latency, IOPS and
  queue from `/proc/diskstats` (a Mac: IOPS and latency of the internal disk). A ZFS pool is one disk: its partitions
  as udev records them, the hardware of the first.
- **GPU:** PCI ids, driver (the L4T release on a Jetson), PCIe link of a card.
- **Network:** the adapter; on Linux the Wi-Fi network, standard and band through `iw` when it is installed.
- **Battery:** power, energy, design capacity and charge cycles (Mac, Linux laptops).

Load from DRM fdinfo needs the agent to run as root (`sudo winstats-agent install-service`): a user service does not
see other users' GPU clients. When an NVIDIA card sleeps as the agent starts (Optimus laptops), NVML is left alone,
so the agent does not keep the card awake; that card then has no GPU readings.

A Windows machine that runs winstats needs no agent: *Remote machines > Share this machine on the network* makes
winstats announce and serve itself (`share`, `share_name`, `share_port`, `share_token` in the config).

### Firewall and network notes

- Windows Firewall asks once when discovery or sharing starts; the auto-created rule is "block" if the prompt is
  dismissed, so allow `winstats.exe` in *Windows Defender Firewall > Allow an app* if nothing is found. The agent
  needs `47777/udp` (beacons, only when it discovers) and `47778/tcp` (data) open on its machine.
- Multicast and broadcast do not cross VLANs or VPNs. For such machines (another subnet, a VPN, a cloud VM) use
  *Remote machines > Add by address…*: type the host name or IP (with `:port` if it is not 47778), then the agent's
  token if it has one. The machine connects at once, and its name and id come with the agent's first answer.
  Discovery is not needed for it. Typing `address = "10.8.0.5:47778"` under `[remotes.<key>]` in the config does
  the same.
- The data link is not encrypted and the token travels in the clear, so do not open port 47778 to the internet.
  Reach a cloud machine through a VPN (WireGuard, Tailscale) or an SSH tunnel
  (`ssh -N -L 47779:127.0.0.1:47778 host` with `bind = "127.0.0.1"` on the agent, then add `127.0.0.1:47779`; a
  local port other than 47778 keeps it clear of *Share this machine*).
- A `token` on the agent must match `token` in the machine's `[remotes.<key>]` section (and `share_token` for a
  sharing winstats); it keeps casual neighbours out, it is not encryption.

Config of a remote machine:

```toml
discovery = true
share = false

[remotes.node1]                # the key is what widgets refer to: "node1/cpu_line"
id = "b1021d5675c00168affa11ca3bf541b2"
name = "node1-nv1"
address = "10.10.24.81:47778"  # learned from the beacon, or typed in
enabled = true
label = "N1"
layout = ""                    # "" = follow strip_layout, "classic", "grouped" or "framed" for this machine
token = ""
net_disabled = []
disks_disabled = []

[remotes.node1.colors]         # same modes as [colors]
cpu = "green"
```

## Limitations

- To move the strip to a different monitor, enable its Windows taskbar and choose it from the right-click **Display** menu. The strip falls back to the primary taskbar while the selected taskbar is unavailable. On Windows 11, the secondary taskbar clock is measured through Windows UI Automation when no native notification-area window is available. If the clock cannot be measured, right-aligned widgets use the left edge temporarily.
- Windows 11: the centred task list is XAML and cannot be shrunk, so with many open windows it runs over the strip.
  Workarounds: `position = "left"` (the area left of a centred list is usually free) or `mode = "floating"`.
- No temperatures or fan speeds: reading them needs a kernel driver, which winstats does not ship.

## Author and license

Oleksandr Zhabotynskyi <alexlp@mgvs.org>. MIT. The look follows [Stats](https://github.com/exelban/stats) (MIT);
no code from it is used.

Thanks to everyone who has contributed to winstats: see the
[contributors](https://github.com/mgvs/winstats/graphs/contributors).
