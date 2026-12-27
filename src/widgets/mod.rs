//! Taskbar widgets: BarChart, LineChart, Mini, Speed, DualChart, Overlay, Battery.
//! Every widget draws into a horizontal strip of height `Theme::inner_h`.

use crate::canvas::{Canvas, Color, FontSpec, FW_NORMAL, FW_SEMIBOLD, usage_color, GREEN, ORANGE, RED, WHITE, YELLOW};
use crate::metrics::MetricsData;
use crate::util::{format_bytes_rate, format_net_rate, format_size};

/// How a module is coloured: accent, by utilisation, monochrome, or a fixed colour.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ColorMode {
    /// charts in the accent colour, text values in the plain text colour
    Accent,
    /// green -> yellow -> orange -> red by value
    Utilization,
    /// everything in the text colour
    Mono,
    Fixed(Color),
}

impl ColorMode {
    pub fn parse(s: &str) -> ColorMode {
        match s {
            "accent" | "" => ColorMode::Accent,
            "utilization" => ColorMode::Utilization,
            "mono" => ColorMode::Mono,
            other => named_color(other).map(ColorMode::Fixed).unwrap_or(ColorMode::Accent),
        }
    }
}

#[derive(Clone)]
pub struct Theme {
    pub text: Color,
    pub dim: Color,
    pub accent: Color,
    /// box outlines and labels; None = derived from `dim`
    pub outline: Option<Color>,
    pub light: bool,
    pub scale: f32,
    pub inner_h: i32,
    pub labels: bool,
    pub tags: bool,
    /// boxed widgets' own outline is invisible: the strip draws one around the whole run
    pub frame: bool,
    /// multiplier for widget text (Font size menu)
    pub font_scale: f32,
    /// draw a gap + divider between P and E cores
    pub split_pe: bool,
    /// width of chart widgets in DIP
    pub chart_w: f32,
    /// width of one core bar in DIP (Bar width in the menu)
    pub bar_w: f32,
    /// colour mode per module, indexed like MODULES
    pub modes: [ColorMode; MODULE_COUNT],
    /// vertical label for every widget drawn with this theme (remote machines); None = module name
    pub label: Option<String>,
    /// how the battery widget is laid out (Battery > View)
    pub battery_view: BatteryView,
    /// series shown in the network popup chart
    pub net_rx: bool,
    pub net_tx: bool,
    /// Show local and remote network speeds in bits per second.
    pub net_bits: bool,
    /// Put upload above download in the two-row network speed widget.
    pub net_upload_first: bool,
    /// Show local and remote temperatures in Fahrenheit.
    pub temp_f: bool,
    /// popup animations allowed (config, Windows animation effects)
    pub animate: bool,
    /// hours shown by the battery history charts
    pub battery_hours: u32,
    /// visual style preset
    pub style: crate::style::Style,
}

impl Theme {
    /// Box outlines around bars and charts.
    pub fn stroke(&self) -> Color {
        if self.frame {
            return self.dim.alpha(0.0);
        }
        self.outline.unwrap_or(self.dim.alpha(0.7))
    }
    /// Labels next to and above the values.
    pub fn caption(&self) -> Color {
        self.outline.unwrap_or(self.dim)
    }
    /// DIP -> physical pixels
    pub fn s(&self, dip: f32) -> i32 {
        (dip * self.scale).round().max(1.0) as i32
    }
    /// Widget text font, scaled by the Font size setting.
    fn font(&self, dip: f32, weight: i32) -> FontSpec {
        FontSpec { px: self.s(dip * self.font_scale), weight }
    }
    /// Fixed-size font (vertical labels).
    fn font_fixed(&self, dip: f32, weight: i32) -> FontSpec {
        FontSpec { px: self.s(dip), weight }
    }

    /// Vertical label of a widget: the machine's label for remote widgets, the module's otherwise.
    pub fn label(&self, k: Kind) -> String {
        match &self.label {
            Some(l) if !l.is_empty() => l.chars().take(LABEL_MAX).collect::<String>().to_uppercase(),
            _ => short_label(k).to_string(),
        }
    }

    /// True for the all-grey theme of a remote machine that has stopped answering.
    fn stale(&self) -> bool {
        self.text == self.dim.alpha(0.6)
    }

    pub fn mode(&self, k: Kind) -> ColorMode {
        self.modes[MODULES.iter().position(|m| *m == k).unwrap_or(0)]
    }

    /// Utilisation colour, darker shades on a light taskbar so yellow/orange stay readable.
    pub fn usage(&self, v: f32, base: Color) -> Color {
        if v < 0.6 {
            base
        } else if self.light {
            if v < 0.75 {
                Color::rgb(0xB8, 0x86, 0x00)
            } else if v < 0.9 {
                Color::rgb(0xE0, 0x5A, 0x00)
            } else {
                Color::rgb(0xD3, 0x2F, 0x2F)
            }
        } else {
            usage_color(v, base)
        }
    }

    /// Colour for chart geometry (bars, lines) of a module at value `v` (0..1).
    pub fn chart_color(&self, k: Kind, v: f32) -> Color {
        match self.mode(k) {
            ColorMode::Accent => self.accent,
            ColorMode::Utilization => self.usage(v, self.accent),
            ColorMode::Mono => self.text,
            ColorMode::Fixed(c) => readable(c, self.light),
        }
    }

    /// Colour for a text value of a module.
    pub fn value_color(&self, k: Kind, v: f32) -> Color {
        match self.mode(k) {
            ColorMode::Accent | ColorMode::Mono => self.text,
            ColorMode::Utilization => self.usage(v, self.text),
            ColorMode::Fixed(c) => c,
        }
    }
}

// ---------------------------------------------------------------- palette

pub const BLUE: Color = Color::rgb(0x2E, 0x7C, 0xF6);

