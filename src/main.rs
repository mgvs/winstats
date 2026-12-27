#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod config;
mod diag;
mod i18n;
mod input;
mod menu;
mod metrics;
mod about;
mod backdrop;
mod popup;
mod procicon;
mod remote;
mod share;
mod style;
mod taskbar;
mod update;
mod util;
mod textfield;
mod widgets;

use canvas::{BLACK, Canvas, Color, WHITE};
use config::Config;
use metrics::Metrics;
use std::borrow::Cow;
use std::cell::RefCell;
use about::About;
use popup::Popup;
use taskbar::Taskbar;
use util::{pcwstr, wide};
use windows::Win32::UI::Controls::{
    TOOLTIPS_CLASSW, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_NEWTOOLRECTW, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use i18n::{t, tf};
use widgets::{ColorMode, Kind, Theme, Widget};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
/// lives in the UI.Controls feature of the windows crate, which is not enabled
const WM_MOUSELEAVE: u32 = 0x02A3;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, GetMonitorInfoW, MonitorFromWindow, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

const TIMER_ID: usize = 1;
/// floating mode: re-assert the strip above the taskbar (Explorer raises the taskbar over other
/// topmost windows whenever it is activated, e.g. when the Start menu opens)
const TIMER_ZORDER: usize = 2;
/// floating mode: short burst of z-order checks (every 16 ms) right after a shell event, because
/// Explorer raises the taskbar a few milliseconds *after* the events it emits
const TIMER_ZBURST: usize = 3;
const ZBURST_TICKS: u32 = 14;
/// one-shot: quiet update check a while after start
const TIMER_UPDATE: usize = 4;
/// the "watch other computers too?" question, a little after the second start
const TIMER_AGENT_HINT: usize = 9;
/// how to install the agent on the other machines
const AGENT_DOCS_URL: &str = "https://github.com/mgvs/winstats/blob/main/docs/agent-quickstart.md";
const MENU_EXIT: usize = 1;
const MENU_CONFIG: usize = 2;
const MENU_RELOAD: usize = 3;
const MENU_TASKMGR: usize = 4;
const MENU_ABOUT: usize = 5;
const MENU_CHECK_UPDATE: usize = 6;
const MENU_GET_UPDATE: usize = 7;

struct App {
    cfg: Config,
    hidden: HWND,
    bar: HWND,
    taskbar: Option<Taskbar>,
    metrics: Metrics,
    canvas: Canvas,
    widgets: Vec<Box<dyn Widget>>,
    /// (widget index, kind, x0, x1) of each visible widget in bar client coords, for hit-testing
    /// placed widgets: (index, kind, main-axis start, main-axis end, cross-axis start,
    /// cross-axis end) in bar coords; the main axis runs along the strip (y on a vertical taskbar)
    layout: Vec<(usize, Kind, i32, i32, i32, i32)>,
    /// mouse-drag reordering state
    drag: Option<Drag>,
    /// floating mode: the strip is a top-level window over the taskbar instead of a child
    floating: bool,
    /// floating mode: remaining burst checks
    zburst: u32,
    popup: Popup,
    about: About,
    /// the battery charts in their own window
    charts: popup::chart_window::ChartWindow,
    /// newer release found by the update check, shown in the menu
    update_available: Option<String>,
    remotes: remote::Remotes,
    /// tooltip window naming the widget under the mouse ("node4-rk1: GPU")
    tips: HWND,
    /// the strip window and the (rect, text) per widget the tooltip's tools were made for
    tip_bar: HWND,
    tip_items: Vec<(RECT, String)>,
    /// ICMP probe for the latency rows of the network popup
    ping: metrics::ping::Ping,
    /// the second ping target (config ping_host2)
    ping2: metrics::ping::Ping,
    /// last DNS read of the active interface, while the network popup is open
    dns_at: Option<std::time::Instant>,
    /// DNS response times, measured when the network popup opens
    dns_bench: metrics::dns::Bench,
    /// the local network popup was open on the last tick
    net_was_open: bool,
    sleep: metrics::sleepdrain::SleepTracker,
    keep_awake: bool,
    /// this machine served to other winstats (Remote > Share this machine)
    share: Option<share::Share>,
    /// agents listed in the last Remote submenu, in id order
    menu_remote: Vec<RemoteEntry>,
    menu_displays: Vec<taskbar::DisplayTaskbar>,
    /// last logged layout (widget kinds and widths), to log only changes
    layout_sig: String,
    /// floating mode: the strip is hidden while a full-screen game or presentation runs
    fullscreen_hidden: bool,
    wm_taskbar_created: u32,
    ticks: u64,
}

/// One line of the Remote submenu: a configured machine, or one only heard on the network.
#[derive(Clone, Debug)]
struct RemoteEntry {
    /// config key when configured
    key: Option<String>,
    id: String,
    name: String,
    os: String,
    arch: String,
    address: String,
    enabled: bool,
    /// "online", "offline (...)", or "found" for an unconfigured one
    state: String,
    /// connected and answering: a green dot in the menu
    online: bool,
    /// cpu / mem from the beacon, when heard
    load: Option<(f32, f32)>,
    /// modules the agent reports
    has: Vec<String>,
    /// cores of two classes (P / E): grouping applies
    hybrid: bool,
    /// the core chart has dividers (P / E, clusters or sockets): the splitter option applies
    splittable: bool,
}

fn remote_keys(cfg: &Config) -> Vec<String> {
    cfg.remotes.keys().cloned().collect()
}

/// Theme for a remote machine's widgets: its own colour modes and its label.
fn remote_theme(cfg: &Config, base: &Theme, key: &str) -> Theme {
    let mut t = base.clone();
    if let Some(rc) = cfg.remotes.get(key) {
        for (i, k) in widgets::MODULES.iter().enumerate() {
            t.modes[i] = match rc.colors.get(module_key(*k)) {
                Some(v) => ColorMode::parse(v),
                None => ColorMode::Accent,
            };
        }
        t.label = Some(if rc.label.is_empty() { key.to_string() } else { rc.label.clone() });
        t.labels = rc.labels;
        t.split_pe = rc.split_pe;
        t.battery_view = widgets::BatteryView::parse(&rc.battery_view);
    } else {
        t.label = Some(key.to_string());
    }
    t
}

/// A full-screen Direct3D game or a presentation is in front: the shell says so, or the
/// foreground window (not ours, not the desktop) covers its whole monitor, taskbar included.
fn fullscreen_active(own: HWND) -> bool {
    unsafe {
        if let Ok(s) = SHQueryUserNotificationState() {
            if s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE {
                return true;
            }
        }
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == own {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, &mut cls) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "WinStatsPopup" | "WinStatsAbout") {
            return false;
        }
        let mut rc = RECT::default();
        if GetWindowRect(fg, &mut rc).is_err() {
            return false;
        }
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let hm = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(hm, &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        rc.left <= m.left && rc.top <= m.top && rc.right >= m.right && rc.bottom >= m.bottom
    }
}

/// The machine's theme, or all grey when it has stopped answering.
fn agent_theme(cfg: &Config, base: &Theme, key: &str, stale: bool) -> Theme {
    let mut t = remote_theme(cfg, base, key);
    if stale {
        let grey = base.dim.alpha(0.6);
        t.outline = None;
        t.modes = [ColorMode::Fixed(grey); widgets::MODULE_COUNT];
        t.accent = grey;
        t.text = grey;
    }
    t
}

/// The theme a widget is drawn with: in the grouped layout the machine label sits before the group, so the widget keeps only its module label, and none when its metric name is drawn inside it; in the framed layout it also leaves its outline to the strip.
fn ungroup(t: &Theme, grouped: bool, framed: bool, tagged: bool) -> Cow<'_, Theme> {
    if !grouped {
        return Cow::Borrowed(t);
    }
    Cow::Owned(Theme { labels: t.labels && !tagged, label: None, frame: framed, ..t.clone() })
}

/// Whether a layout name puts one label per machine.
fn grouped_like(layout: &str) -> bool {
    matches!(layout, "grouped" | "framed")
}

/// The layout name in effect for this PC (`None`) or a remote machine.
fn layout_of<'a>(cfg: &'a Config, source: Option<&str>) -> &'a str {
    source.and_then(|k| cfg.remotes.get(k)).map(|r| r.layout.as_str()).filter(|l| !l.is_empty()).unwrap_or(&cfg.strip_layout)
}

/// This PC's label: `pc_label`, else derived from the computer name.
fn local_label(cfg: &Config) -> String {
    Some(cfg.pc_label.clone()).filter(|l| !l.is_empty()).or_else(|| Some(default_label(&std::env::var("COMPUTERNAME").unwrap_or_default())).filter(|l| !l.is_empty())).unwrap_or_else(|| "PC".into())
}

/// A widget being dragged along the strip.
struct Drag {
    /// index into `widgets` / `cfg.widgets`
    widget: usize,
    /// where the button went down and where the pointer is, bar-client coords
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    /// true once the pointer moved far enough to count as a drag rather than a click
    active: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn main() {
    // `--diag [file]`: dump what every metric source returns and exit (no window, no config)
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--diag") {
        diag::run(args.get(i + 1).map(String::as_str).unwrap_or("winstats-diag.txt"));
        return;
    }
    let first_run = !Config::path().exists();
    let mut cfg = Config::load();
    let keys = remote_keys(&cfg);
    widgets::normalize(&mut cfg.widgets, &keys);
    i18n::set_language(&cfg.language);
    let floating = match cfg.mode.as_str() {
        "floating" => true,
        "embedded" => false,
        _ => util::is_windows7(),
    };
    unsafe {
        // per-monitor DPI where Windows offers it (10 1607+), system DPI awareness otherwise
        if floating || !util::set_per_monitor_dpi() {
            let _ = SetProcessDPIAware();
        }
        // single instance
        let name = wide("Local\\winstats-single-instance");
        let _mutex = CreateMutexW(None, false, pcwstr(&name));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            log!("already running");
            return;
        }
    }

    let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None).expect("module handle").into() };

    unsafe {
        register_class(hinstance, "WinStatsHidden", Some(hidden_wndproc));
        register_class(hinstance, "WinStatsBar", Some(bar_wndproc));
        register_class(hinstance, "WinStatsPopup", Some(popup_wndproc));
        register_class(hinstance, "WinStatsShadow", Some(shadow_wndproc));
        register_class(hinstance, "WinStatsAbout", Some(about_wndproc));
        register_class(hinstance, popup::chart_window::CLASS, Some(chart_wndproc));
    }

    let hidden = unsafe {
        let cls = wide("WinStatsHidden");
        let title = wide("winstats");
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            pcwstr(&cls),
            pcwstr(&title),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        )
        .expect("hidden window")
    };
    metrics::net::watch(hidden);

    let wm_taskbar_created = unsafe {
        let s = wide("TaskbarCreated");
        let m = RegisterWindowMessageW(pcwstr(&s));
        // let the broadcast through even if we run elevated
        let _ = ChangeWindowMessageFilterEx(hidden, m, MSGFLT_ALLOW, None);
        m
    };

    let mut metrics = Metrics::new(&cfg.disk, cfg.top_processes as usize, &cfg.net_disabled, &cfg.disks_disabled);
    metrics.set_gpu_disabled(&cfg.gpu_disabled);
    metrics.proc_interval_ms = cfg.proc_update_ms;
    metrics.set_proc_filter(cfg.proc_show_system, cfg.proc_show_user);
    metrics.set_gpu_by_vram(cfg.gpu_procs_by_vram);
    metrics.set_group_pe(cfg.group_pe_cores);
    if first_run {
        // do not start with widgets this machine cannot feed
        let before = cfg.widgets.len();
        if !metrics.gpu_available {
            cfg.widgets.retain(|w| widgets::CATALOG.iter().all(|(k, n, _)| *k != Kind::Gpu || *n != w));
        }
        if !metrics.battery_available {
            cfg.widgets.retain(|w| widgets::CATALOG.iter().all(|(k, n, _)| *k != Kind::Battery || *n != w));
        }
        if !metrics.npu_available {
            cfg.widgets.retain(|w| widgets::CATALOG.iter().all(|(k, n, _)| *k != Kind::Npu || *n != w));
        }
        if cfg.widgets.len() != before {
            cfg.save();
        }
    } else if metrics.npu_available && !cfg.npu_shown {
        // a configuration from before the NPU module: its widget once, after the GPU's
        if !cfg.widgets.iter().any(|w| widgets::split_name(w) == ("", "npu") || widgets::split_name(w) == ("", "npu_line")) {
            match cfg.widgets.iter().rposition(|w| matches!(widgets::split_name(w), ("", "gpu" | "gpu_line"))) {
                Some(p) => cfg.widgets.insert(p + 1, "npu".into()),
                None => widgets::toggle_widget(&mut cfg.widgets, "npu"),
            }
        }
    }
    cfg.npu_shown |= metrics.npu_available;
    cfg.launches = cfg.launches.saturating_add(1);
    cfg.save();
    let widgets = widgets::build(&cfg.widgets);
    let mut popup = Popup::new(hinstance, "WinStatsPopup", backdrop::Opacity::from_config(&cfg.popup_opacity)).expect("popup window");
    popup.proc_filter = (cfg.proc_show_system, cfg.proc_show_user);
    popup.mem_bar = cfg.mem_breakdown_bar;
    popup.gpu_by_vram = cfg.gpu_procs_by_vram;
    for key in &cfg.popup_more {
        popup.toggle_expand(key.clone());
    }
    let about = About::new(hinstance, "WinStatsAbout").expect("about window");
    APP.with(|a| {
        *a.borrow_mut() = Some(App {
            cfg: cfg.clone(),
            hidden,
            bar: HWND::default(),
            taskbar: None,
            metrics,
            canvas: Canvas::new(),
            widgets,
            layout: Vec::new(),
            drag: None,
            floating,
            zburst: 0,
            popup,
            about,
            charts: popup::chart_window::ChartWindow::new(hinstance),
            update_available: None,
            remotes: remote::Remotes::new(),
            tips: HWND::default(),
            tip_bar: HWND::default(),
            tip_items: Vec::new(),
            ping: metrics::ping::Ping::new(&cfg.ping_host),
            ping2: metrics::ping::Ping::new(&cfg.ping_host2),
            dns_at: None,
            dns_bench: Default::default(),
            net_was_open: false,
            sleep: metrics::sleepdrain::SleepTracker::load(),
            keep_awake: false,
            share: None,
            menu_remote: Vec::new(),
            menu_displays: Vec::new(),
            layout_sig: String::new(),
            fullscreen_hidden: false,
            wm_taskbar_created,
            ticks: 0,
        })
    });

    log!("winstats started (build {}, win11={}, floating={})", util::windows_build(), util::is_windows11(), floating);
    with_app(|app| {
        let on = app.cfg.discovery;
        app.remotes.set_discovery(on);
        app.apply_share();
        app.tick();
    });
    unsafe {
        SetTimer(hidden, TIMER_ID, cfg.update_ms.max(250), None);
        SetTimer(hidden, TIMER_UPDATE, 20_000, None);
        // from the second start on, while no other machine is connected
        if cfg.launches >= 2 && !cfg.agent_hint_shown && cfg.remotes.is_empty() {
            SetTimer(hidden, TIMER_AGENT_HINT, 8_000, None);
        }
        if floating {
            SetTimer(hidden, TIMER_ZORDER, 150, None);
            // react immediately when the taskbar is raised (foreground change or any top-level
            // z-order change); the timer above is only a fallback
            use windows::Win32::UI::Accessibility::SetWinEventHook;
            // system events 1..=9 cover foreground, menu popups and mouse capture; the object
            // events cover show / reorder / focus / location changes
            let _ = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_CAPTUREEND, None, Some(shell_event_proc), 0, 0, WINEVENT_OUTOFCONTEXT);
            let _ = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_LOCATIONCHANGE, None, Some(shell_event_proc), 0, 0, WINEVENT_OUTOFCONTEXT);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    APP.with(|a| {
        if let Some(app) = a.borrow_mut().take() {
            app.shutdown();
        }
    });
}

unsafe fn register_class(hinstance: HINSTANCE, name: &str, proc: WNDPROC) {
    let cls = wide(name);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: proc,
        hInstance: hinstance,
        lpszClassName: pcwstr(&cls),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        ..Default::default()
    };
    // keep the class name alive for the process lifetime
    std::mem::forget(cls);
    unsafe { RegisterClassExW(&wc) };
}

impl App {
    fn detach_bar(&mut self) {
        self.popup.hide("taskbar changed");
        if self.drag.take().is_some() {
            unsafe { let _ = ReleaseCapture(); }
        }
        if let Some(old) = self.taskbar.take().filter(Taskbar::alive) {
            old.restore();
        }
        unsafe {
            if IsWindow(self.bar).as_bool() {
                let _ = DestroyWindow(self.bar);
            }
        }
        self.bar = HWND::default();
        self.fullscreen_hidden = false;
    }