/// (config name, i18n key of the menu title, colour). "system" is resolved from the Windows accent colour.
pub const PALETTE: &[(&str, &str, Color)] = &[
    ("system", "colour.system", BLUE),
    ("blue", "colour.blue", BLUE),
    ("green", "colour.green", Color::rgb(0x34, 0xC7, 0x59)),
    ("red", "colour.red", Color::rgb(0xFF, 0x3B, 0x30)),
    ("orange", "colour.orange", Color::rgb(0xFF, 0x95, 0x00)),
    ("yellow", "colour.yellow", Color::rgb(0xFF, 0xCC, 0x00)),
    ("purple", "colour.purple", Color::rgb(0xAF, 0x52, 0xDE)),
    ("pink", "colour.pink", Color::rgb(0xFF, 0x2D, 0x55)),
    ("teal", "colour.teal", Color::rgb(0x30, 0xB0, 0xC7)),
    ("cyan", "colour.cyan", Color::rgb(0x32, 0xAD, 0xE6)),
    ("indigo", "colour.indigo", Color::rgb(0x58, 0x56, 0xD6)),
    ("white", "colour.white", Color::rgb(0xFF, 0xFF, 0xFF)),
    ("black", "colour.black", Color::rgb(0x00, 0x00, 0x00)),
];

/// Palette name or "#RRGGBB" -> colour.
pub fn named_color(name: &str) -> Option<Color> {
    if name == "system" {
        return Some(crate::util::system_accent_color().unwrap_or(BLUE));
    }
    if let Some((_, _, c)) = PALETTE.iter().find(|(n, _, _)| *n == name) {
        return Some(*c);
    }
    Color::from_hex(name)
}

/// Module a widget belongs to (one popup per kind).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Cpu,
    Gpu,
    /// NPUs and compute-only accelerators
    Npu,
    Mem,
    Disk,
    Net,
    Battery,
}

impl Kind {
    /// Translated module name for the menu.
    pub fn title(self) -> String {
        crate::i18n::t(match self {
            Kind::Cpu => "module.cpu",
            Kind::Gpu => "module.gpu",
            Kind::Npu => "module.npu",
            Kind::Mem => "module.ram",
            Kind::Disk => "module.disk",
            Kind::Net => "module.network",
            Kind::Battery => "module.battery",
        })
    }
}

/// Every available widget, in module order. (kind, config name, i18n key of the menu title)
pub const CATALOG: &[(Kind, &str, &str)] = &[
    (Kind::Cpu, "cpu_bars", "widget.bar_chart"),
    (Kind::Cpu, "cpu_line", "widget.line_chart"),
    (Kind::Cpu, "cpu_mini", "widget.mini"),
    (Kind::Cpu, "load_chart", "widget.load_chart"),
    (Kind::Gpu, "gpu", "widget.mini"),
    (Kind::Gpu, "gpu_line", "widget.line_chart"),
    (Kind::Npu, "npu", "widget.mini"),
    (Kind::Npu, "npu_line", "widget.line_chart"),
    (Kind::Mem, "mem", "widget.mini"),
    (Kind::Mem, "mem_line", "widget.line_chart"),
    (Kind::Mem, "mem_text", "widget.used_free"),
    (Kind::Disk, "disk", "widget.speed"),
    (Kind::Disk, "disk_chart", "widget.chart"),
    (Kind::Net, "net", "widget.speed"),
    (Kind::Net, "net_chart", "widget.chart"),
    (Kind::Net, "io_chart", "widget.io_chart"),
    (Kind::Battery, "battery", "widget.battery"),
];

pub const MODULES: &[Kind] = &[Kind::Cpu, Kind::Gpu, Kind::Npu, Kind::Mem, Kind::Disk, Kind::Net, Kind::Battery];
/// Per-module settings (colour modes) are kept in arrays of this size.
pub const MODULE_COUNT: usize = 7;
const _: () = assert!(MODULES.len() == MODULE_COUNT);

/// True for the history-chart widgets (the ones that can be stretched on a vertical taskbar).
pub fn is_chart(name: &str) -> bool {
    let n = split_name(name).1;
    n.ends_with("_line") || n.ends_with("_chart")
}

/// "pi4/cpu_line" -> ("pi4", "cpu_line"); "cpu_line" -> ("", "cpu_line").
pub fn split_name(name: &str) -> (&str, &str) {
    match name.find('/') {
        Some(p) => (&name[..p], &name[p + 1..]),
        None => ("", name),
    }
}

fn catalog_index(name: &str) -> Option<usize> {
    let (_, base) = split_name(name);
    CATALOG.iter().position(|(_, n, _)| *n == base)
}

/// (source, module) a config name belongs to; None for unknown widgets.
fn block_key(name: &str) -> Option<(String, Kind)> {
    let (src, _) = split_name(name);
    catalog_index(name).map(|i| (src.to_string(), CATALOG[i].0))
}

/// Enable or disable a widget in the config list, keeping widgets of one module (of one
/// machine) together. Remote names carry their machine as a prefix: "pi4/cpu_line".
pub fn toggle_widget(list: &mut Vec<String>, name: &str) {
    if let Some(i) = list.iter().position(|n| n == name) {
        list.remove(i);
        return;
    }
    let Some(idx) = catalog_index(name) else { return };
    let Some(key) = block_key(name) else { return };
    if let Some(pos) = list.iter().rposition(|n| block_key(n).as_ref() == Some(&key)) {
        list.insert(pos + 1, name.to_string());
        return;
    }
    if key.0.is_empty() {
        // local: module order of the catalog, before any remote widget
        let pos = list
            .iter()
            .position(|n| {
                let (src, _) = split_name(n);
                !src.is_empty() || catalog_index(n).map(|j| j > idx).unwrap_or(false)
            })
            .unwrap_or(list.len());
        list.insert(pos, name.to_string());
    } else {
        // remote: after the last widget of the same machine, else at the end
        let pos = list.iter().rposition(|n| split_name(n).0 == key.0).map(|p| p + 1).unwrap_or(list.len());
        list.insert(pos, name.to_string());
    }
}

/// True for a name the builder understands.
pub fn is_known(name: &str) -> bool {
    catalog_index(name).is_some()
}

/// Drop unknown names (and remote widgets of machines that are no longer configured) so
/// config indices line up with the built widget list.
pub fn normalize(list: &mut Vec<String>, remotes: &[String]) {
    list.retain(|n| {
        let (src, _) = split_name(n);
        let ok = is_known(n) && (src.is_empty() || remotes.iter().any(|r| r == src));
        if !ok {
            crate::log!("unknown widget '{n}' in config, dropped");
        }
        ok
    });
}

/// Move every local widget of `kind` one block to the left (-1) or right (+1).
pub fn move_module(list: &mut Vec<String>, kind: Kind, dir: i32) {
    move_block(list, &(String::new(), kind), dir)
}

/// Move every widget of a remote machine (all its modules) one block to the left or right.
pub fn move_source(list: &mut Vec<String>, source: &str, dir: i32) {
    // blocks by machine only: local widgets keep their module blocks
    let key = |n: &str| -> Option<(String, Kind)> {
        let (src, _) = split_name(n);
        if src.is_empty() {
            block_key(n)
        } else {
            Some((src.to_string(), Kind::Cpu))
        }
    };
    move_by(list, &(source.to_string(), Kind::Cpu), dir, key)
}

fn move_block(list: &mut Vec<String>, which: &(String, Kind), dir: i32) {
    move_by(list, which, dir, block_key)
}

fn move_by(list: &mut Vec<String>, which: &(String, Kind), dir: i32, key: impl Fn(&str) -> Option<(String, Kind)>) {
    // blocks of consecutive entries, in list order
    let mut blocks: Vec<((String, Kind), Vec<String>)> = Vec::new();
    for n in list.iter() {
        let Some(k) = key(n) else { continue };
        match blocks.last_mut() {
            Some((bk, names)) if *bk == k => names.push(n.clone()),
            _ => blocks.push((k, vec![n.clone()])),
        }
    }
    // merge scattered blocks of the same key into the first one so the move is predictable
    let mut merged: Vec<((String, Kind), Vec<String>)> = Vec::new();
    for (k, names) in blocks {
        if let Some((_, existing)) = merged.iter_mut().find(|(bk, _)| *bk == k) {
            existing.extend(names);
        } else {
            merged.push((k, names));
        }
    }
    let Some(pos) = merged.iter().position(|(k, _)| k == which) else { return };
    let target = pos as i32 + dir;
    if target < 0 || target >= merged.len() as i32 {
        return;
    }
    merged.swap(pos, target as usize);
    *list = merged.into_iter().flat_map(|(_, names)| names).collect();
}

pub trait Widget {
    fn kind(&self) -> Kind;
    fn width(&self, c: &mut Canvas, t: &Theme, m: &MetricsData) -> i32;
    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData);
    /// whether this widget draws its own outline box, which the framed layout merges with its neighbours'
    fn boxed(&self) -> bool {
        false
    }
    /// whether the metric name is drawn inside this widget, which then needs no label column
    fn tagged(&self, _t: &Theme, _m: &MetricsData) -> bool {
        false
    }
    /// tooltip text in place of the module name; `bits` shows network speeds in bits per second
    fn tip(&self, _m: &MetricsData, _bits: bool) -> Option<String> {
        None
    }
    /// remote machine key this widget shows; None for the local machine
    fn source(&self) -> Option<&str> {
        None
    }
}

/// A widget of a remote machine: the same drawing, a different data source (picked by the caller).
struct Remote {
    key: String,
    inner: Box<dyn Widget>,
}

impl Widget for Remote {
    fn kind(&self) -> Kind {
        self.inner.kind()
    }
    fn width(&self, c: &mut Canvas, t: &Theme, m: &MetricsData) -> i32 {
        self.inner.width(c, t, m)
    }
    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData) {
        self.inner.draw(c, x, y, t, m)
    }
    fn boxed(&self) -> bool {
        self.inner.boxed()
    }
    fn tagged(&self, t: &Theme, m: &MetricsData) -> bool {
        self.inner.tagged(t, m)
    }
    fn tip(&self, m: &MetricsData, bits: bool) -> Option<String> {
        self.inner.tip(m, bits)
    }
    fn source(&self) -> Option<&str> {
        Some(&self.key)
    }
}

pub fn build(names: &[String]) -> Vec<Box<dyn Widget>> {
    let mut out: Vec<Box<dyn Widget>> = Vec::new();
    for n in names {
        let (src, base) = split_name(n);
        if !src.is_empty() {
            // "pi4/cpu_line": build the plain widget, wrap it with its machine
            if let Some(w) = build(&[base.to_string()]).pop() {
                out.push(Box::new(Remote { key: src.to_string(), inner: w }));
            }
            continue;
        }
        match n.as_str() {
            "cpu_bars" => out.push(Box::new(CpuBars)),
            "cpu_line" => out.push(Box::new(Line(Kind::Cpu))),
            "cpu_mini" => out.push(Box::new(Mini(Kind::Cpu))),
            "gpu" => out.push(Box::new(Mini(Kind::Gpu))),
            "gpu_line" => out.push(Box::new(Line(Kind::Gpu))),
            "npu" => out.push(Box::new(Mini(Kind::Npu))),
            "npu_line" => out.push(Box::new(Line(Kind::Npu))),
            "mem" => out.push(Box::new(Mini(Kind::Mem))),
            "mem_line" => out.push(Box::new(Line(Kind::Mem))),
            "mem_text" => out.push(Box::new(MemText)),
            "disk" => out.push(Box::new(Speed(Kind::Disk))),
            "disk_chart" => out.push(Box::new(DualChart(Kind::Disk))),
            "net" => out.push(Box::new(Speed(Kind::Net))),
            "net_chart" => out.push(Box::new(DualChart(Kind::Net))),
            "load_chart" => out.push(Box::new(Overlay(Kind::Cpu))),
            "io_chart" => out.push(Box::new(Overlay(Kind::Net))),
            "battery" => out.push(Box::new(BatteryWidget)),
            other => crate::log!("unknown widget '{other}' in config"),
        }
    }
    out
}

// ---------------------------------------------------------------- label column

const LABEL_DIP: f32 = 6.0;
/// Longest vertical label: a machine's label can have this many characters.
pub const LABEL_MAX: usize = 4;

pub fn label_width(t: &Theme) -> i32 {
    if t.labels { t.s(LABEL_DIP) + t.s(2.0) } else { 0 }
}

/// Up to `LABEL_MAX` letters stacked vertically in a narrow column.
pub fn draw_label(c: &mut Canvas, x: i32, y: i32, t: &Theme, label: &str) {
    if !t.labels {
        return;
    }
    let chars: Vec<char> = label.chars().take(LABEL_MAX).collect();
    // four letters share the column height: a touch smaller so they do not touch
    let f = t.font_fixed(if chars.len() > 3 { 6.0 } else { 6.5 }, FW_SEMIBOLD);
    let slot = t.inner_h as f32 / chars.len().max(1) as f32;
    for (i, ch) in chars.iter().enumerate() {
        let s = ch.to_string();
        let (w, h) = c.measure_text(&s, f);
        let cx = x + (t.s(LABEL_DIP) - w) / 2;
        let cy = y + (slot * i as f32 + (slot - h as f32) / 2.0).round() as i32;
        c.draw_text(&s, cx, cy, f, t.caption());
    }
}