    fn ensure_bar(&mut self) -> bool {
        let target = taskbar::target(&self.cfg.monitor);
        if self.taskbar.as_ref().filter(|t| t.alive()).map(|t| t.tray) != target {
            self.detach_bar();
            self.taskbar = target.map(|tray| taskbar::find(self.floating, tray));
            match &self.taskbar {
                Some(t) => log!(
                    "taskbar found: tray={:?} notify={:?} rebar={:?} client={:?} dpi={}",
                    t.tray,
                    t.notify,
                    t.rebar,
                    t.client(),
                    t.dpi()
                ),
                None => {
                    return false;
                }
            }
        }
        if self.taskbar.is_none() {
            return false;
        }
        let alive = unsafe { IsWindow(self.bar).as_bool() };
        // floating: the strip is a top-level window over the taskbar, there is no parent to check
        let parent_ok = alive && (self.floating || unsafe { GetParent(self.bar).ok() } == self.taskbar.as_ref().map(|t| t.tray));
        if !alive || !parent_ok {
            if alive {
                unsafe {
                    let _ = DestroyWindow(self.bar);
                }
            }
            self.canvas = Canvas::new();
            let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap().into() };
            let cls = wide("WinStatsBar");
            let title = wide("winstats bar");
            let bar = unsafe {
                CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    pcwstr(&cls),
                    pcwstr(&title),
                    WS_POPUP,
                    0,
                    0,
                    10,
                    10,
                    None,
                    None,
                    hinstance,
                    None,
                )
            };
            let Ok(bar) = bar else {
                log!("CreateWindowExW(bar) failed: {:?}", bar.err());
                return false;
            };
            self.bar = bar;
            let tb = self.taskbar.as_ref().unwrap();
            if !tb.attach(bar) {
                unsafe { let _ = DestroyWindow(bar); }
                self.bar = HWND::default();
                return false;
            }
            log!("bar window {:?} attached to taskbar", bar);
        }
        true
    }

    fn is_light(&self) -> bool {
        match self.cfg.theme.as_str() {
            "light" => true,
            "dark" => false,
            _ => util::system_light_theme(),
        }
    }

    /// The strip sits on the taskbar: light only where the taskbar can be light. Windows 7 has
    /// no light taskbar (Aero glass, the blue Basic one), so there the theme setting is for the
    /// popups only.
    fn strip_light(&self) -> bool {
        self.is_light() && !util::is_windows7()
    }

    /// Colours for the strip.
    fn theme(&self) -> Theme {
        self.theme_for(self.strip_light())
    }

    /// Colours for the popups and the about box: the theme setting as chosen.
    fn popup_theme(&self) -> Theme {
        self.theme_for(self.is_light())
    }

    fn theme_for(&self, light: bool) -> Theme {
        let tb = self.taskbar.as_ref().unwrap();
        let scale = tb.dpi() as f32 / 96.0;
        // widget row: the taskbar's thickness; a vertical taskbar is wide (it shows labels), so
        // there the row is 48 DIP like an ordinary taskbar
        let h = if tb.vertical() { tb.thickness().min((48.0 * scale).round() as i32) } else { tb.thickness() };
        let style = style::Style::from_config(&self.cfg.style);
        let (text, dim) = if light {
            (Color::rgb(0x1B, 0x1B, 0x1B), Color::rgba(0x1B, 0x1B, 0x1B, style.dim_alpha(true)))
        } else {
            (WHITE, Color::rgba(255, 255, 255, style.dim_alpha(false)))
        };
        let _ = BLACK;
        let mut modes = [ColorMode::Accent; widgets::MODULE_COUNT];
        for (i, k) in widgets::MODULES.iter().enumerate() {
            // colours set per module win; then the style's own; then the accent
            modes[i] = match self.cfg.colors.get(module_key(*k)) {
                Some(v) => ColorMode::parse(v),
                None if self.cfg.utilization_colors && *k == Kind::Cpu => ColorMode::Utilization,
                None if style.mono() => ColorMode::Mono,
                None => match style.module_colors(light) {
                    Some(c) => c.get(i).copied().map_or(ColorMode::Accent, ColorMode::Fixed),
                    None => ColorMode::Accent,
                },
            };
        }
        Theme {
            text,
            dim,
            // a colour too close to the background (white on light, black on dark) is shifted
            accent: match style.system_accent().then(|| util::system_accent_for(light)).flatten() {
                // the shade Windows uses on this background: already readable
                Some(c) => c,
                None => widgets::readable(if style.system_accent() { widgets::named_color("system").unwrap_or(widgets::BLUE) } else { self.cfg.accent_color() }, light),
            },
            outline: widgets::named_color(if light { &self.cfg.outline_light } else { &self.cfg.outline_dark }),
            light,
            scale,
            inner_h: ((h as f32) * 0.55).round() as i32,
            labels: self.cfg.labels,
            tags: self.cfg.metric_names,
            frame: false,
            font_scale: if self.cfg.font_scale > 0.5 { self.cfg.font_scale } else { 1.0 },
            split_pe: self.cfg.split_pe_cores,
            chart_w: self.cfg.chart_width.clamp(20, 200) as f32,
            bar_w: widgets::bar_width_dip(&self.cfg.bar_width),
            net_rx: self.cfg.net_chart_rx,
            net_tx: self.cfg.net_chart_tx,
            net_bits: self.cfg.net_unit == "bits",
            net_upload_first: self.cfg.net_upload_first,
            temp_f: self.cfg.temp_unit == "fahrenheit",
            animate: match self.cfg.animation_mode.as_str() {
                "on" => true,
                "off" => false,
                _ => self.cfg.animations && util::animations_enabled(),
            },
            style,
            battery_view: widgets::BatteryView::parse(&self.cfg.battery_view),
            battery_hours: match self.cfg.battery_history_hours {
                // 0 = since unplugged; 72 / 168 = 3 / 7 days (the large view)
                h @ (0 | 1 | 6 | 24 | 72 | 168) => h,
                _ => 6,
            },
            modes,
            label: None,
        }
    }

    /// Start or stop serving this machine to follow `cfg.share`.
    fn apply_share(&mut self) {
        if self.cfg.share {
            if self.cfg.share_id.is_empty() {
                self.cfg.share_id = share::new_id();
                self.cfg.save();
            }
            if self.share.is_none() {
                self.share = share::Share::start(&self.cfg, &self.metrics);
            }
        } else {
            self.share = None;
        }
        self.metrics.want_per_disk = self.share.is_some();
    }

    /// Draw the popup from whichever machine it shows.
    /// The popup rows shown / folded away and their order, of the machine the popup shows: each
    /// machine keeps its own. None for a remote machine that is no longer configured.
    fn popup_row_prefs(&mut self) -> Option<(&mut Vec<String>, &mut Vec<String>)> {
        match self.popup.source.clone() {
            None => Some((&mut self.cfg.popup_rows, &mut self.cfg.popup_order)),
            Some(key) => self.cfg.remotes.get_mut(&key).map(|rc| (&mut rc.popup_rows, &mut rc.popup_order)),
        }
    }

    fn show_charts(&mut self) {
        let (theme, light) = (self.popup_theme(), self.is_light());
        self.charts.show(&theme, light, &self.metrics);
    }

    /// New data for the chart window: drawn on its next paint.
    fn render_charts(&mut self) {
        self.charts.refresh();
    }

    /// WM_PAINT of the chart window: redraw if out of date, then show it.
    fn paint_charts(&mut self) {
        if self.charts.dirty() {
            let (theme, light) = (self.popup_theme(), self.is_light());
            self.charts.render(&theme, light, &self.metrics);
        }
        self.charts.paint();
    }

    fn render_popup(&mut self, first: bool) {
        let light = self.is_light();
        let theme = self.popup_theme();
        let (rows, order) = self.popup_row_prefs().map(|(r, o)| (r.iter().cloned().collect(), o.clone())).unwrap_or_default();
        self.popup.rows_flipped = rows;
        self.popup.row_order = order;
        match self.popup.source.clone() {
            None => self.popup.render(&theme, light, &self.metrics, first),
            Some(key) => {
                let t = remote_theme(&self.cfg, &theme, &key);
                if let Some(a) = self.remotes.agents.get(&key) {
                    self.popup.render(&t, light, &a.data, first);
                }
            }
        }
    }

    fn tick(&mut self) {
        self.ticks += 1;
        if !self.ensure_bar() {
            return;
        }
        // floating strip over a full-screen Direct3D game would flicker through it: hide it
        // until the game is gone (the child strip on Windows 10/11 is covered anyway)
        if self.floating {
            let fs = fullscreen_active(self.bar);
            if fs != self.fullscreen_hidden {
                self.fullscreen_hidden = fs;
                unsafe {
                    let _ = ShowWindow(self.bar, if fs { SW_HIDE } else { SW_SHOWNA });
                }
                if fs {
                    self.popup.hide("fullscreen");
                    log!("full-screen application in front: strip hidden");
                } else {
                    log!("full-screen application gone: strip back");
                    self.raise_bar();
                }
            }
        }
        let share_details = self.share.as_ref().map_or(false, |s| s.details_wanted());
        // a master looking at this machine gets the GPU sensors and per-process use too
        self.metrics.gpu_details = (self.popup.visible && self.popup.source.is_none() && self.popup.kind == Some(Kind::Gpu)) || share_details;
        self.metrics.npu_details = self.popup.visible && self.popup.source.is_none() && self.popup.kind == Some(Kind::Npu);
        self.metrics.control_details = self.popup.visible && self.popup.source.is_none() && self.popup.kind == Some(Kind::Battery);
        // the power worker samples fast only while the local battery or CPU popup is open
        let power_open = self.popup.visible && self.popup.source.is_none() && matches!(self.popup.kind, Some(Kind::Battery) | Some(Kind::Cpu));
        if let Some(p) = self.metrics.power_mon.as_ref() {
            p.set_active(power_open, self.cfg.update_ms);
        }
        let started = std::time::Instant::now();
        // per-process sampling only for the popups that list processes (it is the heaviest part
        // of a tick, and it runs on the thread that also animates the battery flow)
        let lists = matches!(self.popup.kind, Some(Kind::Cpu) | Some(Kind::Mem) | Some(Kind::Gpu) | Some(Kind::Npu) | Some(Kind::Disk));
        self.metrics.update((self.popup.visible && self.popup.source.is_none() && lists) || share_details);
        // latency probe only while the local network popup is open
        let net_open = self.popup.visible && self.popup.source.is_none() && self.popup.kind == Some(Kind::Net);
        self.ping.set(net_open, &self.cfg.ping_host);
        let (lat, jit, target) = self.ping.read();
        // the section title names what is actually measured (a fallback may be in use)
        self.metrics.net_ping_host = if self.cfg.ping_host.is_empty() || target.is_empty() { self.cfg.ping_host.clone() } else { target };
        self.metrics.net_latency = lat;
        self.metrics.net_jitter = jit;
        self.ping2.set(net_open, &self.cfg.ping_host2);
        let (lat, jit, target) = self.ping2.read();
        self.metrics.net_ping_host2 = if self.cfg.ping_host2.is_empty() || target.is_empty() { self.cfg.ping_host2.clone() } else { target };
        self.metrics.net_latency2 = lat;
        self.metrics.net_jitter2 = jit;
        // DNS of the active interface, while the network popup shows it
        if net_open && self.dns_at.map_or(true, |t| t.elapsed().as_secs() >= 5) {
            self.dns_at = Some(std::time::Instant::now());
            self.metrics.dns = metrics::dns::read(&self.metrics.net_iface);
            self.metrics.dns_custom = self.cfg.dns_custom.clone();
        }
        // DNS response times: only while the DNS list is open (they send queries to the public
        // resolvers), once per opening and every 2 min while it stays open; the server in use
        // first, then the presets, then the user's own
        let dns_open = net_open && self.popup.visible && self.popup.source.is_none() && self.popup.is_expanded("dns");
        if dns_open && (!self.net_was_open || self.dns_bench.started.map_or(true, |t| t.elapsed().as_secs() >= 120)) {
            use std::net::IpAddr;
            let mut list: Vec<IpAddr> = Vec::new();
            if let Some(d) = self.metrics.dns.as_ref() {
                list.extend(d.servers.first().cloned());
            }
            for p in metrics::dns::PRESETS {
                list.extend(p.servers.first().and_then(|s| s.parse::<IpAddr>().ok()));
            }
            if let Some(c) = metrics::dns::parse_servers(&self.cfg.dns_custom) {
                list.extend(c.first().cloned());
            }
            let mut seen = Vec::new();
            list.retain(|ip| if seen.contains(ip) { false } else { seen.push(*ip); true });
            self.dns_bench.start(list);
        }
        self.net_was_open = dns_open;
        let bench = self.dns_bench.snapshot();
        self.metrics.dns_speed = bench.times;
        self.metrics.dns_speed_running = bench.running;
        self.metrics.dns_intercepted = bench.intercepted;
        // standby tracking
        let now_unix = util::now_unix();
        if let Some(b) = self.metrics.data.battery {
            let mwh = self.metrics.data.power_tel.as_ref().filter(|t| now_unix.saturating_sub(t.at_unix) <= 10 && !t.cells.is_empty() && !t.cells.iter().any(|c| c.relative)).and_then(|t| {
                let caps: Vec<u32> = t.cells.iter().filter_map(|c| c.capacity_mwh).collect();
                (caps.len() == t.cells.len()).then(|| caps.iter().sum())
            });
            if self.sleep.update(now_unix, b.level, mwh, b.on_ac) || self.metrics.data.sleeps.len() != self.sleep.events.len() {
                self.metrics.data.sleeps = self.sleep.events.clone();
            }
        }
        self.metrics.data.keep_awake = self.keep_awake;
        if let Some(s) = self.share.as_mut() {
            s.publish(&self.cfg, &self.metrics);
        }
        if self.remotes.poll(&mut self.cfg) {
            self.cfg.save();
        }
        if self.popup.visible {
            if let Some(key) = self.popup.source.clone() {
                self.remotes.request_details(&key, self.cfg.top_processes as usize);
            }
        }
        if !self.fullscreen_hidden {
            self.render();
        }
        self.render_charts();
        // the whole tick runs on the UI thread: anything slow here is a visible stall
        let ms = started.elapsed().as_millis();
        if ms > 250 {
            log!("slow tick: {ms} ms");
        }
    }

    /// Layout, draw and present the strip (and the popup) from the current metrics.
    fn render(&mut self) {
        if self.taskbar.is_none() {
            return;
        }
        let theme = self.theme();
        let tb = self.taskbar.as_ref().unwrap();
        // on a vertical taskbar the widgets are stacked top to bottom, each in a row of `h`
        let vertical = tb.vertical();
        let thick = tb.thickness();
        let h = if vertical { thick.min(theme.s(48.0)) } else { thick };
        let gap = theme.s(6.0);
        let edge = theme.s(6.0);
        let grouped = |source: Option<&str>| !vertical && grouped_like(layout_of(&self.cfg, source));
        let framed = |source: Option<&str>| !vertical && layout_of(&self.cfg, source) == "framed";
        // natural widths; a chart marked as stretched (vertical taskbar) grows later to fill
        // what is left of its row
        let mut widths: Vec<i32> = Vec::with_capacity(self.widgets.len());
        // boxes the framed layout outlines together: Some(whether the box has a label column)
        let mut boxes: Vec<Option<bool>> = vec![None; self.widgets.len()];
        for (w, boxed) in self.widgets.iter().zip(boxes.iter_mut()) {
            widths.push(match w.source() {
                None => {
                    let t = ungroup(&theme, grouped(None), framed(None), w.tagged(&theme, &self.metrics));
                    *boxed = (t.frame && w.boxed()).then_some(t.labels);
                    w.width(&mut self.canvas, &t, &self.metrics)
                }
                // a remote machine that stopped answering fades to grey, then takes no room;
                // its place in the order is kept
                Some(key) => match self.remotes.agents.get(key) {
                    Some(a) if a.visible => {
                        let t = agent_theme(&self.cfg, &theme, key, a.stale);
                        let t = ungroup(&t, grouped(Some(key)), framed(Some(key)), w.tagged(&t, &a.data));
                        *boxed = (t.frame && w.boxed()).then_some(t.labels);
                        w.width(&mut self.canvas, &t, &a.data)
                    }
                    _ => 0,
                },
            });
        }
        let visible: Vec<(usize, i32)> = widths.iter().cloned().enumerate().filter(|(_, w)| *w > 0).collect();
        let stretched = |i: usize| vertical && self.cfg.widgets.get(i).map_or(false, |n| self.cfg.stretched.contains(n));
        // cells: (widget index, main-axis start, cross-axis start, width)
        let mut cells: Vec<(usize, i32, i32, i32)> = Vec::with_capacity(visible.len());
        let total;
        let mut spacing: Vec<(i32, i32, Option<Theme>, bool)> = Vec::with_capacity(visible.len());
        if vertical {
            // flow layout: a row takes the next widgets while they fit side by side, rows are
            // `h` tall; stretched charts share what is left of their row, other rows are centred
            let avail = thick - edge * 2;
            let (mut row_y, mut row_x, mut row_start) = (edge, edge, 0usize);
            let mut rows: Vec<(usize, usize)> = Vec::new();
            for (i, w) in &visible {
                let cw = (*w).min(avail);
                if row_x > edge && row_x + cw > edge + avail {
                    rows.push((row_start, cells.len()));
                    row_y += h + gap;
                    row_x = edge;
                    row_start = cells.len();
                }
                cells.push((*i, row_y, row_x, cw));
                row_x += cw + gap;
            }
            if row_x > edge {
                rows.push((row_start, cells.len()));
            }
            for (a, b) in rows {
                let used: i32 = cells[a..b].iter().map(|c| c.3).sum::<i32>() + gap * (b - a - 1) as i32;
                let n_stretch = cells[a..b].iter().filter(|c| stretched(c.0)).count() as i32;
                if n_stretch > 0 {
                    // give the spare width to the stretched charts and lay the row out again
                    let share = (avail - used) / n_stretch;
                    let mut x = edge;
                    for c in &mut cells[a..b] {
                        if stretched(c.0) {
                            c.3 += share;
                        }
                        c.2 = x;
                        x += c.3 + gap;
                    }
                } else {
                    let shift = (avail - used) / 2;
                    for c in &mut cells[a..b] {
                        c.2 += shift;
                    }
                }
            }
            total = if cells.is_empty() { edge * 2 } else { row_y + h + edge };
        } else {
            let mut x = edge;
            let mut prev: Option<Option<&str>> = None;
            let mut prev_boxed = false;
            for (i, w) in &visible {
                let source = self.widgets[*i].source();
                let head = prev != Some(source);
                let joined = !head && prev_boxed && boxes[*i].is_some();
                let before = match prev {
                    // neighbours in a frame share one column, the divider; a label column starts 1 DIP after it
                    _ if joined => if boxes[*i] == Some(true) { theme.s(1.0) } else { -1 },
                    Some(p) if head && (grouped(p) || grouped(source)) => theme.s(self.cfg.group_gap.min(100) as f32),
                    Some(_) if !head && grouped(source) => theme.s(GROUPED_GAP_DIP),
                    _ => gap,
                };
                if prev.is_some() {
                    x += before;
                }
                let group = (head && grouped(source)).then(|| match source {
                    None => Theme { label: Some(local_label(&self.cfg)), ..theme.clone() },
                    Some(key) => agent_theme(&self.cfg, &theme, key, self.remotes.agents.get(key).map_or(false, |a| a.stale)),
                });
                let lead = group.as_ref().map_or(0, widgets::label_width);
                x += lead;
                cells.push((*i, x, 0, *w));
                spacing.push((lead, before, group, joined));
                x += w;
                prev = Some(source);
                prev_boxed = boxes[*i].is_some();
            }
            total = if cells.is_empty() { edge * 2 } else { x + edge };
        }

        let (cw, ch) = if vertical { (thick.max(1), total.max(1)) } else { (total.max(1), h.max(1)) };
        self.canvas.resize(cw, ch);
        self.canvas.clear();
        // alpha 0 pixels are transparent to hit-testing on layered windows: keep the strip clickable
        self.canvas.fill_rect(0, 0, cw, ch, Color::rgba(0, 0, 0, 1));
        let y = (h - theme.inner_h) / 2;
        self.layout.clear();
        // one line per layout change so tests and bug reports can find the widgets
        let sig: Vec<String> = visible.iter().map(|(i, w)| format!("{}{:?}@{}", self.widgets[*i].source().map(|s| format!("{s}/")).unwrap_or_default(), self.widgets[*i].kind(), w)).collect();
        let sig = sig.join(" ");
        if sig != self.layout_sig {
            self.layout_sig = sig.clone();
            log!("layout: {sig}");
        }
        // framed layout: (left, right, colour) of each shared outline
        let mut frames: Vec<(i32, i32, Color)> = Vec::new();
        for (k, (i, main, cross, w)) in cells.iter().enumerate() {
            let (wx, wy) = if vertical { (*cross, main + y) } else { (*main, y) };
            if let Some((lead, _, Some(t), _)) = spacing.get(k) {
                widgets::draw_label(&mut self.canvas, wx - lead, wy, t, &t.label(self.widgets[*i].kind()));
            }
            // a stretched chart is drawn with the chart width that fills its cell
            let mut fitted;
            let th: &Theme = if stretched(*i) {
                fitted = theme.clone();
                fitted.chart_w = ((w - widgets::label_width(&theme)) as f32 / theme.scale).max(10.0);
                &fitted
            } else {
                &theme
            };
            if let Some(labelled) = boxes[*i] {
                match frames.last_mut().filter(|_| spacing[k].3) {
                    Some(f) => {
                        self.canvas.fill_rect(f.1 - 1, wy + 1, 1, theme.inner_h - 2, f.2);
                        f.1 = wx + w;
                    }
                    None => {
                        let color = self.widgets[*i].source().map_or_else(|| th.stroke(), |key| agent_theme(&self.cfg, th, key, self.remotes.agents.get(key).map_or(false, |a| a.stale)).stroke());
                        frames.push((wx - if labelled { theme.s(1.0) } else { 0 }, wx + w, color));
                    }
                }
            }
            match self.widgets[*i].source() {
                None => self.widgets[*i].draw(&mut self.canvas, wx, wy, &ungroup(th, grouped(None), framed(None), self.widgets[*i].tagged(th, &self.metrics)), &self.metrics),
                Some(key) => {
                    if let Some(a) = self.remotes.agents.get(key) {
                        let t = agent_theme(&self.cfg, th, key, a.stale);
                        self.widgets[*i].draw(&mut self.canvas, wx, wy, &ungroup(&t, grouped(Some(key)), framed(Some(key)), self.widgets[*i].tagged(&t, &a.data)), &a.data);
                    }
                }
            }
            let cell = if vertical {
                (main - gap / 2, main + h + gap / 2, cross - gap / 2, cross + w + gap / 2)
            } else {
                let (lead, before) = (spacing[k].0, spacing[k].1);
                let after = spacing.get(k + 1).map_or(gap, |s| s.1);
                (main - lead - before / 2, main + w + after.div_euclid(2), 0, h)
            };
            self.layout.push((*i, self.widgets[*i].kind(), cell.0, cell.1, cell.2, cell.3));
        }
        for (x0, x1, color) in frames {
            self.canvas.stroke_round_rect(x0, y, x1 - x0, theme.inner_h, color);
        }
        if let Some(d) = self.drag.as_ref().filter(|d| d.active) {
            // dim the dragged widget and mark the insertion slot nearest to the pointer
            if let Some((_, _, x0, x1, q0, q1)) = self.layout.iter().find(|(i, ..)| *i == d.widget) {
                let bg = if self.strip_light() { Color::rgba(255, 255, 255, 140) } else { Color::rgba(0, 0, 0, 140) };
                if vertical {
                    self.canvas.fill_rect(*q0 + gap / 2, *x0 + gap / 2, q1 - q0 - gap, x1 - x0 - gap, bg);
                } else if let Some((_, main, _, w)) = cells.iter().find(|c| c.0 == d.widget) {
                    self.canvas.fill_rect(*main, y, *w, theme.inner_h, bg);
                }
            }
            let slot = self.drop_slot(d.cur_x, d.cur_y);
            if vertical {
                if let Some((mx, y0, y1)) = self.slot_marker_vertical(slot, gap) {
                    self.canvas.fill_rect(mx - 1, y0, theme.s(2.0), y1 - y0, theme.accent);
                }
            } else {
                let slot_x = self.slot_x(slot, gap, edge, total);
                self.canvas.fill_rect(slot_x - 1, y - theme.s(2.0), theme.s(2.0), theme.inner_h + theme.s(4.0), theme.accent);
            }
        }

        let offset = theme.s(self.cfg.offset as f32);
        let Some(rc) = tb.place(self.bar, total, &self.cfg.position, offset) else {
            self.popup.hide("strip does not fit");
            return;
        };
        if self.ticks == 1 {
            log!("placed bar at {:?}", rc);
        }
        self.update_tips(vertical);
        if let Err(e) = self.canvas.present(self.bar) {
            if self.ticks % 30 == 1 {
                log!("UpdateLayeredWindow failed: {e}");
            }
        }
        if self.popup.visible {
            self.render_popup(false);
        }
    }

    /// Where the settings menu opens: flush against the taskbar on the side away from the
    /// screen edge, so it never covers the strip, whatever the DPI. The pointer only picks the
    /// position along the taskbar.
    fn menu_anchor(&self) -> (POINT, TRACK_POPUP_MENU_FLAGS) {
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let Some(tb) = self.taskbar.as_ref() else { return (pt, TPM_LEFTALIGN | TPM_BOTTOMALIGN) };
        let mut rc = RECT::default();
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            let _ = GetWindowRect(tb.tray, &mut rc);
            let _ = GetMonitorInfoW(MonitorFromWindow(tb.tray, MONITOR_DEFAULTTONEAREST), &mut mi);
        }
        let mon = mi.rcMonitor;
        if tb.vertical() {
            if rc.left <= mon.left + 10 {
                (POINT { x: rc.right, y: pt.y }, TPM_LEFTALIGN | TPM_BOTTOMALIGN)
            } else {
                (POINT { x: rc.left, y: pt.y }, TPM_RIGHTALIGN | TPM_BOTTOMALIGN)
            }
        } else if rc.top > mon.top + 10 {
            (POINT { x: pt.x, y: rc.top }, TPM_LEFTALIGN | TPM_BOTTOMALIGN)
        } else {
            (POINT { x: pt.x, y: rc.bottom }, TPM_LEFTALIGN | TPM_TOPALIGN)
        }
    }

    /// Hover names for the placed widgets: the module, and for a remote machine its name first
    /// ("node4-rk1: GPU", with "offline" while it does not answer). One tooltip tool per widget;
    /// the tools are rebuilt only when the set of widgets changes, otherwise their rectangles and
    /// texts are updated in place so a tip that is showing stays up.
    fn update_tips(&mut self, vertical: bool) {
        let items: Vec<(RECT, String)> = self
            .layout
            .iter()
            .map(|(i, kind, p0, p1, q0, q1)| {
                let rect = if vertical {
                    RECT { left: *q0, top: *p0, right: *q1, bottom: *p1 }
                } else {
                    RECT { left: *p0, top: *q0, right: *p1, bottom: *q1 }
                };
                let widget = self.widgets.get(*i);
                let bits = self.cfg.net_unit == "bits";
                let text = match widget.and_then(|w| w.source()) {
                    None => widget.and_then(|w| w.tip(&self.metrics, bits)).unwrap_or_else(|| kind.title()),
                    Some(key) => {
                        let name = self.cfg.remotes.get(key).map(|r| r.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| key.to_string());
                        let stale = self.remotes.agents.get(key).map_or(true, |a| a.stale);
                        let values = self.remotes.agents.get(key).and_then(|a| widget.and_then(|w| w.tip(&a.data, bits)));
                        let mut s = format!("{name}: {}", values.unwrap_or_else(|| kind.title()));
                        if stale {
                            s.push_str(&format!(" \u{00B7} {}", t("remote.offline")));
                        }
                        s
                    }
                };
                (rect, text)
            })
            .collect();
        let rebuild = self.tip_bar != self.bar || self.tip_items.len() != items.len() || !unsafe { IsWindow(self.tips).as_bool() };
        if !rebuild && self.tip_items == items {
            return;
        }
        let tool = |uid: usize, rect: RECT, text: &mut Vec<u16>, bar: HWND| TTTOOLINFOW {
            // the v2 size (without lpReserved): accepted by comctl32 5 and 6
            cbSize: (std::mem::size_of::<TTTOOLINFOW>() - std::mem::size_of::<usize>()) as u32,
            uFlags: TTF_SUBCLASS,
            hwnd: bar,
            uId: uid,
            rect,
            hinst: HINSTANCE::default(),
            lpszText: windows::core::PWSTR(text.as_mut_ptr()),
            lParam: LPARAM(0),
            lpReserved: std::ptr::null_mut(),
        };
        unsafe {
            if rebuild {
                if IsWindow(self.tips).as_bool() {
                    let _ = DestroyWindow(self.tips);
                }
                let hinstance: HINSTANCE = GetModuleHandleW(None).map(|h| h.into()).unwrap_or_default();
                // owned by the hidden top-level window: the strip itself is a child of Explorer's
                // taskbar; ALWAYSTIP because the taskbar is never the active window
                self.tips = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                    TOOLTIPS_CLASSW,
                    PCWSTR::null(),
                    WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX),
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    self.hidden,
                    None,
                    hinstance,
                    None,
                )
                .unwrap_or_default();
                for (uid, (rect, text)) in items.iter().enumerate() {
                    let mut w = wide(text);
                    let ti = tool(uid, *rect, &mut w, self.bar);
                    SendMessageW(self.tips, TTM_ADDTOOLW, WPARAM(0), LPARAM(&ti as *const _ as isize));
                }
            } else {
                for (uid, ((rect, text), (old_rect, old_text))) in items.iter().zip(self.tip_items.iter()).enumerate() {
                    let mut w = wide(text);
                    let ti = tool(uid, *rect, &mut w, self.bar);
                    if rect != old_rect {
                        SendMessageW(self.tips, TTM_NEWTOOLRECTW, WPARAM(0), LPARAM(&ti as *const _ as isize));
                    }
                    if text != old_text {
                        SendMessageW(self.tips, TTM_UPDATETIPTEXTW, WPARAM(0), LPARAM(&ti as *const _ as isize));
                    }
                }
            }
        }
        self.tip_bar = self.bar;
        self.tip_items = items;
    }

    /// Bar-client (x, y) as (position along the strip, position across it).
    fn axes(&self, x: i32, y: i32) -> (i32, i32) {
        if self.taskbar.as_ref().map_or(false, |t| t.vertical()) {
            (y, x)
        } else {
            (x, y)
        }
    }

    /// The placed widget under bar-client (x, y).
    fn widget_at(&self, x: i32, y: i32) -> Option<(usize, Kind, i32, i32, i32, i32)> {
        let (m, c) = self.axes(x, y);
        self.layout.iter().find(|(_, _, a, b, c0, c1)| m >= *a && m < *b && c >= *c0 && c < *c1).cloned()
    }

    /// Left click on the strip at bar-client (x, y).
    fn click(&mut self, x: i32, y: i32) {
        let Some((wi, kind, p0, p1, q0, q1)) = self.widget_at(x, y) else { return };
        let source = self.widgets.get(wi).and_then(|w| w.source().map(|s| s.to_string()));
        let Some(tb) = self.taskbar.as_ref() else { return };
        let mut bar_rc = RECT::default();
        let mut tray_rc = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.bar, &mut bar_rc);
            let _ = GetWindowRect(tb.tray, &mut tray_rc);
        }
        let anchor = if tb.vertical() {
            RECT { left: bar_rc.left + q0, top: bar_rc.top + p0, right: bar_rc.left + q1, bottom: bar_rc.top + p1 }
        } else {
            RECT { left: bar_rc.left + p0, top: bar_rc.top, right: bar_rc.left + p1, bottom: bar_rc.bottom }
        };
        if self.popup.toggle(kind, source.clone(), wi, anchor, tray_rc) {
            match source {
                None => {
                    self.metrics.gpu_details = kind == Kind::Gpu;
                    self.metrics.npu_details = kind == Kind::Npu;
                    self.metrics.control_details = kind == Kind::Battery;
                    if kind == Kind::Battery {
                        self.metrics.read_controls();
                    }
                    self.metrics.begin_details()
                }
                Some(key) => self.remotes.request_details(&key, self.cfg.top_processes as usize),
            }
            self.render_popup(true);
        }
    }

    /// Insertion slot (0..=visible count) whose boundary is nearest to bar-client x.
    fn drop_slot(&self, x: i32, y: i32) -> usize {
        if self.taskbar.as_ref().map_or(false, |t| t.vertical()) {
            return self.drop_slot_vertical(x, y);
        }
        let mut best = 0usize;
        let mut best_d = i32::MAX;
        for (k, (_, _, x0, ..)) in self.layout.iter().enumerate() {
            let d = (x - x0).abs();
            if d < best_d {
                best_d = d;
                best = k;
            }
        }
        if let Some((_, _, _, x1, ..)) = self.layout.last() {
            if (x - x1).abs() < best_d {
                best = self.layout.len();
            }
        }
        best
    }

    /// Vertical taskbar: the row under the pointer first (nearest row centre), then the boundary
    /// in that row nearest to x, so a widget can also be moved left / right within its row.
    fn drop_slot_vertical(&self, x: i32, y: i32) -> usize {
        if self.layout.is_empty() {
            return 0;
        }
        let row_p0 = self.layout.iter().map(|c| (c.2, c.3)).min_by_key(|(p0, p1)| (y - (p0 + p1) / 2).abs()).map(|(p0, _)| p0).unwrap_or(0);
        let row: Vec<(usize, &(usize, Kind, i32, i32, i32, i32))> = self.layout.iter().enumerate().filter(|(_, c)| c.2 == row_p0).collect();
        let mut best = row[0].0;
        let mut best_d = i32::MAX;
        for (k, c) in &row {
            let d = (x - c.4).abs();
            if d < best_d {
                best_d = d;
                best = *k;
            }
        }
        if let Some((k, c)) = row.last() {
            if (x - c.5).abs() < best_d {
                best = k + 1;
            }
        }
        best
    }

    /// Vertical taskbar: the insertion marker for `slot` as (x, y0, y1) in bar coords.
    fn slot_marker_vertical(&self, slot: usize, gap: i32) -> Option<(i32, i32, i32)> {
        let (c, x) = match self.layout.get(slot) {
            Some(c) => (c, c.4),
            None => {
                let c = self.layout.last()?;
                (c, c.5)
            }
        };
        Some((x, c.2 + gap / 2, c.3 - gap / 2))
    }

    /// x of a slot boundary in bar-client coords.
    fn slot_x(&self, slot: usize, _gap: i32, _edge: i32, total: i32) -> i32 {
        match self.layout.get(slot) {
            // x0 already sits in the middle of the gap before the widget
            Some((_, _, x0, ..)) => (*x0).max(1),
            None => self.layout.last().map(|(_, _, _, x1, ..)| *x1).unwrap_or(total).min(total - 2),
        }
    }

    fn drag_start(&mut self, x: i32, y: i32) {
        let Some((i, ..)) = self.widget_at(x, y) else { return };
        self.drag = Some(Drag { widget: i, start_x: x, start_y: y, cur_x: x, cur_y: y, active: false });
        unsafe {
            SetCapture(self.bar);
        }
    }

    fn drag_move(&mut self, x: i32, y: i32) {
        let threshold = self.theme().s(6.0);
        let Some(d) = self.drag.as_mut() else { return };
        d.cur_x = x;
        d.cur_y = y;
        // either direction counts: on a vertical taskbar a widget may move within its row
        if !d.active && ((x - d.start_x).abs() >= threshold || (y - d.start_y).abs() >= threshold) {
            d.active = true;
            self.popup.hide("drag");
        }
        if d.active {
            self.render();
        }
    }

    /// Button released: finish a drag (reorder) or treat it as a click.
    fn drag_end(&mut self, x: i32, y: i32) {
        unsafe {
            let _ = ReleaseCapture();
        }
        let Some(d) = self.drag.take() else { return };
        if !d.active {
            self.click(x, y);
            return;
        }
        let slot = self.drop_slot(x, y);
        let from = d.widget;
        let to = match self.layout.get(slot) {
            Some((i, ..)) => *i,
            None => self.widgets.len(),
        };
        if to != from && to != from + 1 && from < self.cfg.widgets.len() {
            let name = self.cfg.widgets.remove(from);
            let insert_at = if to > from { to - 1 } else { to };
            self.cfg.widgets.insert(insert_at.min(self.cfg.widgets.len()), name);
            self.cfg.save();
            self.widgets = widgets::build(&self.cfg.widgets);
        }
        self.render();
    }

    /// floating mode: a shell event happened; check the z-order now and keep checking every 16 ms
    /// for a short while, since the taskbar is raised slightly after the event.
    fn shell_event(&mut self) {
        self.raise_bar();
        if self.zburst == 0 {
            unsafe {
                SetTimer(self.hidden, TIMER_ZBURST, 16, None);
            }
        }
        self.zburst = ZBURST_TICKS;
    }

    /// floating mode: put the strip back on top, but only when the taskbar actually covers it
    /// (an unconditional SetWindowPos would generate reorder events and feed the hook forever).
    fn raise_bar(&mut self) {
        if !self.floating || self.drag.is_some() || self.fullscreen_hidden {
            return;
        }
        let Some(tb) = self.taskbar.as_ref() else { return };
        unsafe {
            if IsWindow(self.bar).as_bool() && tb.covers(self.bar) {
                let _ = SetWindowPos(self.bar, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    fn reload(&mut self) {
        self.cfg = Config::load();
        let keys = remote_keys(&self.cfg);
        widgets::normalize(&mut self.cfg.widgets, &keys);
        let on = self.cfg.discovery;
        self.remotes.set_discovery(on);
        self.share = None;
        i18n::set_language(&self.cfg.language);
        self.widgets = widgets::build(&self.cfg.widgets);
        self.metrics = Metrics::new(&self.cfg.disk, self.cfg.top_processes as usize, &self.cfg.net_disabled, &self.cfg.disks_disabled);
        self.metrics.set_gpu_disabled(&self.cfg.gpu_disabled);
        self.metrics.proc_interval_ms = self.cfg.proc_update_ms;
        self.metrics.set_proc_filter(self.cfg.proc_show_system, self.cfg.proc_show_user);
        self.metrics.set_group_pe(self.cfg.group_pe_cores);
        self.apply_share();
        unsafe {
            SetTimer(self.hidden, TIMER_ID, self.cfg.update_ms.max(250), None);
        }
        log!("config reloaded");
    }

    fn shutdown(self) {
        unsafe {
            let _ = DestroyWindow(self.popup.hwnd);
            let _ = DestroyWindow(self.about.hwnd);
            if !self.charts.hwnd.is_invalid() {
                let _ = DestroyWindow(self.charts.hwnd);
            }
            if IsWindow(self.bar).as_bool() {
                let _ = DestroyWindow(self.bar);
            }
        }
        if let Some(tb) = &self.taskbar {
            tb.restore();
        }
    }
}

unsafe extern "system" fn shell_event_proc(
    _hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // object events for child objects (buttons, list items, the caret...) are noise
    if event >= EVENT_OBJECT_SHOW && id_object != OBJID_WINDOW.0 {
        return;
    }
    with_app(|app| app.shell_event());
}

unsafe extern "system" fn hidden_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            if wparam.0 == TIMER_UPDATE {
                unsafe {
                    let _ = KillTimer(hwnd, TIMER_UPDATE);
                }
                update::check_async(hwnd, false);
                return LRESULT(0);
            }
            if wparam.0 == TIMER_AGENT_HINT {
                unsafe {
                    let _ = KillTimer(hwnd, TIMER_AGENT_HINT);
                }
                agent_hint(hwnd);
                return LRESULT(0);
            }
            if wparam.0 == TIMER_ZORDER {
                with_app(|app| app.raise_bar());
                return LRESULT(0);
            }
            if wparam.0 == TIMER_ZBURST {
                with_app(|app| {
                    app.raise_bar();
                    app.zburst = app.zburst.saturating_sub(1);
                    if app.zburst == 0 {
                        unsafe {
                            let _ = KillTimer(app.hidden, TIMER_ZBURST);
                        }
                    }
                });
                return LRESULT(0);
            }
            with_app(|app| app.tick());
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // Windows is shutting down or restarting: stop sharing now, which tells the masters
        WM_ENDSESSION if wparam.0 != 0 => {
            with_app(|app| app.share = None);
            LRESULT(0)
        }
        update::WM_APP_UPDATE => {
            update_result(hwnd, wparam.0 == 1);
            LRESULT(0)
        }
        WM_APP_DNS_DONE => {
            // the elevated DNS command finished: show what is set now
            with_app(|app| {
                app.metrics.dns_busy = false;
                log!("dns: command finished, exit code {}", wparam.0);
                app.metrics.dns = metrics::dns::read(&app.metrics.net_iface);
                app.dns_at = Some(std::time::Instant::now());
                if app.popup.visible && app.popup.source.is_none() {
                    app.render_popup(false);
                }
            });
            LRESULT(0)
        }
        metrics::net::WM_APP_NET => {
            with_app(|app| {
                app.metrics.refresh_net();
                log!("net: interfaces changed, {} listed", app.metrics.net_ifaces.len());
                if app.popup.visible && app.popup.source.is_none() {
                    app.popup.relayout();
                    app.render_popup(false);
                }
            });
            LRESULT(0)
        }
        _ => {
            let created = with_app(|app| app.wm_taskbar_created).unwrap_or(0);
            if created != 0 && msg == created {
                log!("TaskbarCreated: explorer restarted, re-attaching");
                with_app(|app| {
                    app.detach_bar();
                    app.tick();
                });
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

unsafe extern "system" fn bar_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_RBUTTONUP => {
            show_menu();
            LRESULT(0)
        }
        // Do not let Explorer activate the taskbar (it would eat the click while our popup is foreground).
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            with_app(|app| app.drag_start(x, y));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if wparam.0 & 0x0001 != 0 {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                with_app(|app| app.drag_move(x, y));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            with_app(|app| app.drag_end(x, y));
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with_app(|app| {
                app.drag = None;
                app.render();
            });
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            open_taskmgr();
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn about_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            if wparam.0 & 0xFFFF == 0 {
                with_app(|app| app.about.hide());
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                with_app(|app| app.about.hide());
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            with_app(|app| app.about.click(x, y));
            LRESULT(0)
        }
        WM_SETCURSOR => {
            // hand over links, arrow elsewhere
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let link = with_app(|app| app.about.is_link_at(pt.x, pt.y)).unwrap_or(false);
            unsafe {
                let _ = SetCursor(LoadCursorW(None, if link { IDC_HAND } else { IDC_ARROW }).unwrap_or_default());
            }
            LRESULT(1)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The battery charts window: resizable, follows the mouse on the charts, Esc closes it.
unsafe extern "system" fn chart_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let xy = |l: LPARAM| ((l.0 & 0xFFFF) as i16 as i32, ((l.0 >> 16) & 0xFFFF) as i16 as i32);
    match msg {
        WM_PAINT => {
            if with_app(|app| app.paint_charts()).is_none() {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            with_app(|app| app.render_charts());
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = lparam.0 as *mut MINMAXINFO;
            if !mmi.is_null() {
                unsafe {
                    (*mmi).ptMinTrackSize = POINT { x: 520, y: 480 };
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            unsafe {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut tme);
            }
            let p = xy(lparam);
            with_app(|app| {
                if app.charts.mouse_at(Some(p)) {
                    app.charts.invalidate();
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| {
                if app.charts.mouse_at(None) {
                    app.charts.invalidate();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = xy(lparam);
            with_app(|app| {
                if let Some(a) = app.charts.click(x, y) {
                    app.popup_action(a);
                }
            });
            LRESULT(0)
        }
        WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
            unsafe {
                let _ = SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
            }
            LRESULT(1)
        }
        WM_KEYDOWN if wparam.0 == 0x1B => {
            with_app(|app| app.charts.hide());
            LRESULT(0)
        }
        WM_CLOSE => {
            with_app(|app| app.charts.hide());
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The popup's shadow window: nothing to handle, it never gets input.
unsafe extern "system" fn shadow_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn popup_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            // a row that can be dragged waits for the button to come up (a click) or the mouse
            // to move (a drag); everything else reacts at once
            let pressed = with_app(|app| {
                let action = app.popup.click(x, y);
                // a click outside the open text field ends its edit (keeping what was typed)
                let on_field = matches!(action, Some(popup::Action::EditFocus(_))) || matches!((&action, app.popup.edit.as_ref()), (Some(popup::Action::EditPingHost(s)), Some(e)) if *s == e.slot);
                if app.popup.edit.is_some() && !on_field {
                    app.edit_blur();
                    app.render_popup(false);
                }
                if app.popup.press(x, y) {
                    return true;
                }
                if let Some(action) = action {
                    app.popup_action(action);
                }
                false
            })
            .unwrap_or(false);
            if pressed {
                SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let action = with_app(|app| app.popup.release(x, y)).flatten();
            if let Some(released) = action {
                // outside with_app: losing the capture sends WM_CAPTURECHANGED right away
                let _ = ReleaseCapture();
                with_app(|app| match released {
                    Some(action) => app.popup_action(action),
                    None => app.render_popup(false),
                });
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with_app(|app| {
                if app.popup.cancel_press() {
                    app.render_popup(false);
                }
            });
            LRESULT(0)
        }
        WM_SETCURSOR => {
            // hand over the rows that react to a click, up-down arrows while a row is dragged
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(hwnd, &mut pt);
            if with_app(|app| app.popup.dragging()).unwrap_or(false) {
                if let Ok(c) = LoadCursorW(None, IDC_SIZENS) {
                    SetCursor(c);
                }
                return LRESULT(1);
            }
            let clickable = with_app(|app| app.popup.visible && app.popup.click_target(pt.x, pt.y)).unwrap_or(false);
            if clickable {
                if let Ok(c) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(c);
                }
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            // ask for WM_MOUSELEAVE so hover highlights go away when the mouse leaves
            let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut tme);
            with_app(|app| {
                if app.popup.visible && app.popup.mouse_move(x, y) {
                    app.render_popup(false);
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| {
                if app.popup.visible && app.popup.mouse_leave() {
                    app.render_popup(false);
                }
            });
            LRESULT(0)
        }
        WM_PAINT => {
            // the DWM-backed popup keeps no layered bitmap: repaint the last frame
            if with_app(|app| app.popup.paint()).is_none() {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        // the DWM-backed popup has a frame only to get the backdrop: no non-client area, no resizing
        WM_NCCALCSIZE if wparam.0 != 0 => LRESULT(0),
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_MOUSEWHEEL => {
            // a popup taller than the screen scrolls: three rows per notch
            let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
            with_app(|app| {
                let step = app.popup_theme().s(66.0);
                if app.popup.visible && app.popup.scroll_by(-delta * step / 120) {
                    app.render_popup(false);
                }
            });
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == popup::ANIM_TIMER => {
            // power-flow frames: only the band region is redrawn
            with_app(|app| app.popup.animate());
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == popup::COPY_TIMER || wparam.0 == popup::CHART_TIMER => {
            // copy flash frames; the render ends the timer when the flash is over
            with_app(|app| {
                if app.popup.visible {
                    app.render_popup(false);
                }
            });
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if wparam.0 & 0xFFFF == 0 {
                let other = HWND(lparam.0 as *mut _);
                let mut cls = [0u16; 64];
                let n = unsafe { GetClassNameW(other, &mut cls) } as usize;
                let reason = format!("deactivated by {:?} '{}'", other, String::from_utf16_lossy(&cls[..n]));
                with_app(|app| app.popup.hide(&reason));
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let editing = with_app(|app| app.popup.edit.is_some()).unwrap_or(false);
            if editing {
                // the text field has the keyboard: Esc ends the edit, not the popup
                with_app(|app| app.edit_key(wparam.0 as u32));
            } else if wparam.0 == 0x1B {
                with_app(|app| app.popup.hide("escape"));
            }
            LRESULT(0)
        }
        WM_CHAR => {
            with_app(|app| {
                if let Some(e) = app.popup.edit.as_mut() {
                    if let Some(c) = char::from_u32(wparam.0 as u32) {
                        if e.field().insert(c) == textfield::KeyResult::Changed {
                            app.popup.edit_touched();
                            app.render_popup(false);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == popup::EDIT_TIMER => {
            // caret blink
            with_app(|app| {
                if app.popup.visible && app.popup.edit.is_some() {
                    app.render_popup(false);
                }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn open_taskmgr() {
    let verb = wide("open");
    let file = wide("taskmgr.exe");
    unsafe {
        ShellExecuteW(None, pcwstr(&verb), pcwstr(&file), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

const MENU_WIDGET_BASE: usize = 100;
const MENU_LABELS: usize = 200;
const MENU_AUTOSTART: usize = 202;
const MENU_GROUP_PE: usize = 203;
const MENU_SPLIT_PE: usize = 204;
const MENU_METRIC_NAMES: usize = 205;
/// strip layout: MENU_LAYOUT_BASE + index in LAYOUTS
const MENU_LAYOUT_BASE: usize = 206;
const MENU_LABEL_PC: usize = 209;
/// vertical taskbar only: stretch one chart widget (+ CATALOG index)
const MENU_STRETCH_BASE: usize = 560;
/// per-module move: MENU_MOVE_BASE + module_index * 2 + (0 = left, 1 = right)
const MENU_MOVE_BASE: usize = 520;
const MENU_POS_RIGHT: usize = 210;
const MENU_POS_LEFT: usize = 211;
/// gap between machines: MENU_GAP_BASE + index in GROUP_GAPS
const MENU_GAP_BASE: usize = 212;
const MENU_THEME_AUTO: usize = 220;
const MENU_THEME_DARK: usize = 221;
const MENU_THEME_LIGHT: usize = 222;
/// popup background opacity: MENU_OPACITY_BASE + index in POPUP_OPACITY
const MENU_OPACITY_BASE: usize = 225;
const POPUP_OPACITY: [(&str, &str); 4] =
    [("more", "menu.opacity_more"), ("system", "menu.opacity_system"), ("less", "menu.opacity_less"), ("solid", "menu.opacity_solid")];
const MENU_INTERVAL_BASE: usize = 230;
/// process list refresh: MENU_PROC_INTERVAL_BASE + index in INTERVALS
const MENU_PROC_INTERVAL_BASE: usize = 240;
/// per-module colour: MENU_COLOR_BASE + module_index * 20 + entry
const MENU_COLOR_BASE: usize = 300;
const MENU_COLOR_STRIDE: usize = 20;
/// global accent: MENU_ACCENT_BASE + palette index
const MENU_ACCENT_BASE: usize = 450;
/// outline colour for the current (light or dark) strip: MENU_OUTLINE_BASE = the theme's grey,
/// then one entry per palette colour
const MENU_OUTLINE_BASE: usize = 660;
/// visual style: MENU_STYLE_BASE + index in style::STYLES
const MENU_STYLE_BASE: usize = 1900;
const MENU_FONT_BASE: usize = 470;
const MENU_CHART_BASE: usize = 480;
const MENU_TOP_BASE: usize = 490;
const MENU_BAR_BASE: usize = 500;
const MENU_NET_BYTES: usize = 510;
const MENU_NET_BITS: usize = 511;
const MENU_TEMP_CELSIUS: usize = 512;
const MENU_TEMP_FAHRENHEIT: usize = 513;
const MENU_NET_UPLOAD_FIRST: usize = 514;
const MENU_ANIM_AUTO: usize = 515;
const MENU_ANIM_ON: usize = 516;
const MENU_ANIM_OFF: usize = 517;
/// language: MENU_LANG_BASE = system language, then one entry per locale
const MENU_LANG_BASE: usize = 600;
/// Remote submenu: the discovery toggle, then one block of ids per listed agent
const MENU_REMOTE_DISCOVERY: usize = 700;
const MENU_REMOTE_SHARE: usize = 701;
/// opens the dialog that adds a machine discovery cannot reach (another network, a cloud VM)
const MENU_REMOTE_ADD: usize = 702;
/// + index in `BatteryView::ALL`: the battery widget's layout
const MENU_BATTERY_VIEW_BASE: usize = 540;
/// opens the agent quickstart page
const MENU_REMOTE_INSTALL: usize = 703;
const MENU_DISPLAY_BASE: usize = 1000;
const MENU_REMOTE_BASE: usize = 2000;
const MENU_REMOTE_STRIDE: usize = 200;
/// items inside an agent's block
const RM_CONNECT: usize = 0;
const RM_FORGET: usize = 1;
const RM_LEFT: usize = 2;
const RM_RIGHT: usize = 3;
const RM_WIDGET: usize = 10;
const RM_COLOR: usize = 40;
const RM_COLOR_STRIDE: usize = 16;
const RM_SPLIT_PE: usize = 4;
const RM_GROUP_PE: usize = 5;
const RM_LABELS: usize = 6;
/// opens the dialog that edits the machine's label
const RM_EDIT_LABEL: usize = 7;
/// opens the dialog that edits the machine's token
const RM_EDIT_TOKEN: usize = 8;
/// + index in `BatteryView::ALL`: the machine's battery widget layout
const RM_BATTERY_VIEW: usize = 160;
/// + CATALOG index: stretch that chart of the machine (vertical taskbar)
const RM_STRETCH: usize = 170;
/// the machine's layout: +0 follows the global one, then 1 + index in LAYOUTS
const RM_LAYOUT: usize = 190;
const _: () = assert!(RM_STRETCH + widgets::CATALOG.len() <= RM_LAYOUT && RM_LAYOUT + LAYOUTS.len() < MENU_REMOTE_STRIDE);
const TOP_COUNTS: &[u32] = &[5, 8, 10, 15, 20];
/// (config name, i18n key) of the strip layouts
const LAYOUTS: &[(&str, &str)] = &[("classic", "menu.layout_classic"), ("grouped", "menu.layout_grouped"), ("framed", "menu.layout_framed")];
const _: () = assert!(MENU_LAYOUT_BASE + LAYOUTS.len() <= MENU_LABEL_PC);
/// gap between the widgets of one machine in the grouped layout
const GROUPED_GAP_DIP: f32 = 3.0;
/// (DIP, i18n key) for the Gap between machines menu
const GROUP_GAPS: &[(u32, &str)] = &[(8, "menu.small"), (12, "menu.medium"), (18, "menu.large")];
const CHART_WIDTHS: &[(u32, &str)] = &[(24, "menu.extra_small"), (34, "menu.small"), (48, "menu.medium"), (64, "menu.large"), (96, "menu.extra_large")];
const FONT_SIZES: &[(f32, &str)] = &[(0.85, "menu.small"), (1.0, "menu.normal"), (1.15, "menu.large"), (1.3, "menu.extra_large")];
/// colour submenu entries before the palette
const COLOR_MODES: &[(&str, &str)] = &[("accent", "menu.accent"), ("utilization", "menu.by_utilisation"), ("mono", "menu.monochrome")];

fn module_key(k: Kind) -> &'static str {
    match k {
        Kind::Cpu => "cpu",
        Kind::Gpu => "gpu",
        Kind::Npu => "npu",
        Kind::Mem => "mem",
        Kind::Disk => "disk",
        Kind::Net => "net",
        Kind::Battery => "battery",
    }
}

/// Colour submenu for one module: modes first, then the palette.
unsafe fn color_submenu(cfg: &Config, mi: usize, kind: Kind, dpi: u32) -> Option<HMENU> {
    unsafe {
        let sub = CreatePopupMenu().ok()?;
        let current = cfg.colors.get(module_key(kind)).map(String::as_str).unwrap_or("accent");
        let base = MENU_COLOR_BASE + mi * MENU_COLOR_STRIDE;
        color_entries(sub, base, current, cfg, dpi);
        Some(sub)
    }
}

/// Body of a colour submenu: the modes (the accent one showing the current accent colour),
/// a separator, then the palette with a swatch per entry.
unsafe fn color_entries(sub: HMENU, base: usize, current: &str, cfg: &Config, dpi: u32) {
    unsafe {
        for (i, (name, title)) in COLOR_MODES.iter().enumerate() {
            let color = if *name == "accent" { palette_color(&cfg.accent, widgets::BLUE) } else { None };
            menu_color_item(sub, base + i, &t(title), current == *name, color, dpi);
        }
        let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
        for (i, (name, title, c)) in widgets::PALETTE.iter().enumerate() {
            menu_color_item(sub, base + COLOR_MODES.len() + i, &t(title), current == *name, palette_color(name, *c), dpi);
        }
    }
}
const INTERVALS: &[(u32, &str)] = &[(500, "0.5 s"), (1000, "1 s"), (2000, "2 s"), (5000, "5 s")];

/// Remote submenu: discovery toggle, then one submenu per machine (configured or heard).
unsafe fn remote_menu(cfg: &Config, entries: &[RemoteEntry], dpi: u32, vertical: bool) -> Option<HMENU> {
    unsafe {
        let rm = CreatePopupMenu().ok()?;
        menu_item(rm, MENU_REMOTE_DISCOVERY, &t("menu.discovery"), cfg.discovery);
        menu_item(rm, MENU_REMOTE_SHARE, &t("menu.share"), cfg.share);
        menu_item(rm, MENU_REMOTE_ADD, &t("menu.add_address"), false);
        menu_item(rm, MENU_REMOTE_INSTALL, &t("menu.install_agent"), false);
        let _ = AppendMenuW(rm, MF_SEPARATOR, 0, PCWSTR::null());
        if entries.is_empty() {
            let txt = wide(&t(if cfg.discovery { "menu.no_agents" } else { "menu.discovery_off" }));
            let _ = AppendMenuW(rm, MF_STRING | MF_GRAYED, 0, pcwstr(&txt));
            return Some(rm);
        }
        for (ei, e) in entries.iter().enumerate() {
            let base = MENU_REMOTE_BASE + ei * MENU_REMOTE_STRIDE;
            let sub = CreatePopupMenu().ok()?;
            match &e.key {
                None => menu_item(sub, base + RM_CONNECT, &t("menu.connect"), false),
                Some(key) => {
                    menu_item(sub, base + RM_CONNECT, &t("menu.connected"), e.enabled);
                    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
                    let rc = cfg.remotes.get(key);
                    for (mi, kind) in widgets::MODULES.iter().enumerate() {
                        let feed = match kind {
                            Kind::Gpu => e.has.iter().any(|h| h == "gpu"),
                            // agents report no accelerators
                            Kind::Npu => false,
                            Kind::Battery => e.has.iter().any(|h| h == "battery"),
                            _ => true,
                        };
                        if !feed {
                            continue;
                        }
                        let ms = CreatePopupMenu().ok()?;
                        for (i, (k, name, title)) in widgets::CATALOG.iter().enumerate() {
                            if k != kind {
                                continue;
                            }
                            let full = format!("{key}/{name}");
                            let on = cfg.widgets.iter().any(|w| *w == full);
                            menu_item(ms, base + RM_WIDGET + i, &t(title), on);
                            if vertical && on && widgets::is_chart(name) {
                                menu_item(ms, base + RM_STRETCH + i, &t("menu.stretch_chart"), cfg.stretched.iter().any(|w| *w == full));
                            }
                        }
                        if *kind != Kind::Battery {
                            let _ = AppendMenuW(ms, MF_SEPARATOR, 0, PCWSTR::null());
                            let cs = CreatePopupMenu().ok()?;
                            let current = rc.and_then(|r| r.colors.get(module_key(*kind))).map(String::as_str).unwrap_or("accent");
                            let cb = base + RM_COLOR + mi * RM_COLOR_STRIDE;
                            color_entries(cs, cb, current, cfg, dpi);
                            menu_submenu(ms, cs, &t("menu.colour"));
                        } else {
                            let current = widgets::BatteryView::parse(rc.map_or("horizontal", |r| r.battery_view.as_str()));
                            let vs = CreatePopupMenu().ok()?;
                            for (i, (v, _, title)) in widgets::BatteryView::ALL.iter().enumerate() {
                                menu_item(vs, base + RM_BATTERY_VIEW + i, &t(title), *v == current);
                            }
                            menu_submenu(ms, vs, &t("menu.battery_view"));
                        }
                        if *kind == Kind::Cpu && e.splittable {
                            // one divider setting for P / E boundaries, clusters and sockets
                            menu_item(ms, base + RM_SPLIT_PE, &t(if e.hybrid { "menu.show_pe_splitter" } else { "menu.show_splitter" }), rc.map_or(true, |r| r.split_pe));
                        }
                        if *kind == Kind::Cpu && e.hybrid {
                            menu_item(ms, base + RM_GROUP_PE, &t("menu.group_pe_cores"), rc.map_or(false, |r| r.group_pe));
                        }
                        let on = cfg.widgets.iter().any(|w| widgets::split_name(w).0 == key && widgets::CATALOG.iter().any(|(k2, n, _)| k2 == kind && widgets::split_name(w).1 == *n));
                        let title = if on { format!("{}  \u{2022}", kind.title()) } else { kind.title() };
                        menu_submenu(sub, ms, &title);
                    }
                    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
                    menu_item(sub, base + RM_LABELS, &t("menu.labels"), rc.map_or(true, |r| r.labels));
                    let ls = CreatePopupMenu().ok()?;
                    let current = rc.map_or("", |r| r.layout.as_str());
                    for (i, (name, title)) in [("", "menu.layout_follow")].iter().chain(LAYOUTS).enumerate() {
                        menu_item(ls, base + RM_LAYOUT + i, &t(title), current == *name);
                    }
                    menu_submenu_ex(sub, ls, &t("menu.layout"), !vertical);
                    menu_item(sub, base + RM_EDIT_LABEL, &t("menu.edit_label"), false);
                    menu_item(sub, base + RM_EDIT_TOKEN, &t("menu.edit_token"), false);
                    menu_item(sub, base + RM_LEFT, &t("menu.move_left"), false);
                    menu_item(sub, base + RM_RIGHT, &t("menu.move_right"), false);
                    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
                    menu_item(sub, base + RM_FORGET, &t("menu.forget"), false);
                }
            }
            let mut title = e.name.clone();
            if !e.os.is_empty() {
                title.push_str(&format!("  {} {}", e.os, e.arch));
            }
            if let Some((c, m)) = e.load {
                title.push_str(&format!("  {:.0}% \u{00B7} {:.0}%", c * 100.0, m * 100.0));
            }
            if !e.state.is_empty() {
                title.push_str(&format!("  ({})", e.state));
            }
            menu_submenu(rm, sub, &title);
            if e.online {
                if let Some(bmp) = menu::dot(Color::rgb(0x2E, 0xB8, 0x4F), dpi) {
                    menu::set_item_bitmap(rm, (GetMenuItemCount(rm) - 1) as u32, bmp);
                }
            }
        }
        Some(rm)
    }
}

unsafe fn menu_item(menu: HMENU, id: usize, text: &str, checked: bool) {
    let t = wide(text);
    let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
    let _ = unsafe { AppendMenuW(menu, flags, id, pcwstr(&t)) };
}

/// Checkable entry with a colour square in the check column instead of a tick.
unsafe fn menu_color_item(menu: HMENU, id: usize, text: &str, checked: bool, color: Option<Color>, dpi: u32) {
    unsafe {
        menu_item(menu, id, text, checked);
        if let Some(bmp) = color.and_then(|c| menu::swatch(c, dpi)) {
            let pos = GetMenuItemCount(menu) - 1;
            if pos >= 0 {
                menu::set_item_bitmap(menu, pos as u32, bmp);
            }
        }
    }
}

/// Palette entry -> the colour it stands for on this machine ("system" follows the accent).
fn palette_color(name: &str, fallback: Color) -> Option<Color> {
    Some(widgets::named_color(name).unwrap_or(fallback))
}

unsafe fn menu_submenu(menu: HMENU, sub: HMENU, text: &str) {
    unsafe { menu_submenu_ex(menu, sub, text, true) }
}

/// Submenu entry; `enabled = false` greys it out (module the machine cannot provide).
unsafe fn menu_submenu_ex(menu: HMENU, sub: HMENU, text: &str, enabled: bool) {
    let t = wide(text);
    let flags = if enabled { MF_POPUP } else { MF_POPUP | MF_GRAYED };
    let _ = unsafe { AppendMenuW(menu, flags, sub.0 as usize, pcwstr(&t)) };
}

/// Settings menu: one submenu per module with a checkable entry per widget type.
unsafe fn build_menu(st: &MenuState) -> Option<HMENU> {
    let MenuState { cfg, hybrid, splittable, gpu_ok, npu_ok, battery_ok, update, remotes, dpi, vertical, light, .. } = st;
    let (hybrid, splittable, gpu_ok, npu_ok, battery_ok, dpi, vertical, light) = (*hybrid, *splittable, *gpu_ok, *npu_ok, *battery_ok, *dpi, *vertical, *light);
    let update = update.as_deref();
    let remotes: &[RemoteEntry] = remotes;
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (mi, kind) in widgets::MODULES.iter().enumerate() {
            // most machines have no NPU: no entry at all rather than a greyed one
            if *kind == Kind::Npu && !npu_ok && !widgets::CATALOG.iter().any(|(k, n, _)| *k == Kind::Npu && cfg.widgets.iter().any(|w| w == n)) {
                continue;
            }
            let sub = CreatePopupMenu().ok()?;
            for (i, (k, name, title)) in widgets::CATALOG.iter().enumerate() {
                if k != kind {
                    continue;
                }
                let on = cfg.widgets.iter().any(|w| w == name);
                menu_item(sub, MENU_WIDGET_BASE + i, &t(title), on);
                if vertical && on && widgets::is_chart(name) {
                    menu_item(sub, MENU_STRETCH_BASE + i, &t("menu.stretch_chart"), cfg.stretched.iter().any(|w| w == name));
                }
            }
            if *kind != Kind::Battery {
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
                if let Some(cs) = color_submenu(cfg, mi, *kind, dpi) {
                    menu_submenu(sub, cs, &t("menu.colour"));
                }
            } else {
                let current = widgets::BatteryView::parse(&cfg.battery_view);
                let vs = CreatePopupMenu().ok()?;
                for (i, (v, _, title)) in widgets::BatteryView::ALL.iter().enumerate() {
                    menu_item(vs, MENU_BATTERY_VIEW_BASE + i, &t(title), *v == current);
                }
                menu_submenu(sub, vs, &t("menu.battery_view"));
            }
            if *kind == Kind::Cpu && splittable {
                menu_item(sub, MENU_SPLIT_PE, &t(if hybrid { "menu.show_pe_splitter" } else { "menu.show_splitter" }), cfg.split_pe_cores);
            }
            if *kind == Kind::Cpu && hybrid {
                menu_item(sub, MENU_GROUP_PE, &t("menu.group_pe_cores"), cfg.group_pe_cores);
            }
            if *kind == Kind::Net {
                let units = CreatePopupMenu().ok()?;
                menu_item(units, MENU_NET_BYTES, &t("menu.bytes_per_second"), cfg.net_unit != "bits");
                menu_item(units, MENU_NET_BITS, &t("menu.bits_per_second"), cfg.net_unit == "bits");
                menu_submenu(sub, units, &t("menu.speed_units"));
                menu_item(sub, MENU_NET_UPLOAD_FIRST, &t("menu.upload_first"), cfg.net_upload_first);
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            menu_item(sub, MENU_MOVE_BASE + mi * 2, &t("menu.move_left"), false);
            menu_item(sub, MENU_MOVE_BASE + mi * 2 + 1, &t("menu.move_right"), false);
            let enabled = widgets::CATALOG.iter().any(|(k, n, _)| k == kind && cfg.widgets.iter().any(|w| w == n));
            let available = match kind {
                Kind::Gpu => gpu_ok,
                Kind::Npu => npu_ok,
                Kind::Battery => battery_ok,
                _ => true,
            };
            let title = if !available {
                format!("{}  {}", kind.title(), t("menu.na"))
            } else if enabled {
                format!("{}  \u{2022}", kind.title())
            } else {
                kind.title().to_string()
            };
            menu_submenu_ex(menu, sub, &title, available);
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        if let Some(rm) = remote_menu(cfg, remotes, dpi, vertical) {
            let any = !cfg.remotes.is_empty();
            menu_submenu(menu, rm, &if any { format!("{}  \u{2022}", t("menu.remote")) } else { t("menu.remote") });
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        // appearance and behaviour in one submenu
        let settings = CreatePopupMenu().ok()?;
        menu_item(settings, MENU_LABELS, &t("menu.labels"), cfg.labels);
        menu_item(settings, MENU_METRIC_NAMES, &t("menu.metric_names"), cfg.metric_names);

        let layout = CreatePopupMenu().ok()?;
        let current = LAYOUTS.iter().find(|l| l.0 == cfg.strip_layout).map_or("classic", |l| l.0);
        for (i, (name, title)) in LAYOUTS.iter().enumerate() {
            menu_item(layout, MENU_LAYOUT_BASE + i, &t(title), current == *name);
        }
        let _ = AppendMenuW(layout, MF_SEPARATOR, 0, PCWSTR::null());
        menu_item(layout, MENU_LABEL_PC, &t("menu.label_this_pc"), false);
        let gaps = CreatePopupMenu().ok()?;
        for (i, (g, title)) in GROUP_GAPS.iter().enumerate() {
            menu_item(gaps, MENU_GAP_BASE + i, &t(title), cfg.group_gap == *g);
        }
        menu_submenu(layout, gaps, &t("menu.group_gap"));
        menu_submenu_ex(settings, layout, &t("menu.layout"), !vertical);

        let accent = CreatePopupMenu().ok()?;
        for (i, (name, title, c)) in widgets::PALETTE.iter().enumerate() {
            menu_color_item(accent, MENU_ACCENT_BASE + i, &t(title), cfg.accent == *name, palette_color(name, *c), dpi);
        }
        menu_submenu(settings, accent, &t("menu.accent_colour"));

        // the strip's current look (light or dark taskbar) gets its own outline colour
        let outline = CreatePopupMenu().ok()?;
        let current = if light { &cfg.outline_light } else { &cfg.outline_dark };
        menu_item(outline, MENU_OUTLINE_BASE, &t("menu.outline_default"), current.is_empty());
        for (i, (name, title, c)) in widgets::PALETTE.iter().enumerate().skip(1) {
            menu_color_item(outline, MENU_OUTLINE_BASE + i, &t(title), current == name, Some(*c), dpi);
        }
        menu_submenu(settings, outline, &t("menu.outline_colour"));

        let font = CreatePopupMenu().ok()?;
        for (i, (scale, title)) in FONT_SIZES.iter().enumerate() {
            menu_item(font, MENU_FONT_BASE + i, &t(title), (cfg.font_scale - scale).abs() < 0.01);
        }
        menu_submenu(settings, font, &t("menu.font_size"));

        let chart = CreatePopupMenu().ok()?;
        for (i, (w, title)) in CHART_WIDTHS.iter().enumerate() {
            menu_item(chart, MENU_CHART_BASE + i, &t(title), cfg.chart_width == *w);
        }
        menu_submenu(settings, chart, &t("menu.chart_width"));

        let bars = CreatePopupMenu().ok()?;
        for (i, (name, _, title)) in widgets::BAR_WIDTHS.iter().enumerate() {
            menu_item(bars, MENU_BAR_BASE + i, &t(title), cfg.bar_width == *name);
        }
        menu_submenu(settings, bars, &t("menu.bar_width"));

        let top = CreatePopupMenu().ok()?;
        for (i, n) in TOP_COUNTS.iter().enumerate() {
            menu_item(top, MENU_TOP_BASE + i, &n.to_string(), cfg.top_processes == *n);
        }
        menu_submenu(settings, top, &t("menu.top_processes"));

        let pos = CreatePopupMenu().ok()?;
        menu_item(pos, MENU_POS_RIGHT, &t("menu.pos_right"), cfg.position != "left");
        menu_item(pos, MENU_POS_LEFT, &t("menu.pos_left"), cfg.position == "left");
        menu_submenu(settings, pos, &t("menu.position"));
        let displays = CreatePopupMenu().ok()?;
        menu_item(displays, MENU_DISPLAY_BASE, &t("menu.primary_display"), cfg.monitor.is_empty());
        for (i, display) in st.displays.iter().enumerate() {
            menu_item(displays, MENU_DISPLAY_BASE + 1 + i, &display.label.replace('&', "&&"), cfg.monitor == display.id);
        }
        menu_submenu(menu, displays, &t("menu.display"));

        let interval = CreatePopupMenu().ok()?;
        for (i, (ms, title)) in INTERVALS.iter().enumerate() {
            menu_item(interval, MENU_INTERVAL_BASE + i, title, cfg.update_ms == *ms);
        }
        menu_submenu(settings, interval, &t("menu.update_interval"));

        let proc_interval = CreatePopupMenu().ok()?;
        for (i, (ms, title)) in INTERVALS.iter().enumerate() {
            menu_item(proc_interval, MENU_PROC_INTERVAL_BASE + i, title, cfg.proc_update_ms == *ms);
        }
        menu_submenu(settings, proc_interval, &t("menu.proc_interval"));

        let theme = CreatePopupMenu().ok()?;
        menu_item(theme, MENU_THEME_AUTO, &t("menu.theme_auto"), cfg.theme == "auto");
        menu_item(theme, MENU_THEME_DARK, &t("menu.theme_dark"), cfg.theme == "dark");
        menu_item(theme, MENU_THEME_LIGHT, &t("menu.theme_light"), cfg.theme == "light");
        menu_submenu(settings, theme, &t("menu.theme"));

        let styles = CreatePopupMenu().ok()?;
        for (i, (value, key)) in style::STYLES.iter().enumerate() {
            menu_item(styles, MENU_STYLE_BASE + i, &t(key), style::Style::from_config(&cfg.style) == style::Style::from_config(value));
        }
        menu_submenu(settings, styles, &t("menu.style"));

        let opacity = CreatePopupMenu().ok()?;
        for (i, (value, key)) in POPUP_OPACITY.iter().enumerate() {
            menu_item(opacity, MENU_OPACITY_BASE + i, &t(key), cfg.popup_opacity == *value);
        }
        menu_submenu(settings, opacity, &t("menu.popup_opacity"));
        let temps = CreatePopupMenu().ok()?;
        menu_item(temps, MENU_TEMP_CELSIUS, &t("menu.celsius"), cfg.temp_unit != "fahrenheit");
        menu_item(temps, MENU_TEMP_FAHRENHEIT, &t("menu.fahrenheit"), cfg.temp_unit == "fahrenheit");
        menu_submenu(settings, temps, &t("menu.temp_units"));
        let anim = CreatePopupMenu().ok()?;
        let mode = cfg.animation_mode.as_str();
        let windows_on = util::animations_enabled();
        let auto_label = format!("{}  ({})", t("menu.anim_auto"), t(if windows_on { "menu.anim_windows_on" } else { "menu.anim_windows_off" }));
        menu_item(anim, MENU_ANIM_AUTO, &auto_label, mode != "on" && mode != "off");
        menu_item(anim, MENU_ANIM_ON, &t("menu.anim_on"), mode == "on");
        menu_item(anim, MENU_ANIM_OFF, &t("menu.anim_off"), mode == "off");
        menu_submenu(settings, anim, &t("menu.animations"));

        let lang = CreatePopupMenu().ok()?;
        menu_item(lang, MENU_LANG_BASE, &t("menu.lang_system"), cfg.language == "auto");
        let _ = AppendMenuW(lang, MF_SEPARATOR, 0, PCWSTR::null());
        for (i, (code, name, _)) in i18n::LOCALES.iter().enumerate() {
            menu_item(lang, MENU_LANG_BASE + 1 + i, name, cfg.language == *code);
        }
        menu_submenu(settings, lang, &t("menu.language"));
        menu_submenu(menu, settings, &t("menu.settings"));

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        menu_item(menu, MENU_AUTOSTART, &t("menu.start_with_windows"), util::autostart_enabled());
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        menu_item(menu, MENU_TASKMGR, &t("menu.task_manager"), false);
        menu_item(menu, MENU_CONFIG, &t("menu.open_config"), false);
        menu_item(menu, MENU_RELOAD, &t("menu.reload_config"), false);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        menu_item(menu, MENU_ABOUT, &t("menu.about"), false);
        match update {
            Some(v) => menu_item(menu, MENU_GET_UPDATE, &i18n::tf("menu.update_available", &[("v", v)]), false),
            None => menu_item(menu, MENU_CHECK_UPDATE, &t("menu.check_updates"), false),
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        menu_item(menu, MENU_EXIT, &t("menu.exit"), false);
        Some(menu)
    }
}

/// Add `item` to the list when absent, remove it when present.
fn toggle(list: &mut Vec<String>, item: String) {
    if let Some(i) = list.iter().position(|s| *s == item) {
        list.remove(i);
    } else {
        list.push(item);
    }
}

fn open_url(url: &str) {
    let verb = wide("open");
    let u = wide(url);
    unsafe {
        ShellExecuteW(None, pcwstr(&verb), pcwstr(&u), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Once, from the second start while no other machine is connected: offer the page that tells
/// how to put the agent on other computers.
fn agent_hint(hidden: HWND) {
    let ask = with_app(|app| {
        let ask = !app.cfg.agent_hint_shown && app.cfg.remotes.is_empty();
        if ask {
            app.cfg.agent_hint_shown = true;
            app.cfg.save();
        }
        ask
    })
    .unwrap_or(false);
    if !ask {
        return;
    }
    let title = wide(&t("dialog.agents_title"));
    let text = wide(&t("dialog.agents_text"));
    let r = unsafe { MessageBoxW(hidden, pcwstr(&text), pcwstr(&title), MB_YESNO | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND) };
    if r == IDYES {
        open_url(AGENT_DOCS_URL);
    }
}

/// A finished update check: remember a newer release for the menu; after a manual check also
/// tell the user what was found.
fn update_result(hidden: HWND, manual: bool) {
    let Some(result) = update::take_result() else { return };
    let current = about::VERSION;
    let newer = match &result {
        Ok(v) if update::is_newer(v, current) => Some(v.clone()),
        _ => None,
    };
    match &result {
        Ok(v) => log!("update check: latest {v}, running {current}"),
        Err(e) => log!("update check failed: {e}"),
    }
    with_app(|app| app.update_available = newer.clone());
    if !manual {
        return;
    }
    let title = wide(&t("update.title"));
    let (text, style) = match (&result, &newer) {
        (Ok(_), Some(v)) => (i18n::tf("update.available", &[("v", v), ("cur", current)]), MB_YESNO | MB_ICONQUESTION),
        (Ok(_), None) => (i18n::tf("update.latest", &[("v", current)]), MB_OK | MB_ICONINFORMATION),
        (Err(e), _) => (i18n::tf("update.failed", &[("err", e)]), MB_OK | MB_ICONERROR),
    };
    let text_w = wide(&text);
    let r = unsafe { MessageBoxW(hidden, pcwstr(&text_w), pcwstr(&title), style | MB_TOPMOST) };
    if newer.is_some() && r == IDYES {
        open_url(update::RELEASES_URL);
    }
}

/// Everything the menu builder needs, snapshotted from the app so no borrow is held while
/// the menu runs its modal loop.
struct MenuState {
    hidden: HWND,
    cfg: Config,
    hybrid: bool,
    splittable: bool,
    gpu_ok: bool,
    npu_ok: bool,
    battery_ok: bool,
    update: Option<String>,
    remotes: Vec<RemoteEntry>,
    displays: Vec<taskbar::DisplayTaskbar>,
    dpi: u32,
    /// the taskbar is docked at a side: the vertical-layout items are shown
    vertical: bool,
    /// the strip is drawn for a light taskbar: the outline colour item edits `outline_light`
    light: bool,
    /// where the menu opens and which corner of it sits there (see `App::menu_anchor`)
    anchor: POINT,
    align: TRACK_POPUP_MENU_FLAGS,
}

/// Snapshot for the menu. `fresh` re-reads the remote list; a refresh while the menu is open
/// keeps the list the open menu was built from so the ids stay valid.
fn menu_state(fresh: bool) -> Option<MenuState> {
    with_app(|app| {
        let remotes = if fresh { app.remote_entries() } else { app.menu_remote.clone() };
        app.menu_remote = remotes.clone();
        if fresh { app.menu_displays = taskbar::displays(); }
        MenuState {
            hidden: app.hidden,
            cfg: app.cfg.clone(),
            hybrid: app.metrics.cpu_hybrid(),
            splittable: app.metrics.cpu_breaks().iter().any(|b| *b),
            gpu_ok: app.metrics.gpu_available,
            npu_ok: app.metrics.npu_available,
            battery_ok: app.metrics.battery_available,
            update: app.update_available.clone(),
            remotes,
            displays: app.menu_displays.clone(),
            dpi: app.taskbar.as_ref().map(|t| t.dpi()).or_else(|| util::dpi_for_window(app.hidden)).unwrap_or(96),
            vertical: app.taskbar.as_ref().map_or(false, |t| t.vertical()),
            light: app.strip_light(),
            anchor: app.menu_anchor().0,
            align: app.menu_anchor().1,
        }
    })
}

/// Commands that change a setting and keep the menu open; the rest close it.
fn menu_sticky(id: u32) -> bool {
    let id = id as usize;
    match id {
        MENU_EXIT | MENU_CONFIG | MENU_RELOAD | MENU_TASKMGR | MENU_ABOUT | MENU_CHECK_UPDATE | MENU_GET_UPDATE | MENU_REMOTE_ADD | MENU_REMOTE_INSTALL | MENU_LABEL_PC => false,
        // the Display entries (not the whole range up to the remote machines: the style menu
        // at MENU_STYLE_BASE stays open like the other settings)
        c if (MENU_DISPLAY_BASE..MENU_DISPLAY_BASE + 100).contains(&c) => false,
        c if c >= MENU_REMOTE_BASE => !matches!((c - MENU_REMOTE_BASE) % MENU_REMOTE_STRIDE, RM_CONNECT | RM_FORGET | RM_EDIT_LABEL | RM_EDIT_TOKEN),
        _ => true,
    }
}

fn menu_rebuild() -> Option<HMENU> {
    let st = menu_state(false)?;
    unsafe { build_menu(&st) }
}

fn menu_command(cmd: u32) {
    match cmd as usize {
        0 => {}
        MENU_EXIT => unsafe { PostQuitMessage(0) },
        MENU_TASKMGR => open_taskmgr(),
        MENU_CONFIG => {
            let verb = wide("open");
            let path = wide(&Config::path().to_string_lossy());
            unsafe {
                ShellExecuteW(None, pcwstr(&verb), pcwstr(&path), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
            }
        }
        MENU_ABOUT => {
            with_app(|app| {
                app.popup.hide("about");
                let theme = app.popup_theme();
                let light = app.is_light();
                app.about.show(&theme, light);
            });
        }
        MENU_RELOAD => {
            with_app(|app| app.reload());
        }
        MENU_CHECK_UPDATE => {
            if let Some(hidden) = with_app(|app| app.hidden) {
                update::check_async(hidden, true);
            }
        }
        MENU_GET_UPDATE => open_url(update::RELEASES_URL),
        MENU_AUTOSTART => {
            let enable = !util::autostart_enabled();
            if !util::set_autostart(enable) {
                log!("autostart change failed");
            }
        }
        // the dialogs run their own message loop: outside `with_app`, so the strip keeps ticking
        MENU_REMOTE_ADD => add_remote_by_address(),
        MENU_REMOTE_INSTALL => open_url(AGENT_DOCS_URL),
        MENU_LABEL_PC => edit_label(None),
        c if c >= MENU_REMOTE_BASE && (c - MENU_REMOTE_BASE) % MENU_REMOTE_STRIDE == RM_EDIT_LABEL => {
            edit_label(Some((c - MENU_REMOTE_BASE) / MENU_REMOTE_STRIDE));
        }
        c if c >= MENU_REMOTE_BASE && (c - MENU_REMOTE_BASE) % MENU_REMOTE_STRIDE == RM_EDIT_TOKEN => {
            remote_token((c - MENU_REMOTE_BASE) / MENU_REMOTE_STRIDE);
        }
        // a machine only heard so far: its token first (the installer gives agents one)
        c if c >= MENU_REMOTE_BASE
            && (c - MENU_REMOTE_BASE) % MENU_REMOTE_STRIDE == RM_CONNECT
            && with_app(|app| app.menu_remote.get((c - MENU_REMOTE_BASE) / MENU_REMOTE_STRIDE).map_or(false, |e| e.key.is_none())).unwrap_or(false) =>
        {
            remote_token((c - MENU_REMOTE_BASE) / MENU_REMOTE_STRIDE);
        }
        other => {
            with_app(|app| app.apply_menu(other));
        }
    }
}

/// Longest label the dialog accepts.
const LABEL_MAX: usize = widgets::LABEL_MAX;

use remote::default_label;

/// Where a dialog opened from the menu goes: the strip's DPI and the point just above the strip,
/// under the pointer.
fn dialog_anchor(app: &App) -> (u32, POINT) {
    let dpi = app.taskbar.as_ref().map(|t| t.dpi()).unwrap_or(96);
    let mut pt = POINT::default();
    let mut bar = RECT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
        let _ = GetWindowRect(app.bar, &mut bar);
    }
    (dpi, POINT { x: pt.x, y: bar.top.min(pt.y) })
}

/// Longest address and token the Add by address dialog takes.
const ADDRESS_MAX: usize = 270;
const TOKEN_MAX: usize = 200;

/// Add a machine by its address, for agents whose beacons do not reach this PC (another
/// subnet, a VPN, a cloud VM): ask for the address, then for its token. The machine is
/// connected at once with a CPU history and a memory percentage; its id and name come with the
/// agent's first answer (see `Remotes::poll`).
fn add_remote_by_address() {
    let Some((dpi, above)) = with_app(|app| {
        app.popup.hide("add remote");
        dialog_anchor(app)
    }) else {
        return;
    };
    let mut typed = String::new();
    let address = loop {
        let text = input::prompt(&t("dialog.address_title"), &t("dialog.address_prompt"), &typed, ADDRESS_MAX, dpi, above, &t("dialog.ok"), &t("dialog.cancel"));
        let Some(text) = text else { return };
        if let Some(a) = remote::normalize_address(&text) {
            break a;
        }
        if text.trim().is_empty() {
            return;
        }
        // not an address: ask again with what was typed
        typed = text;
    };
    let caption = tf("dialog.token_title", &[("address", &address)]);
    let Some(token) = input::prompt(&caption, &t("dialog.token_prompt"), "", TOKEN_MAX, dpi, above, &t("dialog.ok"), &t("dialog.cancel")) else {
        return;
    };
    let token = token.trim().to_string();
    with_app(|app| {
        let existing = app.cfg.remotes.iter().find(|(_, rc)| rc.address.eq_ignore_ascii_case(&address)).map(|(k, _)| k.clone());
        match existing {
            // already in the list: connect it with the token given
            Some(key) => {
                if let Some(rc) = app.cfg.remotes.get_mut(&key) {
                    rc.enabled = true;
                    rc.token = token;
                }
            }
            None => {
                let host = remote::address_host(&address).to_string();
                let key = remote::key_for(&host, &app.cfg.remotes);
                let label = default_label(&host);
                app.cfg.remotes.insert(key.clone(), config::RemoteCfg { name: host, address, enabled: true, label, token, ..Default::default() });
                widgets::toggle_widget(&mut app.cfg.widgets, &format!("{key}/cpu_line"));
                widgets::toggle_widget(&mut app.cfg.widgets, &format!("{key}/mem"));
            }
        }
        app.cfg.save();
        app.render();
    });
}

/// Ask for the token of the machine in entry `entry` of the Remote submenu: for a machine only
/// heard so far, then it is connected with it; for a configured one, a new token (the current
/// one in the box) that the link takes at once. Empty = the agent has no token.
fn remote_token(entry: usize) {
    let Some((e, current, dpi, above)) = with_app(|app| {
        app.popup.hide("token");
        let e = app.menu_remote.get(entry)?.clone();
        let current = e.key.as_ref().and_then(|k| app.cfg.remotes.get(k)).map(|rc| rc.token.clone()).unwrap_or_default();
        let (dpi, above) = dialog_anchor(app);
        Some((e, current, dpi, above))
    })
    .flatten() else {
        return;
    };
    let caption = tf("dialog.token_title", &[("address", &e.name)]);
    let Some(token) = input::prompt(&caption, &t("dialog.token_prompt"), &current, TOKEN_MAX, dpi, above, &t("dialog.ok"), &t("dialog.cancel")) else {
        return;
    };
    let token = token.trim().to_string();
    with_app(|app| {
        match &e.key {
            Some(key) => {
                if let Some(rc) = app.cfg.remotes.get_mut(key) {
                    rc.token = token;
                    rc.enabled = true;
                }
            }
            None => {
                // first connection: a config entry named after the machine, with the two charts
                // every agent can feed
                let key = remote::key_for(&e.name, &app.cfg.remotes);
                let label = default_label(&e.name);
                app.cfg.remotes.insert(key.clone(), config::RemoteCfg { id: e.id.clone(), name: e.name.clone(), address: e.address.clone(), enabled: true, label, token, ..Default::default() });
                widgets::toggle_widget(&mut app.cfg.widgets, &format!("{key}/cpu_line"));
                widgets::toggle_widget(&mut app.cfg.widgets, &format!("{key}/mem"));
            }
        }
        app.cfg.save();
        app.render();
    });
}

/// Ask for a new label for this PC (`None`) or the machine in entry `entry` of the Remote
/// submenu; an empty answer brings back the default one.
fn edit_label(entry: Option<usize>) {
    // the dialog's own background: the preview draws on it with matching colours
    let window = unsafe { windows::Win32::Graphics::Gdi::GetSysColor(windows::Win32::Graphics::Gdi::COLOR_WINDOW) };
    let bg = Color::rgb((window & 0xFF) as u8, ((window >> 8) & 0xFF) as u8, ((window >> 16) & 0xFF) as u8);
    let light = bg.r as u32 + bg.g as u32 + bg.b as u32 > 3 * 128;
    // the machine's key (`None` = this PC), name, label, whether labels show, grouped and framed preview and
    // the strip's theme for it
    let Some((key, name, current, shown, grouped, framed, theme, dpi, above)) = with_app(|app| {
        app.popup.hide("label");
        let (dpi, above) = dialog_anchor(app);
        let vertical = app.taskbar.as_ref().map_or(false, |t| t.vertical());
        let Some(entry) = entry else {
            let current = local_label(&app.cfg);
            let framed = !vertical && layout_of(&app.cfg, None) == "framed";
            return Some((None, std::env::var("COMPUTERNAME").unwrap_or_default(), current, None, true, framed, app.theme_for(light), dpi, above));
        };
        let key = app.menu_remote.get(entry)?.key.clone()?;
        let rc = app.cfg.remotes.get(&key)?;
        let current = if rc.label.is_empty() { default_label(&rc.name) } else { rc.label.clone() };
        let theme = remote_theme(&app.cfg, &app.theme_for(light), &key);
        let layout = if vertical { "classic" } else { layout_of(&app.cfg, Some(&key)) };
        let (grouped, framed) = (grouped_like(layout), layout == "framed");
        Some((Some(key), rc.name.clone(), current, Some(rc.labels), grouped, framed, theme, dpi, above))
    })
    .flatten() else {
        return;
    };
    let fallback = if key.is_none() { local_label(&Config::default()) } else { default_label(&name) };
    // CPU, memory and GPU charts as on the strip with the label typed, fed with made-up data
    // that drifts calmly
    let mut sim = PreviewSim::new();
    // drawn like the strip, on a transparent canvas, then laid over the dialog's background
    let mut strip = Canvas::new();
    let preview: input::PreviewFn = Box::new(move |c: &mut Canvas, w: i32, h: i32, text: &str, show: bool, advance: bool| {
        if advance {
            sim.step();
        }
        strip.resize(w.max(1), h.max(1));
        strip.clear();
        let mut t = theme.clone();
        let text = text.trim();
        t.label = Some(if text.is_empty() { fallback.clone() } else { text.chars().take(LABEL_MAX).collect() });
        t.labels = show || shown.is_none();
        let charts = [widgets::Line(Kind::Cpu), widgets::Line(Kind::Mem), widgets::Line(Kind::Gpu)];
        let lead = if grouped { widgets::label_width(&t) } else { 0 };
        let wt = ungroup(&t, grouped, framed, charts[0].tagged(&t, &sim.data));
        let gap = if framed { if wt.labels { t.s(1.0) } else { -1 } } else { t.s(if grouped { GROUPED_GAP_DIP } else { 6.0 }) };
        let total: i32 = lead + charts.iter().map(|wd| wd.width(&mut strip, &wt, &sim.data)).sum::<i32>() + gap * (charts.len() as i32 - 1);
        let mut x = ((w - total) / 2).max(0);
        if grouped {
            widgets::draw_label(&mut strip, x, (h - t.inner_h) / 2, &t, &t.label(Kind::Cpu));
            x += lead;
        }
        let left = x - if framed && wt.labels { t.s(1.0) } else { 0 };
        for (i, wd) in charts.iter().enumerate() {
            if framed && i > 0 {
                strip.fill_rect(x - gap - 1, (h - t.inner_h) / 2 + 1, 1, t.inner_h - 2, t.stroke());
            }
            wd.draw(&mut strip, x, (h - t.inner_h) / 2, &wt, &sim.data);
            x += wd.width(&mut strip, &wt, &sim.data) + gap;
        }
        if framed {
            strip.stroke_round_rect(left, (h - t.inner_h) / 2, x - gap - left, t.inner_h, t.stroke());
        }
        c.resize(w.max(1), h.max(1));
        c.clear();
        c.fill_rect(0, 0, w, h, bg);
        c.blit_rect(&strip, 0, 0, w, h, 0, 0);
    });
    let caption = tf("dialog.label_title", &[("name", &name)]);
    let extras = input::Extras { check: shown.map(|on| (t("menu.labels"), on)), preview: Some(preview) };
    let Some((text, show)) = input::prompt_ex(&caption, &t("dialog.label_prompt"), &current, LABEL_MAX, dpi, above, &t("dialog.ok"), &t("dialog.cancel"), extras) else {
        return;
    };
    with_app(|app| {
        let text = text.trim();
        match key {
            None => app.cfg.pc_label = text.chars().take(LABEL_MAX).collect(),
            Some(key) => {
                if let Some(rc) = app.cfg.remotes.get_mut(&key) {
                    rc.label = if text.is_empty() { default_label(&rc.name) } else { text.chars().take(LABEL_MAX).collect() };
                    rc.labels = show;
                }
            }
        }
        app.cfg.save();
        app.render();
    });
}

/// Made-up load for the label preview: CPU, memory and GPU each wander a little per step
/// (memory least), never jumping across the scale.
struct PreviewSim {
    data: metrics::MetricsData,
    seed: u64,
    cpu: f32,
    mem: f32,
    gpu: f32,
}

impl PreviewSim {
    fn new() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0x9E37_79B9, |d| d.as_nanos() as u64) | 1;
        let mut s = PreviewSim { data: Default::default(), seed, cpu: 0.25, mem: 0.55, gpu: 0.15 };
        // a full chart from the start
        for _ in 0..90 {
            s.step();
        }
        s
    }

    /// 0..1 from a xorshift
    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / (1u64 << 24) as f32
    }

    fn step(&mut self) {
        let (a, b, c) = (self.rand(), self.rand(), self.rand());
        self.cpu = (self.cpu + (a - 0.5) * 0.10).clamp(0.05, 0.85);
        self.mem = (self.mem + (b - 0.5) * 0.02).clamp(0.35, 0.75);
        self.gpu = (self.gpu + (c - 0.5) * 0.07).clamp(0.02, 0.70);
        let d = &mut self.data;
        d.cpu_total = self.cpu;
        d.mem.pct = self.mem;
        d.gpu = Some(self.gpu);
        metrics::push(&mut d.cpu_history, self.cpu);
        metrics::push(&mut d.mem_history, self.mem);
        metrics::push(&mut d.gpu_history, self.gpu);
    }
}

fn show_menu() {
    let Some(st) = menu_state(true) else { return };
    let cmd = unsafe {
        let Some(menu) = build_menu(&st) else {
            menu::free_bitmaps();
            return;
        };
        let _ = SetForegroundWindow(st.hidden);
        let r = menu::track(st.hidden, menu, st.anchor, st.align, menu_sticky, menu_command, menu_rebuild);
        let _ = PostMessageW(st.hidden, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        menu::free_bitmaps();
        r
    };
    menu_command(cmd);
}

/// longest ping target accepted (a DNS name is at most 253 characters, a label 63)
const PING_HOST_MAX: usize = 63;
/// longest text in one custom DNS field
const DNS_FIELD_MAX: usize = 100;
/// posted by the DNS thread when the elevated command is done (wparam = exit code)
const WM_APP_DNS_DONE: u32 = WM_APP + 0x78;

/// A host name or an IPv4 / IPv6 address, as far as its characters go; empty switches ping off.
fn ping_host_ok(s: &str) -> bool {
    s.is_empty() || (s.len() <= PING_HOST_MAX && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '%' | '_')))
}

impl App {
    /// A new ping target (slot 0 or 1) from the network popup's field: checked, saved and used
    /// at once. False (and nothing changed) when it is not a host name or address.
    fn apply_ping_host(&mut self, slot: u8, text: &str) -> bool {
        let host = text.trim().to_string();
        if !ping_host_ok(&host) {
            log!("ping host rejected: {host:?}");
            return false;
        }
        // the popup is open: probe the new target right away
        if slot == 0 {
            self.cfg.ping_host = host.clone();
            self.ping.set(true, &host);
            self.metrics.net_ping_host = host.clone();
            self.metrics.net_latency = None;
            self.metrics.net_jitter = None;
        } else {
            self.cfg.ping_host2 = host.clone();
            self.ping2.set(true, &host);
            self.metrics.net_ping_host2 = host.clone();
            self.metrics.net_latency2 = None;
            self.metrics.net_jitter2 = None;
        }
        self.cfg.save();
        log!("ping host {} -> {host:?}", slot + 1);
        true
    }

    /// Save the user's own DNS servers from the popup fields; None when one is not an IP
    /// address. Empty clears them.
    fn save_dns_custom(&mut self, text: &str) -> Option<Vec<std::net::IpAddr>> {
        let list = if text.trim().is_empty() { Vec::new() } else { metrics::dns::parse_servers(text)? };
        self.cfg.dns_custom = list.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        self.cfg.save();
        self.metrics.dns_custom = self.cfg.dns_custom.clone();
        log!("dns: custom servers saved: {:?}", self.cfg.dns_custom);
        Some(list)
    }

    /// Enter in the DNS fields: save, then apply (one UAC prompt) when there is anything to set.
    fn apply_dns_custom(&mut self, text: &str) -> bool {
        let Some(list) = self.save_dns_custom(text) else {
            log!("dns: custom servers rejected: {text:?}");
            return false;
        };
        if !list.is_empty() {
            self.apply_dns(Some(list));
        }
        true
    }

    /// A click outside the open edit: keep what was typed. Ping targets are saved and used when
    /// valid; DNS servers are saved without being applied (no surprise UAC prompt).
    fn edit_blur(&mut self) {
        let Some((slot, text)) = self.popup.edit.as_ref().map(|e| (e.slot, e.texts().join(", "))) else { return };
        if slot == 2 {
            if self.save_dns_custom(&text).is_none() {
                log!("dns: custom servers not saved (not IP addresses): {text:?}");
            }
        } else {
            let current = if slot == 0 { &self.cfg.ping_host } else { &self.cfg.ping_host2 };
            if text != *current {
                self.apply_ping_host(slot, &text);
            }
        }
        self.popup.end_edit();
    }

    /// Set the DNS servers of the active interface (None = automatic) through one elevated
    /// PowerShell command; a thread waits for it and posts WM_APP_DNS_DONE.
    fn apply_dns(&mut self, servers: Option<Vec<std::net::IpAddr>>) {
        let alias = self.metrics.dns.as_ref().map(|d| d.alias.clone()).unwrap_or_else(|| self.metrics.net_iface.clone());
        let Some(cmd) = metrics::dns::command(&alias, servers.as_deref()) else {
            log!("dns: no usable interface ({alias:?})");
            return;
        };
        log!("dns: {alias} -> {}", servers.as_ref().map_or("automatic".to_string(), |l| l.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ")));
        let Some(process) = metrics::dns::run_elevated(&cmd) else {
            return;
        };
        self.metrics.dns_busy = true;
        let hidden = self.hidden.0 as isize;
        let _ = std::thread::Builder::new().name("dns".into()).spawn(move || {
            let code = metrics::dns::wait_exit(process);
            unsafe {
                let _ = PostMessageW(HWND(hidden as *mut _), WM_APP_DNS_DONE, WPARAM(code as usize), LPARAM(0));
            }
        });
    }

    /// A key while a text field of the network popup is being edited.
    fn edit_key(&mut self, vk: u32) {
        use textfield::KeyResult;
        let ctrl = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) } < 0;
        let r = match self.popup.edit.as_mut() {
            None => return,
            // Tab / Shift+Tab: the other field
            Some(e) if vk == 0x09 => {
                if e.fields.len() < 2 {
                    return;
                }
                let back = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) } < 0;
                let n = e.fields.len();
                let next = if back { (e.focus + n - 1) % n } else { (e.focus + 1) % n };
                e.focus_on(next);
                KeyResult::Changed
            }
            // Ctrl+V: paste the clipboard's first line
            Some(e) if vk == 0x56 && ctrl => match util::get_clipboard() {
                Some(text) => e.field().paste(&text),
                None => KeyResult::Ignored,
            },
            Some(e) => e.field().key(vk, ctrl),
        };
        match r {
            KeyResult::Ignored => return,
            KeyResult::Changed => self.popup.edit_touched(),
            KeyResult::Cancel => self.popup.end_edit(),
            KeyResult::Commit(_) => {
                let slot = self.popup.edit.as_ref().map_or(0, |e| e.slot);
                let text = self.popup.edit.as_ref().map(|e| e.texts().join(", ")).unwrap_or_default();
                let ok = if slot == 2 { self.apply_dns_custom(&text) } else { self.apply_ping_host(slot, &text) };
                if ok {
                    self.popup.end_edit();
                } else if let Some(e) = self.popup.edit.as_mut() {
                    e.error = true;
                    e.since = std::time::Instant::now();
                }
            }
        }
        self.render_popup(false);
    }

    /// Apply a settings change from the context menu, persist it and redraw.
    /// A click on a toggling row in the popup: flip the item in the config, save, re-render.
    fn popup_action(&mut self, action: popup::Action) {
        match &action {
            popup::Action::OpenUri(uri) => {
                self.popup.hide("open settings");
                util::open_uri(uri);
                return;
            }
            popup::Action::EditPingHost(slot) => {
                // edited in place: the block becomes a text field
                if self.popup.edit.is_none() {
                    let (texts, max) = match slot {
                        0 => (vec![self.cfg.ping_host.clone()], PING_HOST_MAX),
                        1 => (vec![self.cfg.ping_host2.clone()], PING_HOST_MAX),
                        // custom DNS: preferred and alternate server, from the saved list
                        _ => {
                            let mut list: Vec<String> = self.cfg.dns_custom.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                            list.resize(2, String::new());
                            (list, DNS_FIELD_MAX)
                        }
                    };
                    self.popup.start_edit(*slot, &texts, max);
                    self.render_popup(false);
                }
                return;
            }
            popup::Action::EditFocus(i) => {
                if let Some(e) = self.popup.edit.as_mut() {
                    e.focus_on(*i as usize);
                }
                self.popup.edit_touched();
                self.render_popup(false);
                return;
            }
            popup::Action::DnsCustom => {
                match metrics::dns::parse_servers(&self.cfg.dns_custom) {
                    Some(list) => self.apply_dns(Some(list)),
                    None => self.popup.start_edit(2, &[String::new(), String::new()], DNS_FIELD_MAX),
                }
                self.render_popup(false);
                return;
            }
            popup::Action::Dns(i) => {
                let servers = if *i < 0 { None } else { metrics::dns::PRESETS.get(*i as usize).map(|p| p.servers.iter().filter_map(|s| s.parse().ok()).collect()) };
                if *i < 0 || servers.is_some() {
                    self.apply_dns(servers);
                    self.render_popup(false);
                }
                return;
            }
            popup::Action::KeepAwake(on) => {
                metrics::quick::set_keep_awake(*on);
                self.keep_awake = *on;
                self.metrics.data.keep_awake = *on;
                self.render_popup(false);
                return;
            }
            popup::Action::ScreenOff(on_ac, secs) => {
                metrics::quick::set_screen_timeout(*on_ac, *secs);
                self.metrics.data.screen_off = metrics::quick::screen_timeouts();
                self.render_popup(false);
                return;
            }
            popup::Action::Track => {
                // a click on a history chart: the charts in their own window, the popup steps back
                if self.popup.source.is_none() {
                    self.popup.hide("charts");
                    self.show_charts();
                }
                return;
            }
            popup::Action::BatteryRange(hours) => {
                self.cfg.battery_history_hours = *hours;
                self.cfg.save();
                self.render_popup(false);
                self.render_charts();
                return;
            }
            popup::Action::Copy(text) => {
                if util::set_clipboard(text) {
                    self.popup.flash_copied(text);
                    self.render_popup(false);
                } else {
                    util::log("clipboard: copy failed");
                }
                return;
            }
            popup::Action::GpuSort(by_vram) => {
                self.cfg.gpu_procs_by_vram = *by_vram;
                self.cfg.save();
                self.metrics.set_gpu_by_vram(*by_vram);
                self.popup.gpu_by_vram = *by_vram;
                self.render_popup(false);
                return;
            }
            popup::Action::MemBar(bar) => {
                self.cfg.mem_breakdown_bar = *bar;
                self.cfg.save();
                self.popup.mem_bar = *bar;
                // the bar is lower than the pie: size the window to it again
                self.popup.relayout();
                self.render_popup(false);
                return;
            }
            popup::Action::ProcFilter(system) => {
                // one of the two stays on, or the lists would be empty
                let (mut sys, mut user) = (self.cfg.proc_show_system, self.cfg.proc_show_user);
                if *system { sys = !sys } else { user = !user }
                if !sys && !user {
                    return;
                }
                self.cfg.proc_show_system = sys;
                self.cfg.proc_show_user = user;
                self.cfg.save();
                self.metrics.set_proc_filter(sys, user);
                self.popup.proc_filter = (sys, user);
                // rebuild the lists now rather than on the next refresh
                self.metrics.refresh_processes();
                self.render_popup(false);
                return;
            }
            popup::Action::Expand(key) => {
                self.popup.toggle_expand(key.clone());
                // the block grew or shrank: size the window to it again
                self.popup.relayout();
                // the "More" folds are remembered, the other expanders last one popup
                if key.starts_with("more:") {
                    toggle(&mut self.cfg.popup_more, key.clone());
                    self.cfg.save();
                }
                self.render_popup(false);
                return;
            }
            popup::Action::ToggleRow(key) => {
                // a row of a "More" fold moves between the folded and the open view, for the
                // machine the popup shows
                if let Some((rows, _)) = self.popup_row_prefs() {
                    toggle(rows, key.clone());
                    self.cfg.save();
                }
                self.render_popup(false);
                return;
            }
            popup::Action::MoveRows(order) => {
                if let Some((_, o)) = self.popup_row_prefs() {
                    *o = order.clone();
                    self.cfg.save();
                }
                self.render_popup(false);
                return;
            }
            popup::Action::ToggleNetSeries(rx) => {
                // at least one series stays on
                if *rx {
                    if self.cfg.net_chart_tx {
                        self.cfg.net_chart_rx = !self.cfg.net_chart_rx;
                    }
                } else if self.cfg.net_chart_rx {
                    self.cfg.net_chart_tx = !self.cfg.net_chart_tx;
                }
                self.cfg.save();
                self.render_popup(false);
                return;
            }
            popup::Action::LockProc(row, p) => {
                self.popup.toggle_lock(*row, p.clone());
                self.render_popup(false);
                return;
            }
            popup::Action::KillProc(pid) => {
                if !metrics::processes::kill(*pid) {
                    util::log(&format!("kill {pid}: refused"));
                }
                self.popup.unlock(*pid);
                self.render_popup(false);
                return;
            }
            _ => {}
        }
        if let Some(key) = self.popup.source.clone() {
            self.remote_popup_action(&key, action);
            return;
        }
        // at least one interface / disk must stay on, otherwise the widget shows nothing
        match action {
            popup::Action::ToggleNet(alias) => {
                let last = self.metrics.net_ifaces.iter().filter(|i| i.enabled).count() <= 1
                    && self.metrics.net_ifaces.iter().any(|i| i.enabled && i.alias == alias);
                if last {
                    return;
                }
                toggle(&mut self.cfg.net_disabled, alias);
                self.metrics.set_net_disabled(&self.cfg.net_disabled);
            }
            popup::Action::ToggleDisk(model) => {
                let last = self.metrics.disks.iter().filter(|d| d.enabled).count() <= 1
                    && self.metrics.disks.iter().any(|d| d.enabled && d.model == model);
                if last {
                    return;
                }
                toggle(&mut self.cfg.disks_disabled, model);
                self.metrics.set_disks_disabled(&self.cfg.disks_disabled);
            }
            popup::Action::SelectGpu(name) => {
                // the chosen adapter alone: the popup, the load and the widget follow it
                self.cfg.gpu_disabled = self.metrics.gpu_adapters.iter().map(|a| a.name.clone()).filter(|n| *n != name).collect();
                self.metrics.set_gpu_disabled(&self.cfg.gpu_disabled);
            }
            _ => return,
        }
        self.cfg.save();
        self.render_popup(false);
    }

    /// The same toggles for a remote machine, kept in its `[remotes.<key>]` section.
    fn remote_popup_action(&mut self, key: &str, action: popup::Action) {
        let Some(a) = self.remotes.agents.get(key) else { return };
        let Some(rc) = self.cfg.remotes.get_mut(key) else { return };
        match action {
            popup::Action::ToggleNet(alias) => {
                let last = a.data.net_ifaces.iter().filter(|i| i.enabled).count() <= 1 && a.data.net_ifaces.iter().any(|i| i.enabled && i.alias == alias);
                if last {
                    return;
                }
                toggle(&mut rc.net_disabled, alias);
            }
            popup::Action::ToggleDisk(model) => {
                let last = a.data.disks.iter().filter(|d| d.enabled).count() <= 1 && a.data.disks.iter().any(|d| d.enabled && d.model == model);
                if last {
                    return;
                }
                toggle(&mut rc.disks_disabled, model);
            }
            _ => return,
        }
        let (net, disks) = (rc.net_disabled.clone(), rc.disks_disabled.clone());
        self.remotes.set_disabled(key, &net, &disks);
        self.cfg.save();
        self.render_popup(false);
    }

    /// Lines of the Remote submenu: configured machines first, then the ones only heard.
    fn remote_entries(&self) -> Vec<RemoteEntry> {
        let seen = self.remotes.seen();
        let mut out = Vec::new();
        for (key, rc) in &self.cfg.remotes {
            let s = seen.iter().find(|s| s.beacon.id == rc.id);
            let agent = self.remotes.agents.get(key);
            let (os, arch) = match agent.and_then(|a| a.info.as_ref()) {
                Some(i) => (i.os.clone(), i.arch.clone()),
                None => s.map(|s| (s.beacon.os.clone(), s.beacon.arch.clone())).unwrap_or_default(),
            };
            out.push(RemoteEntry {
                key: Some(key.clone()),
                id: rc.id.clone(),
                name: if rc.name.is_empty() { key.clone() } else { rc.name.clone() },
                os,
                arch,
                address: rc.address.clone(),
                enabled: rc.enabled,
                state: if rc.enabled { self.remotes.state_text(key) } else { String::new() },
                online: rc.enabled && agent.map_or(false, |a| a.online),
                load: s.map(|s| (s.beacon.cpu, s.beacon.mem)).or_else(|| agent.filter(|a| a.online).map(|a| (a.data.cpu_total, a.data.mem.pct))),
                has: agent.and_then(|a| a.info.as_ref()).map(|i| i.has.clone()).unwrap_or_else(|| vec!["cpu".into(), "mem".into(), "net".into(), "disk".into()]),
                hybrid: agent.map_or(false, |a| a.data.cpu_hybrid()),
                splittable: agent.map_or(false, |a| a.data.cpu_breaks().iter().any(|b| *b)),
            });
        }
        for s in &seen {
            // configured ones are listed above; our own share beacon is not a remote machine
            if self.cfg.remotes.values().any(|rc| rc.id == s.beacon.id) || (!self.cfg.share_id.is_empty() && s.beacon.id == self.cfg.share_id) {
                continue;
            }
            out.push(RemoteEntry {
                key: None,
                id: s.beacon.id.clone(),
                name: s.beacon.name.clone(),
                os: s.beacon.os.clone(),
                arch: s.beacon.arch.clone(),
                address: s.addr.to_string(),
                enabled: false,
                state: t("remote.found"),
                online: false,
                load: Some((s.beacon.cpu, s.beacon.mem)),
                has: Vec::new(),
                hybrid: false,
                splittable: false,
            });
        }
        out
    }

    /// A command from an agent's block of the Remote submenu.
    fn apply_remote(&mut self, entry: usize, item: usize) {
        let Some(e) = self.menu_remote.get(entry).cloned() else { return };
        match (e.key.clone(), item) {
            (None, RM_CONNECT) => {
                // first connection: a config entry named after the machine
                let key = remote::key_for(&e.name, &self.cfg.remotes);
                let label = default_label(&e.name);
                self.cfg.remotes.insert(
                    key.clone(),
                    config::RemoteCfg { id: e.id.clone(), name: e.name.clone(), address: e.address.clone(), enabled: true, label, ..Default::default() },
                );
                // start with the two charts every agent can feed
                widgets::toggle_widget(&mut self.cfg.widgets, &format!("{key}/cpu_line"));
                widgets::toggle_widget(&mut self.cfg.widgets, &format!("{key}/mem"));
            }
            (None, _) => return,
            (Some(key), RM_CONNECT) => {
                if let Some(rc) = self.cfg.remotes.get_mut(&key) {
                    rc.enabled = !rc.enabled;
                }
            }
            (Some(key), RM_FORGET) => {
                self.cfg.remotes.remove(&key);
                self.cfg.widgets.retain(|w| widgets::split_name(w).0 != key);
                if self.popup.source.as_deref() == Some(key.as_str()) {
                    self.popup.hide("forget");
                }
            }
            (Some(key), v) if (RM_BATTERY_VIEW..RM_BATTERY_VIEW + widgets::BatteryView::ALL.len()).contains(&v) => {
                if let Some(rc) = self.cfg.remotes.get_mut(&key) {
                    rc.battery_view = widgets::BatteryView::ALL[v - RM_BATTERY_VIEW].1.into();
                }
            }
            (Some(key), RM_LABELS) => {
                if let Some(rc) = self.cfg.remotes.get_mut(&key) {
                    rc.labels = !rc.labels;
                }
            }
            (Some(key), v) if (RM_LAYOUT..=RM_LAYOUT + LAYOUTS.len()).contains(&v) => {
                let was = grouped_like(layout_of(&self.cfg, Some(&key)));
                if let Some(rc) = self.cfg.remotes.get_mut(&key) {
                    rc.layout = if v == RM_LAYOUT { String::new() } else { LAYOUTS[v - RM_LAYOUT - 1].0.into() };
                }
                self.cfg.metric_names |= !was && grouped_like(layout_of(&self.cfg, Some(&key)));
            }
            (Some(key), RM_SPLIT_PE) => {
                if let Some(rc) = self.cfg.remotes.get_mut(&key) {
                    rc.split_pe = !rc.split_pe;
                }
            }
            (Some(key), RM_GROUP_PE) => {
                if let Some(rc) = self.cfg.remotes.get_mut(&key) {
                    rc.group_pe = !rc.group_pe;
                    let on = rc.group_pe;
                    self.remotes.set_group_pe(&key, on);
                }
            }
            (Some(key), i) if (RM_STRETCH..RM_STRETCH + widgets::CATALOG.len()).contains(&i) => {
                toggle(&mut self.cfg.stretched, format!("{key}/{}", widgets::CATALOG[i - RM_STRETCH].1));
            }
            (Some(key), RM_LEFT) => widgets::move_source(&mut self.cfg.widgets, &key, -1),
            (Some(key), RM_RIGHT) => widgets::move_source(&mut self.cfg.widgets, &key, 1),
            (Some(key), i) if (RM_WIDGET..RM_WIDGET + widgets::CATALOG.len()).contains(&i) => {
                widgets::toggle_widget(&mut self.cfg.widgets, &format!("{key}/{}", widgets::CATALOG[i - RM_WIDGET].1));
            }
            (Some(key), i) if (RM_COLOR..RM_COLOR + widgets::MODULES.len() * RM_COLOR_STRIDE).contains(&i) => {
                let mi = (i - RM_COLOR) / RM_COLOR_STRIDE;
                let entry = (i - RM_COLOR) % RM_COLOR_STRIDE;
                let value = if entry < COLOR_MODES.len() {
                    COLOR_MODES[entry].0
                } else {
                    widgets::PALETTE.get(entry - COLOR_MODES.len()).map(|p| p.0).unwrap_or("accent")
                };
                if let Some(rc) = self.cfg.remotes.get_mut(&key) {
                    let mk = module_key(widgets::MODULES[mi]).to_string();
                    if value == "accent" {
                        rc.colors.remove(&mk);
                    } else {
                        rc.colors.insert(mk, value.to_string());
                    }
                }
            }
            _ => return,
        }
        let keys = remote_keys(&self.cfg);
        widgets::normalize(&mut self.cfg.widgets, &keys);
        self.cfg.save();
        self.widgets = widgets::build(&self.cfg.widgets);
        if self.remotes.poll(&mut self.cfg) {
            self.cfg.save();
        }
        self.tick();
    }

    fn apply_menu(&mut self, cmd: usize) {
        let mut interval_changed = false;
        match cmd {
            MENU_LABELS => self.cfg.labels = !self.cfg.labels,
            MENU_METRIC_NAMES => self.cfg.metric_names = !self.cfg.metric_names,
            c if (MENU_LAYOUT_BASE..MENU_LAYOUT_BASE + LAYOUTS.len()).contains(&c) => {
                let new = LAYOUTS[c - MENU_LAYOUT_BASE].0;
                self.cfg.metric_names |= grouped_like(new) && !grouped_like(&self.cfg.strip_layout);
                self.cfg.strip_layout = new.into();
            }
            c if (MENU_GAP_BASE..MENU_GAP_BASE + GROUP_GAPS.len()).contains(&c) => self.cfg.group_gap = GROUP_GAPS[c - MENU_GAP_BASE].0,
            c if (MENU_STRETCH_BASE..MENU_STRETCH_BASE + widgets::CATALOG.len()).contains(&c) => {
                toggle(&mut self.cfg.stretched, widgets::CATALOG[c - MENU_STRETCH_BASE].1.to_string());
            }
            MENU_SPLIT_PE => self.cfg.split_pe_cores = !self.cfg.split_pe_cores,
            MENU_NET_BYTES => self.cfg.net_unit = "bytes".into(),
            MENU_NET_BITS => self.cfg.net_unit = "bits".into(),
            c if (MENU_BATTERY_VIEW_BASE..MENU_BATTERY_VIEW_BASE + widgets::BatteryView::ALL.len()).contains(&c) => {
                self.cfg.battery_view = widgets::BatteryView::ALL[c - MENU_BATTERY_VIEW_BASE].1.into();
            }
            MENU_NET_UPLOAD_FIRST => self.cfg.net_upload_first = !self.cfg.net_upload_first,
            MENU_TEMP_CELSIUS => self.cfg.temp_unit = "celsius".into(),
            MENU_TEMP_FAHRENHEIT => self.cfg.temp_unit = "fahrenheit".into(),
            MENU_ANIM_AUTO | MENU_ANIM_ON | MENU_ANIM_OFF => {
                self.cfg.animation_mode = match cmd {
                    MENU_ANIM_ON => "on",
                    MENU_ANIM_OFF => "off",
                    _ => "auto",
                }
                .into();
                self.cfg.animations = true;
            }
            c if (MENU_MOVE_BASE..MENU_MOVE_BASE + widgets::MODULES.len() * 2).contains(&c) => {
                let mi = (c - MENU_MOVE_BASE) / 2;
                let dir = if (c - MENU_MOVE_BASE) % 2 == 0 { -1 } else { 1 };
                widgets::move_module(&mut self.cfg.widgets, widgets::MODULES[mi], dir);
            }
            MENU_GROUP_PE => {
                self.cfg.group_pe_cores = !self.cfg.group_pe_cores;
                self.metrics.set_group_pe(self.cfg.group_pe_cores);
            }
            c if (MENU_LANG_BASE..=MENU_LANG_BASE + i18n::LOCALES.len()).contains(&c) => {
                self.cfg.language = if c == MENU_LANG_BASE { "auto".to_string() } else { i18n::LOCALES[c - MENU_LANG_BASE - 1].0.to_string() };
                i18n::set_language(&self.cfg.language);
            }
            c if (MENU_TOP_BASE..MENU_TOP_BASE + TOP_COUNTS.len()).contains(&c) => {
                self.cfg.top_processes = TOP_COUNTS[c - MENU_TOP_BASE];
                self.metrics.set_top_n(self.cfg.top_processes as usize);
            }
            c if (MENU_CHART_BASE..MENU_CHART_BASE + CHART_WIDTHS.len()).contains(&c) => {
                self.cfg.chart_width = CHART_WIDTHS[c - MENU_CHART_BASE].0;
            }
            c if (MENU_BAR_BASE..MENU_BAR_BASE + widgets::BAR_WIDTHS.len()).contains(&c) => {
                self.cfg.bar_width = widgets::BAR_WIDTHS[c - MENU_BAR_BASE].0.to_string();
            }
            c if (MENU_FONT_BASE..MENU_FONT_BASE + FONT_SIZES.len()).contains(&c) => {
                self.cfg.font_scale = FONT_SIZES[c - MENU_FONT_BASE].0;
            }
            c if (MENU_OUTLINE_BASE..MENU_OUTLINE_BASE + widgets::PALETTE.len()).contains(&c) => {
                let value = if c == MENU_OUTLINE_BASE { String::new() } else { widgets::PALETTE[c - MENU_OUTLINE_BASE].0.to_string() };
                if self.strip_light() {
                    self.cfg.outline_light = value;
                } else {
                    self.cfg.outline_dark = value;
                }
            }
            c if (MENU_ACCENT_BASE..MENU_ACCENT_BASE + widgets::PALETTE.len()).contains(&c) => {
                self.cfg.accent = widgets::PALETTE[c - MENU_ACCENT_BASE].0.to_string();
            }
            c if (MENU_COLOR_BASE..MENU_COLOR_BASE + widgets::MODULES.len() * MENU_COLOR_STRIDE).contains(&c) => {
                let mi = (c - MENU_COLOR_BASE) / MENU_COLOR_STRIDE;
                let entry = (c - MENU_COLOR_BASE) % MENU_COLOR_STRIDE;
                let value = if entry < COLOR_MODES.len() {
                    COLOR_MODES[entry].0
                } else {
                    widgets::PALETTE.get(entry - COLOR_MODES.len()).map(|p| p.0).unwrap_or("accent")
                };
                let key = module_key(widgets::MODULES[mi]).to_string();
                if value == "accent" {
                    self.cfg.colors.remove(&key);
                } else {
                    self.cfg.colors.insert(key, value.to_string());
                }
                self.cfg.utilization_colors = false;
            }
            MENU_DISPLAY_BASE => self.cfg.monitor.clear(),
            c if (MENU_DISPLAY_BASE + 1..MENU_REMOTE_BASE).contains(&c) => {
                let Some(display) = self.menu_displays.get(c - MENU_DISPLAY_BASE - 1) else { return };
                self.cfg.monitor = display.id.clone();
            }
            MENU_POS_RIGHT => self.cfg.position = "right".into(),
            MENU_POS_LEFT => self.cfg.position = "left".into(),
            MENU_THEME_AUTO => self.cfg.theme = "auto".into(),
            MENU_THEME_DARK => self.cfg.theme = "dark".into(),
            MENU_THEME_LIGHT => self.cfg.theme = "light".into(),
            c if (MENU_STYLE_BASE..MENU_STYLE_BASE + style::STYLES.len()).contains(&c) => {
                self.cfg.style = style::STYLES[c - MENU_STYLE_BASE].0.into();
                // the styles paint their own background over the system material
                if style::Style::from_config(&self.cfg.style) != style::Style::Classic {
                    self.cfg.popup_opacity = "system".into();
                    self.popup.opacity = backdrop::Opacity::from_config(&self.cfg.popup_opacity);
                }
            }
            c if (MENU_OPACITY_BASE..MENU_OPACITY_BASE + POPUP_OPACITY.len()).contains(&c) => {
                self.cfg.popup_opacity = POPUP_OPACITY[c - MENU_OPACITY_BASE].0.into();
                self.popup.opacity = backdrop::Opacity::from_config(&self.cfg.popup_opacity);
            }
            c if (MENU_PROC_INTERVAL_BASE..MENU_PROC_INTERVAL_BASE + INTERVALS.len()).contains(&c) => {
                self.cfg.proc_update_ms = INTERVALS[c - MENU_PROC_INTERVAL_BASE].0;
                self.metrics.proc_interval_ms = self.cfg.proc_update_ms;
            }
            c if (MENU_INTERVAL_BASE..MENU_INTERVAL_BASE + INTERVALS.len()).contains(&c) => {
                self.cfg.update_ms = INTERVALS[c - MENU_INTERVAL_BASE].0;
                interval_changed = true;
            }
            c if (MENU_WIDGET_BASE..MENU_WIDGET_BASE + widgets::CATALOG.len()).contains(&c) => {
                widgets::toggle_widget(&mut self.cfg.widgets, widgets::CATALOG[c - MENU_WIDGET_BASE].1);
            }
            MENU_REMOTE_DISCOVERY => {
                self.cfg.discovery = !self.cfg.discovery;
                let on = self.cfg.discovery;
                self.remotes.set_discovery(on);
            }
            MENU_REMOTE_SHARE => {
                self.cfg.share = !self.cfg.share;
                self.apply_share();
            }
            c if c >= MENU_REMOTE_BASE => {
                self.apply_remote((c - MENU_REMOTE_BASE) / MENU_REMOTE_STRIDE, (c - MENU_REMOTE_BASE) % MENU_REMOTE_STRIDE);
                return;
            }
            _ => return,
        }
        self.cfg.save();
        self.widgets = widgets::build(&self.cfg.widgets);
        if interval_changed {
            unsafe {
                SetTimer(self.hidden, TIMER_ID, self.cfg.update_ms.max(250), None);
            }
        }
        if self.cfg.position == "left" {
            if let Some(tb) = &self.taskbar {
                tb.restore();
            }
        }
        self.tick();
    }
}