/// 5-row pixel glyphs of the metric names: (character, width in dots, rows with the left dot in the highest bit)
const GLYPHS: &[(char, i32, [u8; 5])] = &[('A', 3, [0b010, 0b101, 0b111, 0b101, 0b101]), ('B', 3, [0b110, 0b101, 0b110, 0b101, 0b110]), ('C', 3, [0b011, 0b100, 0b100, 0b100, 0b011]), ('D', 3, [0b110, 0b101, 0b101, 0b101, 0b110]), ('E', 3, [0b111, 0b100, 0b110, 0b100, 0b111]), ('G', 3, [0b011, 0b100, 0b101, 0b101, 0b011]), ('K', 3, [0b101, 0b101, 0b110, 0b101, 0b101]), ('M', 5, [0b10001, 0b11011, 0b10101, 0b10001, 0b10001]), ('N', 4, [0b1001, 0b1101, 0b1011, 0b1001, 0b1001]), ('P', 3, [0b110, 0b101, 0b110, 0b100, 0b100]), ('R', 3, [0b110, 0b101, 0b110, 0b101, 0b101]), ('S', 3, [0b011, 0b100, 0b010, 0b001, 0b110]), ('T', 3, [0b111, 0b010, 0b010, 0b010, 0b010]), ('U', 3, [0b101, 0b101, 0b101, 0b101, 0b111])];

fn glyphs(s: &str) -> impl Iterator<Item = &'static (char, i32, [u8; 5])> + '_ {
    s.chars().filter_map(|ch| GLYPHS.iter().find(|g| g.0 == ch))
}

fn tag_dot(t: &Theme) -> i32 {
    (t.scale.round() as i32).max(1)
}

fn tag_fits(t: &Theme, s: &str, box_w: i32) -> bool {
    t.tags && (glyphs(s).map(|g| g.1 + 1).sum::<i32>() + 3) * tag_dot(t) <= box_w
}

/// Text in pixel glyphs on a cleared patch at the top-left of a chart box, left out when the box is too narrow; one colour per glyph, the last repeating, the caption colour when none are given.
fn draw_tag(c: &mut Canvas, x: i32, y: i32, box_w: i32, t: &Theme, s: &str, colors: &[Color]) {
    if !tag_fits(t, s, box_w) {
        return;
    }
    let px = tag_dot(t);
    c.clear_rect(x + px, y + px, (glyphs(s).map(|g| g.1 + 1).sum::<i32>() + 1) * px, 7 * px);
    let mut gx = x + 2 * px;
    for (i, &(_, w, rows)) in glyphs(s).enumerate() {
        let color = colors.get(i).or_else(|| colors.last()).copied().unwrap_or_else(|| t.caption());
        for (row, bits) in rows.iter().enumerate() {
            for col in (0..w).filter(|col| bits & (1 << (w - 1 - col)) != 0) {
                c.fill_rect(gx + col * px, y + (2 + row as i32) * px, px, px, color);
            }
        }
        gx += (w + 1) * px;
    }
}

fn short_label(k: Kind) -> &'static str {
    match k {
        Kind::Cpu => "CPU",
        Kind::Gpu => "GPU",
        Kind::Npu => "NPU",
        Kind::Mem => "RAM",
        Kind::Disk => "DSK",
        Kind::Net => "NET",
        Kind::Battery => "BAT",
    }
}

/// 0..1 value of a module, if it has one.
fn value(k: Kind, m: &MetricsData) -> Option<f32> {
    match k {
        Kind::Cpu => Some(m.cpu_total),
        Kind::Gpu => m.gpu,
        Kind::Npu => m.npu,
        Kind::Mem => Some(m.mem.pct),
        _ => None,
    }
}

fn history(k: Kind, m: &MetricsData) -> Vec<f32> {
    match k {
        Kind::Cpu => m.cpu_history.iter().cloned().collect(),
        Kind::Gpu => m.gpu_history.iter().cloned().collect(),
        Kind::Npu => m.npu_history.iter().cloned().collect(),
        Kind::Mem => m.mem_history.iter().cloned().collect(),
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------- CPU bar chart

pub struct CpuBars;

/// (config name, bar width in DIP, i18n key) for the Bar width menu; "small" is the default.
pub const BAR_WIDTHS: &[(&str, f32, &str)] = &[("small", 3.0, "menu.small"), ("medium", 4.0, "menu.medium"), ("large", 5.0, "menu.large")];

pub fn bar_width_dip(name: &str) -> f32 {
    BAR_WIDTHS.iter().find(|(n, _, _)| *n == name).map(|b| b.1).unwrap_or(3.0)
}

fn bar_geometry(t: &Theme, n: usize) -> (i32, i32, i32) {
    // (bar width, gap, padding) in px: one width for every machine so bars line up across the
    // strip; only very wide parts (more than 32 cores) get thinner bars
    let bw_dip = if n > 32 { 1.0 } else { t.bar_w };
    (t.s(bw_dip), t.s(1.0), t.s(2.0))
}


fn bars_box_width(t: &Theme, m: &MetricsData) -> i32 {
    let n = m.cpu_cores.len().max(1);
    let (bw, gap, pad) = bar_geometry(t, n);
    // each P|E boundary adds: extra space, 1px divider, extra space, plus a normal gap after it
    let extra = t.s(2.0);
    let breaks = if t.split_pe { m.cpu_breaks().iter().filter(|b| **b).count() as i32 } else { 0 };
    pad * 2 + n as i32 * bw + (n as i32 - 1) * gap + breaks * (2 * extra + 1 + gap) + 2
}

impl Widget for CpuBars {
    fn kind(&self) -> Kind {
        Kind::Cpu
    }
    fn boxed(&self) -> bool {
        true
    }
    fn tagged(&self, t: &Theme, m: &MetricsData) -> bool {
        tag_fits(t, short_label(Kind::Cpu), bars_box_width(t, m))
    }
    fn width(&self, _c: &mut Canvas, t: &Theme, m: &MetricsData) -> i32 {
        label_width(t) + bars_box_width(t, m)
    }

    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData) {
        draw_label(c, x, y, t, &t.label(Kind::Cpu));
        let x = x + label_width(t);
        let n = m.cpu_cores.len().max(1);
        let (bw, gap, pad) = bar_geometry(t, n);
        let box_w = bars_box_width(t, m);
        c.stroke_round_rect(x, y, box_w, t.inner_h, t.stroke());
        let bottom = y + t.inner_h - 1 - pad;
        let max_h = (t.inner_h - 2 - pad * 2) as f32;
        let top_class = m.cpu_classes.iter().cloned().max().unwrap_or(0);
        let breaks_at = m.cpu_breaks();
        let mut bx = x + 1 + pad;
        for (i, v) in m.cpu_cores.iter().enumerate() {
            let class = m.cpu_classes.get(i).cloned().unwrap_or(top_class);
            if t.split_pe && breaks_at.get(i).cloned().unwrap_or(false) {
                // P|E boundary: gap, extra, divider, extra, gap (symmetric around the line)
                let extra = t.s(2.0);
                c.fill_rect(bx + extra, y + 1 + pad, 1, max_h as i32, t.dim.alpha(0.35));
                bx += extra + 1 + extra + gap;
            }
            let mut col = t.chart_color(Kind::Cpu, *v);
            if class != top_class {
                col = col.alpha(0.6); // E-cores lighter
            }
            // faint track so idle cores stay visible
            c.fill_rect(bx, y + 1 + pad, bw, max_h as i32, t.dim.alpha(0.12));
            c.fill_bar(bx, bottom, bw, (v * max_h).max(1.0), col);
            bx += bw + gap;
        }
        draw_tag(c, x, y, box_w, t, short_label(Kind::Cpu), &[]);
    }
}

// ---------------------------------------------------------------- line chart (CPU / GPU / RAM)

pub struct Line(pub Kind);

impl Widget for Line {
    fn kind(&self) -> Kind {
        self.0
    }
    fn boxed(&self) -> bool {
        true
    }
    fn tagged(&self, t: &Theme, _m: &MetricsData) -> bool {
        tag_fits(t, short_label(self.0), t.s(t.chart_w))
    }
    fn width(&self, _c: &mut Canvas, t: &Theme, _m: &MetricsData) -> i32 {
        label_width(t) + t.s(t.chart_w)
    }

    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData) {
        draw_label(c, x, y, t, &t.label(self.0));
        let x = x + label_width(t);
        let w = t.s(t.chart_w);
        c.stroke_round_rect(x, y, w, t.inner_h, t.stroke());
        let vals = history(self.0, m);
        let col = t.chart_color(self.0, vals.last().cloned().unwrap_or(0.0));
        c.line_chart(x + 1, y + 1, w - 2, t.inner_h - 2, &vals, col, col.alpha(0.35));
        draw_tag(c, x, y, w, t, short_label(self.0), &[]);
    }
}

// ---------------------------------------------------------------- Mini (label above value)

pub struct Mini(pub Kind);

fn pct_text(v: Option<f32>) -> String {
    match v {
        Some(v) => format!("{}%", (v * 100.0).round() as i32),
        None => "--".into(),
    }
}

impl Widget for Mini {
    fn kind(&self) -> Kind {
        self.0
    }
    fn width(&self, c: &mut Canvas, t: &Theme, m: &MetricsData) -> i32 {
        let label = t.label(self.0);
        let v = value(self.0, m);
        let lw = c.measure_text(&label, t.font(7.0, FW_NORMAL)).0;
        let vw = c.measure_text(&pct_text(v), t.font(10.0, FW_SEMIBOLD)).0;
        let reserve = c.measure_text("100%", t.font(10.0, FW_SEMIBOLD)).0;
        lw.max(vw).max(reserve)
    }

    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData) {
        let label = t.label(self.0);
        let v = value(self.0, m);
        let w = self.width(c, t, m);
        let lf = t.font(7.0, FW_NORMAL);
        let vf = t.font(10.0, FW_SEMIBOLD);
        let (lw, lh) = c.measure_text(&label, lf);
        let text = pct_text(v);
        let (vw, vh) = c.measure_text(&text, vf);
        let total = lh + vh - t.s(2.0);
        let top = y + (t.inner_h - total) / 2;
        c.draw_text(&label, x + (w - lw) / 2, top, lf, t.caption());
        let col = match v {
            Some(v) => t.value_color(self.0, v),
            None => t.dim,
        };
        c.draw_text(&text, x + (w - vw) / 2, top + lh - t.s(2.0), vf, col);
    }
}

// ---------------------------------------------------------------- Speed (two rows with dots)

pub struct Speed(pub Kind);

pub const DOWN: Color = Color::rgb(0x2E, 0x9C, 0xF6);
pub const UP: Color = Color::rgb(0xF4, 0x43, 0x36);
pub const READ: Color = Color::rgb(0x9C, 0x6A, 0xF6);
pub const WRITE: Color = Color::rgb(0xFF, 0x98, 0x00);

/// Colours of the two series (download/upload, read/write) under the module colour mode.
fn pair_colors(k: Kind, t: &Theme) -> (Color, Color) {
    let default = if k == Kind::Disk { (READ, WRITE) } else { (DOWN, UP) };
    match t.mode(k) {
        ColorMode::Accent | ColorMode::Utilization => default,
        ColorMode::Mono => (t.text, t.dim),
        ColorMode::Fixed(c) => (c, default.1),
    }
}

fn pair_now(k: Kind, m: &MetricsData, t: &Theme) -> [(f64, Color); 2] {
    let (a, b) = pair_colors(k, t);
    match k {
        Kind::Disk => [(m.disk_read, a), (m.disk_write, b)],
        Kind::Net if t.net_upload_first => [(m.net_tx, b), (m.net_rx, a)],
        _ => [(m.net_rx, a), (m.net_tx, b)],
    }
}

fn pair_history(k: Kind, m: &MetricsData, t: &Theme) -> (Vec<f32>, Vec<f32>, Color, Color, f32) {
    let (a, b) = pair_colors(k, t);
    match k {
        Kind::Disk => (
            m.disk_history.iter().map(|v| v.0).collect(),
            m.disk_history.iter().map(|v| v.1).collect(),
            a,
            b,
            1024.0 * 1024.0,
        ),
        _ => (
            m.net_history.iter().map(|v| v.0).collect(),
            m.net_history.iter().map(|v| v.1).collect(),
            a,
            b,
            10.0 * 1024.0,
        ),
    }
}

#[cfg(test)]
mod speed_order_tests {
    use super::*;
    use crate::canvas::WHITE;

    fn theme(mode: ColorMode) -> Theme {
        Theme {
            text: WHITE, dim: Color::rgb(128, 128, 128), accent: BLUE, outline: None,
            light: false, scale: 1.0, inner_h: 24, labels: true, tags: false, frame: false, font_scale: 1.0,
            split_pe: true, chart_w: 34.0, bar_w: 3.0, modes: [mode; MODULE_COUNT], label: None,
            net_rx: true, net_tx: true, net_bits: false, net_upload_first: false, temp_f: false, animate: false, battery_hours: 6, style: crate::style::Style::Windows,
            battery_view: BatteryView::Horizontal,
        }
    }

    #[test]
    fn battery_views() {
        assert_eq!(BatteryView::parse("vertical_pct"), BatteryView::VerticalPct);
        assert_eq!(BatteryView::parse("compact"), BatteryView::Compact);
        // an old or mistyped setting falls back to the familiar layout
        assert_eq!(BatteryView::parse(""), BatteryView::Horizontal);
        assert_eq!(BatteryView::parse("sideways"), BatteryView::Horizontal);
    }

    #[test]
    fn network_order_keeps_values_with_their_direction_colours() {
        let m = MetricsData { net_rx: 8192.0, net_tx: 4096.0, ..Default::default() };
        let fixed = Color::rgb(64, 192, 128);
        for (mode, down, up) in [
            (ColorMode::Accent, DOWN, UP),
            (ColorMode::Utilization, DOWN, UP),
            (ColorMode::Mono, WHITE, Color::rgb(128, 128, 128)),
            (ColorMode::Fixed(fixed), fixed, UP),
        ] {
            let mut t = theme(mode);
            assert_eq!(pair_now(Kind::Net, &m, &t), [(8192.0, down), (4096.0, up)]);
            t.net_upload_first = true;
            assert_eq!(pair_now(Kind::Net, &m, &t), [(4096.0, up), (8192.0, down)]);
        }
    }

    #[test]
    fn every_metric_name_has_glyphs() {
        for k in [Kind::Cpu, Kind::Gpu, Kind::Npu, Kind::Mem, Kind::Disk, Kind::Net, Kind::Battery] {
            assert_eq!(glyphs(short_label(k)).count(), short_label(k).len());
        }
        for s in ["CMG", "NUD"] {
            assert_eq!(glyphs(s).count(), s.len());
        }
    }

    #[test]
    fn upload_first_leaves_disks_and_network_chart_series_unchanged() {
        let mut m = MetricsData { disk_read: 16384.0, disk_write: 2048.0, ..Default::default() };
        m.net_history.push_back((8192.0, 4096.0));
        let mut t = theme(ColorMode::Accent);
        let history = pair_history(Kind::Net, &m, &t);
        t.net_upload_first = true;
        assert_eq!(pair_now(Kind::Disk, &m, &t), [(16384.0, READ), (2048.0, WRITE)]);
        assert_eq!(pair_history(Kind::Net, &m, &t), history);
    }
}

impl Speed {
    fn format_rate(&self, v: f64, t: &Theme) -> String {
        if self.0 == Kind::Net { format_net_rate(v, t.net_bits) } else { format_bytes_rate(v) }
    }
}

impl Widget for Speed {
    fn kind(&self) -> Kind {
        self.0
    }
    fn width(&self, c: &mut Canvas, t: &Theme, m: &MetricsData) -> i32 {
        let f = t.font(8.5, FW_NORMAL);
        let reserve = if self.0 == Kind::Net && t.net_bits {
            c.measure_text("88.8 Mb/s", f).0
        } else {
            c.measure_text(&format!("88.8 {}{}", crate::util::unit("mb"), crate::util::unit("per_s")), f).0
        };
        let cur = pair_now(self.0, m, t).iter().map(|(v, _)| c.measure_text(&self.format_rate(*v, t), f).0).max().unwrap_or(0);
        label_width(t) + t.s(4.0) + t.s(3.0) + reserve.max(cur)
    }

    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData) {
        draw_label(c, x, y, t, &t.label(self.0));
        let x = x + label_width(t);
        let f = t.font(8.5, FW_NORMAL);
        let rows = pair_now(self.0, m, t);
        let row_h = t.inner_h as f32 / 2.0;
        let dot_r = t.s(4.0) as f32 / 2.0;
        let text_x = x + t.s(4.0) + t.s(3.0);
        for (i, (v, col)) in rows.iter().enumerate() {
            let cy = y as f32 + row_h * i as f32 + row_h / 2.0;
            let active = *v > 1024.0;
            c.fill_circle(x as f32 + dot_r, cy, dot_r, if active { *col } else { t.dim.alpha(0.35) });
            let s = self.format_rate(*v, t);
            let (_, th) = c.measure_text(&s, f);
            c.draw_text(&s, text_x, (cy - th as f32 / 2.0).round() as i32, f, t.text);
        }
    }
}

// ---------------------------------------------------------------- Memory text (used over free)

pub struct MemText;

impl MemText {
    fn rows(m: &MetricsData) -> [String; 2] {
        [format_size(m.mem.used), format_size(m.mem.total.saturating_sub(m.mem.used))]
    }
}

impl Widget for MemText {
    fn kind(&self) -> Kind {
        Kind::Mem
    }
    fn width(&self, c: &mut Canvas, t: &Theme, m: &MetricsData) -> i32 {
        let f = t.font(9.5, FW_SEMIBOLD);
        let reserve = c.measure_text(&format!("88.88 {}", crate::util::unit("gb")), f).0;
        let cur = Self::rows(m).iter().map(|v| c.measure_text(v, f).0).max().unwrap_or(0);
        label_width(t) + reserve.max(cur)
    }

    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData) {
        draw_label(c, x, y, t, "RAM");
        let x = x + label_width(t);
        let f = t.font(9.5, FW_SEMIBOLD);
        let w = self.width(c, t, m) - label_width(t);
        let row_h = t.inner_h as f32 / 2.0;
        for (i, v) in Self::rows(m).iter().enumerate() {
            let cy = y as f32 + row_h * i as f32 + row_h / 2.0;
            let (vw, vh) = c.measure_text(v, f);
            let col = if i == 0 { t.value_color(Kind::Mem, m.mem.pct) } else { t.text };
            c.draw_text(v, x + (w - vw), (cy - vh as f32 / 2.0).round() as i32, f, col);
        }
    }
}

// ---------------------------------------------------------------- dual chart (network / disk)

pub struct DualChart(pub Kind);

impl Widget for DualChart {
    fn kind(&self) -> Kind {
        self.0
    }
    fn boxed(&self) -> bool {
        true
    }
    fn tagged(&self, t: &Theme, _m: &MetricsData) -> bool {
        tag_fits(t, short_label(self.0), t.s(t.chart_w))
    }
    fn width(&self, _c: &mut Canvas, t: &Theme, _m: &MetricsData) -> i32 {
        label_width(t) + t.s(t.chart_w)
    }

    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData) {
        draw_label(c, x, y, t, &t.label(self.0));
        let x = x + label_width(t);
        let w = t.s(t.chart_w);
        c.stroke_round_rect(x, y, w, t.inner_h, t.stroke());
        let (a, b, ca, cb, floor) = pair_history(self.0, m, t);
        let max = a.iter().chain(b.iter()).cloned().fold(floor, f32::max);
        let na: Vec<f32> = a.iter().map(|v| v / max).collect();
        let nb: Vec<f32> = b.iter().map(|v| v / max).collect();
        c.line_chart(x + 1, y + 1, w - 2, t.inner_h - 2, &na, ca, ca.alpha(0.35));
        c.line_chart(x + 1, y + 1, w - 2, t.inner_h - 2, &nb, cb, cb.alpha(0.35));
        draw_tag(c, x, y, w, t, short_label(self.0), &[]);
    }
}

// ---------------------------------------------------------------- overlay chart (load / network and disk)

/// Several metrics as lines in one chart: CPU, RAM and GPU load (Cpu) or download, upload and disk activity (Net).
pub struct Overlay(pub Kind);

impl Overlay {
    /// One letter per line, in the order of `colors` and `series`; a machine without a GPU has no G.
    fn letters(&self, m: &MetricsData) -> &'static str {
        match (self.0, m.gpu) {
            (Kind::Cpu, Some(_)) => "CMG",
            (Kind::Cpu, None) => "CM",
            _ => "NUD",
        }
    }

    /// Fixed colours whatever the colour modes, so the lines stay apart.
    fn colors(&self, t: &Theme) -> [Color; 3] {
        if t.stale() {
            return [t.text; 3];
        }
        let c = if self.0 == Kind::Cpu { [GREEN, WHITE, ORANGE] } else { [DOWN, UP, READ] };
        c.map(|c| readable(c, t.light))
    }

    /// Histories in 0..1: load as it is, each I/O series against its own recent maximum.
    fn series(&self, m: &MetricsData, t: &Theme) -> Vec<Vec<f32>> {
        if self.0 == Kind::Cpu {
            return [Kind::Cpu, Kind::Mem, Kind::Gpu].iter().take(self.letters(m).len()).map(|k| history(*k, m)).collect();
        }
        let (rx, tx, _, _, net_floor) = pair_history(Kind::Net, m, t);
        let (read, write, _, _, disk_floor) = pair_history(Kind::Disk, m, t);
        let disk = read.iter().zip(&write).map(|(r, w)| r + w).collect();
        [(rx, net_floor), (tx, net_floor), (disk, disk_floor)].into_iter().map(|(v, floor): (Vec<f32>, f32)| {
            let max = v.iter().cloned().fold(floor, f32::max);
            v.iter().map(|v| v / max).collect()
        }).collect()
    }
}

impl Widget for Overlay {
    fn kind(&self) -> Kind {
        self.0
    }
    fn boxed(&self) -> bool {
        true
    }
    fn tagged(&self, t: &Theme, m: &MetricsData) -> bool {
        tag_fits(t, self.letters(m), t.s(t.chart_w))
    }
    fn tip(&self, m: &MetricsData, bits: bool) -> Option<String> {
        let parts = if self.0 == Kind::Cpu {
            [Kind::Cpu, Kind::Mem, Kind::Gpu].iter().filter_map(|k| value(*k, m).map(|v| format!("{} {}", short_label(*k), pct_text(Some(v))))).collect()
        } else {
            let t = crate::i18n::t;
            vec![format!("{} {}", t("popup.download"), format_net_rate(m.net_rx, bits)), format!("{} {}", t("popup.upload"), format_net_rate(m.net_tx, bits)), format!("{} {}", t("popup.disk"), format_bytes_rate(m.disk_read + m.disk_write))]
        };
        Some(parts.join(" \u{00B7} "))
    }
    fn width(&self, _c: &mut Canvas, t: &Theme, _m: &MetricsData) -> i32 {
        label_width(t) + t.s(t.chart_w)
    }

    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData) {
        let label = if t.label.as_deref().map_or(true, str::is_empty) { if self.0 == Kind::Cpu { "SYS" } else { "IO" }.to_string() } else { t.label(self.0) };
        draw_label(c, x, y, t, &label);
        let x = x + label_width(t);
        let w = t.s(t.chart_w);
        c.stroke_round_rect(x, y, w, t.inner_h, t.stroke());
        let colors = self.colors(t);
        for (vals, col) in self.series(m, t).iter().zip(colors).rev() {
            c.line_chart(x + 1, y + 1, w - 2, t.inner_h - 2, vals, col, col.alpha(0.0));
        }
        draw_tag(c, x, y, w, t, self.letters(m), &colors);
    }
}

// ---------------------------------------------------------------- Battery

/// The battery widget's layouts (Battery > View).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BatteryView {
    /// "100% [■■■ ]"
    #[default]
    Horizontal,
    /// the battery with the percentage under it
    Compact,
    /// an upright battery filling from the bottom
    Vertical,
    /// the upright battery with the percentage under it
    VerticalPct,
}

impl BatteryView {
    /// (view, config name, menu text key), in menu order
    pub const ALL: [(BatteryView, &'static str, &'static str); 4] = [
        (BatteryView::Horizontal, "horizontal", "menu.battery_horizontal"),
        (BatteryView::Compact, "compact", "menu.battery_compact"),
        (BatteryView::Vertical, "vertical", "menu.battery_vertical"),
        (BatteryView::VerticalPct, "vertical_pct", "menu.battery_vertical_pct"),
    ];

    pub fn parse(name: &str) -> Self {
        Self::ALL.iter().find(|v| v.1 == name).map_or(BatteryView::Horizontal, |v| v.0)
    }
}

pub struct BatteryWidget;

/// The fill: green while plugged in, red / yellow when low, the text colour otherwise.
fn battery_fill(b: &crate::metrics::battery::Battery, t: &Theme) -> Color {
    if b.charging || b.on_ac {
        GREEN
    } else if b.level < 0.15 {
        RED
    } else if b.level < 0.3 {
        YELLOW
    } else {
        t.text
    }
}

/// Where the digits sit in a text cell `cell_h` high (Segoe UI: the cell is 1.33 em; the
/// digits stand from 0.38 em to 1.08 em): (offset of their top, their height).
fn digit_ink(cell_h: i32) -> (i32, i32) {
    let em = cell_h as f32 / 1.33;
    ((em * 0.38).round() as i32, (em * 0.70).round() as i32)
}

/// A battery lying down at (bx, by), its nub on the right, filled from the left.
fn battery_h(c: &mut Canvas, t: &Theme, bx: i32, by: i32, bw: i32, bh: i32, level: f32, fill: Color) {
    c.stroke_round_rect(bx, by, bw, bh, t.caption());
    c.fill_rect(bx + bw, by + bh / 2 - t.s(1.5), t.s(1.5), t.s(3.0), t.caption());
    let fw = (((bw - 4) as f32) * level).round().max(1.0) as i32;
    c.fill_rect(bx + 2, by + 2, fw, bh - 4, fill);
}

/// A battery standing up at (bx, by), its nub on top, filled from the bottom.
fn battery_v(c: &mut Canvas, t: &Theme, bx: i32, by: i32, bw: i32, bh: i32, level: f32, fill: Color) {
    let nub = t.s(1.5);
    c.fill_rect(bx + bw / 2 - t.s(1.5), by, t.s(3.0), nub, t.caption());
    let (by, bh) = (by + nub, bh - nub);
    c.stroke_round_rect(bx, by, bw, bh, t.caption());
    let fh = (((bh - 4) as f32) * level).round().max(1.0) as i32;
    c.fill_rect(bx + 2, by + bh - 2 - fh, bw - 4, fh, fill);
}

impl Widget for BatteryWidget {
    fn kind(&self) -> Kind {
        Kind::Battery
    }
    fn width(&self, c: &mut Canvas, t: &Theme, m: &MetricsData) -> i32 {
        if m.battery.is_none() {
            return 0;
        }
        match t.battery_view {
            BatteryView::Horizontal => c.measure_text("100%", t.font(9.0, FW_NORMAL)).0 + t.s(3.0) + t.s(22.0),
            BatteryView::Compact => c.measure_text("100%", t.font(8.0, FW_NORMAL)).0.max(t.s(22.0)),
            BatteryView::Vertical => t.s(11.0),
            BatteryView::VerticalPct => c.measure_text("100%", t.font(8.0, FW_NORMAL)).0.max(t.s(11.0)),
        }
    }

    fn draw(&self, c: &mut Canvas, x: i32, y: i32, t: &Theme, m: &MetricsData) {
        let Some(b) = m.battery else { return };
        let fill = battery_fill(&b, t);
        let text = format!("{}%", (b.level * 100.0).round() as i32);
        let w = self.width(c, t, m);
        match t.battery_view {
            BatteryView::Horizontal => {
                let f = t.font(9.0, FW_NORMAL);
                let (tw, th) = c.measure_text(&text, f);
                c.draw_text(&text, x, y + (t.inner_h - th) / 2, f, t.text);
                let (bw, bh) = (t.s(20.0), t.s(10.0));
                battery_h(c, t, x + tw + t.s(3.0), y + (t.inner_h - bh) / 2, bw, bh, b.level, fill);
            }
            BatteryView::Compact => {
                // the battery over the percentage, the pair centred in the row by what is seen
                // of the digits (the text cell has room above and below them)
                let f = t.font(8.0, FW_NORMAL);
                let (tw, th) = c.measure_text(&text, f);
                let (ink_top, ink_h) = digit_ink(th);
                let (bw, bh) = (t.s(20.0), t.s(8.0));
                let gap = t.s(3.0);
                let top = y + (t.inner_h - bh - gap - ink_h) / 2;
                battery_h(c, t, x + (w - bw - t.s(1.5)) / 2, top, bw, bh, b.level, fill);
                c.draw_text(&text, x + (w - tw) / 2, top + bh + gap - ink_top, f, t.text);
            }
            BatteryView::Vertical => {
                let (bw, bh) = (t.s(9.0), t.inner_h - t.s(2.0));
                battery_v(c, t, x + (w - bw) / 2, y + t.s(1.0), bw, bh, b.level, fill);
            }
            BatteryView::VerticalPct => {
                let f = t.font(8.0, FW_NORMAL);
                let (tw, th) = c.measure_text(&text, f);
                let (ink_top, ink_h) = digit_ink(th);
                let gap = t.s(3.0);
                let (bw, bh) = (t.s(9.0), (t.inner_h - ink_h - gap).max(t.s(8.0)));
                let top = y + (t.inner_h - bh - gap - ink_h) / 2;
                battery_v(c, t, x + (w - bw) / 2, top, bw, bh, b.level, fill);
                c.draw_text(&text, x + (w - tw) / 2, top + bh + gap - ink_top, f, t.text);
            }
        }
    }
}

/// `c` shifted until it stands out from the background: a near-white colour on a light
/// background turns dark grey, a near-black one on a dark background light grey; anything with
/// enough contrast is kept as chosen.
pub fn readable(c: Color, light_bg: bool) -> Color {
    let lum = (0.2126 * c.r as f32 + 0.7152 * c.g as f32 + 0.0722 * c.b as f32) / 255.0;
    if light_bg && lum > 0.8 {
        Color::rgba(0x50, 0x50, 0x50, c.a)
    } else if !light_bg && lum < 0.15 {
        Color::rgba(0xB0, 0xB0, 0xB0, c.a)
    } else {
        c
    }
}
