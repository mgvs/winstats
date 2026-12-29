//! The popups' graphs: which kinds there are, how the settings choose between them, and their
//! drawing. Every graph works in three places: in the popup, in the preview of the settings
//! window and, tiny and without its texts (`Ui::bare`), as the picture of the choice there.

use super::*;
use crate::config::PopupLook;
use std::collections::{BTreeMap, HashSet};

/// A graph of a popup the settings can switch off or draw in another way.
pub struct Group {
    pub key: &'static str,
    pub kind: Kind,
    /// i18n key of its name in the settings
    pub title: &'static str,
    /// (id in the config, i18n key), the default one first
    pub kinds: &'static [(&'static str, &'static str)],
}

pub const GROUPS: &[Group] = &[
    Group { key: "load", kind: Kind::Cpu, title: "settings.graph_load", kinds: &[("area", "settings.look_now"), ("split", "settings.look_split"), ("columns", "settings.look_columns"), ("ring", "settings.look_ring")] },
    Group { key: "cores", kind: Kind::Cpu, title: "settings.graph_cores", kinds: &[("bars", "settings.look_now"), ("heat", "settings.look_heat"), ("mini", "settings.look_mini"), ("tiles", "settings.look_tiles")] },
    Group { key: "gpu", kind: Kind::Gpu, title: "settings.graph", kinds: &[("area", "settings.look_now"), ("engines", "settings.look_engines"), ("rings", "settings.look_rings"), ("two", "settings.look_two")] },
    Group { key: "npu", kind: Kind::Npu, title: "settings.graph", kinds: &[("area", "settings.look_now"), ("columns", "settings.look_columns"), ("two", "settings.look_two"), ("ring", "settings.look_ring")] },
    Group { key: "usage", kind: Kind::Mem, title: "settings.graph", kinds: &[("area", "settings.look_now"), ("columns", "settings.look_columns"), ("ring", "settings.look_ring")] },
    Group { key: "mem", kind: Kind::Mem, title: "popup.where_it_goes", kinds: &[("pie", "settings.look_now"), ("bar", "settings.look_bar"), ("ring", "settings.look_ring"), ("time", "settings.look_time")] },
    Group { key: "disk", kind: Kind::Disk, title: "settings.graph", kinds: &[("area", "settings.look_now"), ("mirror", "settings.look_mirror"), ("sum", "settings.look_sum"), ("disks", "settings.look_disks")] },
    Group { key: "net", kind: Kind::Net, title: "settings.graph", kinds: &[("area", "settings.look_now"), ("mirror", "settings.look_mirror"), ("two", "settings.look_two"), ("log", "settings.look_log")] },
    Group { key: "flow", kind: Kind::Battery, title: "settings.graph_flow", kinds: &[("flow", "settings.look_now"), ("bar", "settings.look_bar"), ("columns", "settings.look_columns"), ("ring", "settings.look_ring")] },
    Group { key: "hist", kind: Kind::Battery, title: "settings.graph_hist", kinds: &[("area", "settings.look_now"), ("columns", "settings.look_columns"), ("one", "settings.look_one"), ("level", "settings.look_level")] },
];

/// Colour pairs offered besides the module's own colours: (light theme, dark theme).
pub const PAIRS: [([Color; 2], [Color; 2]); 4] = [
    ([Color::rgb(0x1A, 0x73, 0xC9), Color::rgb(0xD9, 0x73, 0x0D)], [Color::rgb(0x60, 0xA8, 0xF0), Color::rgb(0xFF, 0x9F, 0x40)]),
    ([Color::rgb(0x00, 0x83, 0x8F), Color::rgb(0xC2, 0x18, 0x5B)], [Color::rgb(0x3C, 0xC4, 0xD0), Color::rgb(0xF0, 0x62, 0x92)]),
    ([Color::rgb(0x85, 0x57, 0xC9), Color::rgb(0xB8, 0x6E, 0x00)], [Color::rgb(0xB7, 0x94, 0xF0), Color::rgb(0xFF, 0xB5, 0x47)]),
    ([Color::rgb(0x3D, 0x42, 0x48), Color::rgb(0x8A, 0x91, 0x9B)], [Color::rgb(0xE0, 0xE3, 0xE7), Color::rgb(0x8A, 0x91, 0x9B)]),
];

const AMBER: Color = Color::rgb(0xFF, 0x95, 0x00);

/// The most columns a column graph has room for, and the fewest it is laid out for.
const COLUMNS: usize = 30;
const COLUMNS_MIN: usize = 18;

/// Samples per column and the columns across the graph for a history of `len` samples.
fn column_layout(len: usize) -> (usize, usize) {
    let size = ((len + COLUMNS - 1) / COLUMNS).max(1);
    (size, (len / size).clamp(COLUMNS_MIN, COLUMNS))
}

/// How the popups are drawn, from the configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    /// rows and blocks switched off altogether
    pub hidden: HashSet<String>,
    /// graph -> kind or "off"
    pub charts: BTreeMap<String, String>,
    pub look: BTreeMap<String, PopupLook>,
    /// process rows of the modules without a number of their own
    pub top: usize,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { hidden: HashSet::new(), charts: BTreeMap::new(), look: BTreeMap::new(), top: 8 }
    }
}

impl Prefs {
    /// The kind of `group` in use: a known one, or "off".
    pub fn chart(&self, group: &str) -> &'static str {
        let Some(g) = GROUPS.iter().find(|g| g.key == group) else { return "off" };
        match self.charts.get(group).map(String::as_str) {
            Some("off") => "off",
            Some(id) => g.kinds.iter().find(|k| k.0 == id).unwrap_or(&g.kinds[0]).0,
            None => g.kinds[0].0,
        }
    }

    pub fn look(&self, kind: Kind) -> PopupLook {
        self.look.get(kind.key()).cloned().unwrap_or_default()
    }

    /// Rows of the module's process list; 0 = no list.
    pub fn rows(&self, kind: Kind) -> usize {
        self.look.get(kind.key()).and_then(|l| l.processes).map_or(self.top, |n| n as usize)
    }
}

type Rect = (i32, i32, i32, i32);

/// A series drawn in a plot, for the dot on it under the mouse.
struct Line<'a> {
    v: &'a [f32],
    c: Color,
    y: i32,
    h: i32,
    down: bool,
}

/// `len` samples in at most `COLUMNS` groups of equal size, by their absolute number so that a
/// column keeps its samples while the graph moves. Index ranges, oldest first.
pub(super) fn buckets(len: usize, samples: u64) -> Vec<(usize, usize)> {
    if len == 0 {
        return Vec::new();
    }
    let (size, cols) = column_layout(len);
    let size = size as u64;
    let first = samples.saturating_sub(len as u64);
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut last = None;
    for i in 0..len {
        let id = (first + i as u64) / size;
        if last == Some(id) {
            out.last_mut().unwrap().1 = i + 1;
        } else {
            out.push((i, i + 1));
            last = Some(id);
        }
    }
    let skip = out.len().saturating_sub(cols);
    out.split_off(skip)
}

fn mean(v: &[f32]) -> f32 {
    if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 }
}

fn vec_of(h: &VecDeque<f32>) -> Vec<f32> {
    h.iter().cloned().collect()
}

fn scaled(v: &[f32], max: f32) -> Vec<f32> {
    v.iter().map(|x| x / max.max(1e-9)).collect()
}

/// A module's two graph colours without a pair chosen for it.
pub fn own_colors(t: &Theme, kind: Kind) -> (Color, Color) {
    match kind {
        Kind::Net => (DOWN, UP),
        Kind::Disk => (READ, WRITE),
        Kind::Battery if t.light => (Color::rgb(0x10, 0x89, 0x3E), Color::rgb(0xC2, 0x5E, 0x00)),
        Kind::Battery => (Color::rgb(0x6C, 0xCB, 0x5F), Color::rgb(0xFC, 0xB0, 0x40)),
        kind => {
            let a = t.chart_color(kind, 0.0);
            // the memory module's colour, or orange where it is the same (both the accent)
            let mem = t.chart_color(Kind::Mem, 0.0);
            (a, if kind != Kind::Mem && mem != a { mem } else { AMBER })
        }
    }
}

impl Ui<'_> {
    /// The module's two graph colours.
    pub(super) fn colors(&self) -> (Color, Color) {
        let n = self.prefs.look(self.kind).palette as usize;
        if n > 0 {
            let p = &PAIRS[(n - 1).min(PAIRS.len() - 1)];
            let [a, b] = if self.t.light { p.0 } else { p.1 };
            return (a, b);
        }
        self.own_colors()
    }

    /// The colours the module has without a pair chosen for it.
    pub(super) fn own_colors(&self) -> (Color, Color) {
        own_colors(self.t, self.kind)
    }

    /// Colour of a load mark: by its value where the module is coloured by usage.
    fn load_color(&self, v: f32) -> Color {
        if self.prefs.look(self.kind).palette == 0 { self.t.chart_color(self.kind, v) } else { self.colors().0 }
    }

    pub(super) fn graph_on(&self, group: &str) -> bool {
        self.prefs.chart(group) != "off"
    }

    /// Quiet lines at the quarters.
    pub(super) fn grid(&mut self, (x, y, w, h): Rect) {
        if self.prefs.look(self.kind).grid {
            for i in 1..4 {
                self.c.fill_rect(x, y + h * i / 4, w, 1, self.t.text.alpha(0.06));
            }
        }
    }

    /// Height of a graph: the pictures in the settings are all alike.
    fn tall(&self, dip: f32) -> i32 {
        self.t.s(if self.bare { 140.0 } else { dip })
    }

    /// Room for a graph from edge to edge of the card, with the grid.
    fn plot(&mut self, dip: f32) -> Rect {
        let h = self.tall(dip);
        let edge = if self.bare { 0 } else { self.inset - 1 };
        let rect = (self.x0 - edge, self.y, self.w + edge * 2, h);
        self.y += h;
        self.grid(rect);
        rect
    }

    /// A series as an area in the chosen fill.
    pub(super) fn area(&mut self, (x, y, w, h): Rect, values: &[f32], color: Color) {
        self.area_dir((x, y, w, h), values, color, false);
    }

    fn area_dir(&mut self, (x, y, w, h): Rect, values: &[f32], color: Color, down: bool) {
        let look = self.prefs.look(self.kind);
        let (alpha, flat) = match look.fill.as_str() {
            "none" => (0.0, false),
            "flat" => (0.3, true),
            _ => (self.t.style.chart_fill(), false),
        };
        let lw = (self.t.scale * 1.3).max(1.0);
        self.c.area_chart_ex(x, y, w, h, values, color, alpha, flat, down, lw);
    }

    /// The mouse's x when it is over this graph; the graphs stand still then.
    pub(super) fn chart_mouse(&mut self, rect: Rect) -> Option<i32> {
        if self.bare {
            return None;
        }
        self.charts.push(rect);
        let (x, y, w, h) = rect;
        self.mouse.filter(|&(mx, my)| mx >= x && mx < x + w && my >= y && my < y + h).map(|m| m.0)
    }

    /// The values under the mouse: a line at the moment, dots where the `lines` cross it, and a
    /// box saying how long ago it was and `text`, which gets a reader of a series at that moment.
    fn probe(&mut self, rect: Rect, columns: bool, len: usize, lines: &[Line], text: impl Fn(&dyn Fn(&[f32]) -> Option<f32>) -> String) {
        let Some(mx) = self.chart_mouse(rect) else { return };
        let (x, y, w, h) = rect;
        let range = if columns {
            let list = buckets(len, self.samples);
            let from_end = ((x + w - 1 - mx) as f32 / (w as f32 / column_layout(len).1 as f32)) as usize;
            match list.len().checked_sub(from_end + 1) {
                Some(i) => list[i],
                None => return,
            }
        } else {
            match series_index(len, w, mx - x) {
                Some(i) => (i, i + 1),
                None => return,
            }
        };
        // series of other lengths end at the same moment
        let read = |v: &[f32]| -> Option<f32> {
            if columns {
                let back = len as i64 - v.len() as i64;
                let (a, b) = ((range.0 as i64 - back).max(0) as usize, (range.1 as i64 - back).max(0) as usize);
                (b > a).then(|| mean(&v[a..b]))
            } else {
                series_index(v.len(), w, mx - x).map(|i| v[i])
            }
        };
        let label = text(&read);
        if label.is_empty() {
            return;
        }
        // "−01:22 · Load: 34%"
        let label = format!("\u{2212}{} \u{00B7} {label}", ago(self.ages.0 + (len - range.1) as f32 * self.ages.1));
        self.c.fill_rect(mx, y, 1, h, self.t.text.alpha(0.3));
        let (r, ring) = (self.t.s(2.5) as f32, self.t.s(0.6) as f32);
        for l in lines {
            let Some(v) = read(l.v) else { continue };
            let d = v.clamp(0.0, 1.0) * l.h as f32;
            let cy = if l.down { l.y as f32 + d } else { (l.y + l.h) as f32 - d };
            // a ring in the text colour keeps the dot visible on its own fill
            self.c.fill_circle(mx as f32 + 0.5, cy, r + ring, self.t.text.alpha(0.85));
            self.c.fill_circle(mx as f32 + 0.5, cy, r, l.c);
        }
        let font = self.font(12.0, FW_NORMAL);
        self.tips.push(Tip { ax: Some(mx), x, y, w, h, font, text: label });
    }

    /// Columns, one per group of samples: the `up` series stacked over the base line, the `down`
    /// ones hanging from it (then the base line is the middle).
    fn columns(&mut self, (x, y, w, h): Rect, len: usize, up: &[(&[f32], Color)], down: &[(&[f32], Color)]) {
        let list = buckets(len, self.samples);
        let cols = column_layout(len).1;
        let step = w as f32 / cols as f32;
        let gap = self.t.s(2.0).min((step / 3.0) as i32).max(1);
        let room = if down.is_empty() { h } else { h / 2 };
        for (i, &(a, b)) in list.iter().enumerate() {
            let k = cols - list.len() + i;
            let (cx, cx2) = (x + (step * k as f32).round() as i32, x + (step * (k + 1) as f32).round() as i32);
            let bw = (cx2 - cx - gap).max(1);
            for (series, dir) in [(up, -1i32), (down, 1)] {
                let mut at = 0.0f32;
                for (v, c) in series {
                    let part = mean(&v[a.min(v.len())..b.min(v.len())]).clamp(0.0, 1.0) * room as f32;
                    let (from, to) = (at.round() as i32, (at + part).round() as i32);
                    at += part;
                    let split = if from > 0 { 1 } else { 0 };
                    let ph = (to - from - split).min(room - from);
                    if ph <= 0 {
                        continue;
                    }
                    let py = if dir < 0 { y + room - from - split - ph } else { y + room + 1 + from + split };
                    self.c.fill_round_rect(cx, py, bw, ph, (self.t.scale * 1.5).min(bw as f32 / 2.0), *c);
                }
            }
        }
        if !down.is_empty() {
            self.c.fill_rect(x, y + room, w, 1, self.t.text.alpha(0.18));
        }
    }

    /// The line over a graph: what it shows and the current value in large digits.
    pub(super) fn big_value(&mut self, label: &str, value: &str, color: Color) {
        if self.bare {
            return;
        }
        let (f, fb) = (self.font(14.0, FW_NORMAL), self.font(28.0, FW_SEMIBOLD));
        let (vw, vh) = self.c.measure_text(value, fb);
        let lh = self.c.measure_text(label, f).1;
        self.c.draw_text(value, self.x0 + self.w - vw, self.y - self.t.s(2.0), fb, color);
        self.clipped(label, self.x0, self.y + (vh - lh) / 2 + self.t.s(3.0), self.w - vw - self.t.s(8.0), f, self.t.dim);
        self.y += vh;
    }

    /// Two values side by side over a graph, each with the colour of its line; a click on one
    /// with an action switches its line.
    fn two_values(&mut self, items: [(&str, &str, Color, bool, Option<Action>); 2]) {
        if self.bare {
            return;
        }
        let (f, fb) = (self.font(12.0, FW_NORMAL), self.font(20.0, FW_SEMIBOLD));
        let half = self.w / 2;
        let (top, r) = (self.y, self.t.s(4.0));
        let mut h = 0;
        for (i, (label, value, color, on, action)) in items.into_iter().enumerate() {
            let x = self.x0 + half * i as i32;
            let lh = self.c.measure_text(label, f).1;
            self.c.fill_circle((x + r) as f32, top as f32 + lh as f32 / 2.0, r as f32, self.on_off(color, on));
            self.clipped(label, x + self.t.s(14.0), top, half - self.t.s(18.0), f, self.on_off(self.t.dim, on));
            let (_, vh) = self.clipped(value, x, top + lh, half - self.t.s(4.0), fb, self.on_off(self.t.text, on));
            h = lh + vh;
            if let Some(action) = action {
                self.hits.push(Hit { x, y: top, w: half, h, action });
            }
        }
        self.y = top + h + self.t.s(4.0);
    }

    /// The top of a graph's scale, small in its corner.
    fn scale_note(&mut self, (x, y, w, _): Rect, text: &str) {
        if self.bare {
            return;
        }
        let f = self.font(11.0, FW_NORMAL);
        let pad = self.t.s(6.0);
        self.c.draw_text_clipped(text, x + pad, y + self.t.s(1.0), w - pad * 2, f, self.t.dim);
    }

    /// Label on the left, value on the right, small: over the second graph of a card.
    fn small_head(&mut self, label: &str, value: &str, note: bool) {
        let (f, fb) = (self.font(12.0, FW_NORMAL), self.font(12.0, if note { FW_NORMAL } else { FW_SEMIBOLD }));
        let (vw, h) = self.c.measure_text(value, fb);
        self.clipped(label, self.x0, self.y, self.w - vw - self.t.s(8.0), f, self.t.dim);
        self.c.draw_text(value, self.x0 + self.w - vw, self.y, fb, if note { self.t.dim } else { self.t.text });
        self.y += h + self.t.s(3.0);
    }

    /// A ring with its parts (share, colour) from the top clockwise, the rest a faint track, and
    /// up to two lines of text in the middle.
    fn ring(&mut self, cx: i32, cy: i32, d: i32, parts: &[(f32, Color)], text: &str, caption: &str) {
        let (cx, cy, r) = (cx as f32, cy as f32, d as f32 / 2.0);
        let inner = r - (r * 0.2).max(2.0);
        let tau = std::f32::consts::PI * 2.0;
        self.c.fill_ring(cx, cy, r, inner, 0.0, tau, self.t.text.alpha(0.09));
        let gap = if parts.len() > 1 { self.t.s(1.5) as f32 / r } else { 0.0 };
        let mut a = 0.0;
        for (share, color) in parts {
            let end = a + tau * share.clamp(0.0, 1.0);
            if end - a > gap + 0.005 {
                self.c.fill_ring(cx, cy, r, inner, a, (end - gap).min(tau), *color);
            }
            a = end;
        }
        let fb = self.font(d as f32 / self.t.scale / self.t.font_scale * 0.22, FW_SEMIBOLD);
        let f = self.font(11.0, FW_NORMAL);
        let (tw, th) = self.c.measure_text(text, fb);
        let (cw, ch) = if caption.is_empty() { (0, 0) } else { self.c.measure_text(caption, f) };
        let y = cy as i32 - (th + ch) / 2;
        self.c.draw_text(text, cx as i32 - tw / 2, y, fb, self.t.text);
        if ch > 0 {
            let max = (inner * 1.7) as i32;
            self.c.draw_text_clipped(caption, cx as i32 - cw.min(max) / 2, y + th, max, f, self.t.dim);
        }
    }

    /// One load as the card's graph: an area, columns or a ring with a small area.
    fn one_graph(&mut self, how: &str, label: &str, now: &str, share: f32, hist: &[f32], tip: &dyn Fn(f32) -> String) {
        let color = self.colors().0;
        let ink = self.t.usage(share, self.t.text);
        if how == "ring" {
            self.card(|ui| {
                let d = if ui.bare { ui.t.s(116.0) } else { ui.t.s(96.0) };
                let h = if ui.bare { ui.tall(0.0) } else { d };
                let (x0, y, w) = (ui.x0, ui.y + ui.t.s(4.0), ui.w);
                let c = ui.load_color(share);
                ui.ring(x0 + d / 2, y + h / 2, d, &[(share, c)], now, &label.to_lowercase());
                let gap = ui.t.s(18.0);
                let rect = (x0 + d + gap, y + h / 2 - ui.t.s(34.0), w - d - gap, ui.t.s(68.0));
                ui.grid(rect);
                ui.area(rect, hist, color);
                ui.probe(rect, false, hist.len(), &[Line { v: hist, c: color, y: rect.1, h: rect.3, down: false }], |at| at(hist).map(tip).unwrap_or_default());
                ui.y = y + h + ui.t.s(4.0);
            });
            return;
        }
        self.card_to(true, |ui| {
            ui.big_value(label, now, ink);
            let rect = ui.plot(66.0);
            let columns = how == "columns";
            if columns {
                ui.columns(rect, hist.len(), &[(hist, color)], &[]);
                ui.probe(rect, true, hist.len(), &[], |at| at(hist).map(tip).unwrap_or_default());
            } else {
                ui.area(rect, hist, color);
                ui.probe(rect, false, hist.len(), &[Line { v: hist, c: color, y: rect.1, h: rect.3, down: false }], |at| at(hist).map(tip).unwrap_or_default());
            }
        });
    }

    pub(super) fn load_graph(&mut self, m: &MetricsData) {
        let how = self.prefs.chart("load");
        if how == "off" {
            return;
        }
        let now = if m.offline { "\u{2014}".to_string() } else { pct(m.cpu_total) };
        let label = t("popup.load");
        if how != "split" {
            let hist = vec_of(&m.cpu_history);
            self.one_graph(how, &label, &now, m.cpu_total, &hist, &|v| format!("{label}: {}", pct(v)));
            return;
        }
        // the kernel's share at the bottom, the programs' on top of it
        let (user, sys) = self.colors();
        let total: Vec<f32> = m.cpu_split_history.iter().map(|v| v.0 + v.1).collect();
        let kernel: Vec<f32> = m.cpu_split_history.iter().map(|v| v.0).collect();
        let ink = self.t.usage(m.cpu_total, self.t.text);
        let (a, b) = (t("popup.user"), t("popup.system"));
        self.card_to(true, |ui| {
            ui.big_value(&label, &now, ink);
            if !ui.bare {
                ui.legend(&[(&a, user), (&b, sys)]);
            }
            let rect = ui.plot(66.0);
            ui.area(rect, &total, user);
            ui.area(rect, &kernel, sys);
            ui.probe(rect, false, total.len(), &[Line { v: &total, c: user, y: rect.1, h: rect.3, down: false }, Line { v: &kernel, c: sys, y: rect.1, h: rect.3, down: false }], |at| match (at(&total), at(&kernel)) {
                (Some(t), Some(k)) => format!("{a}: {} \u{00B7} {b}: {}", pct(t - k), pct(k)),
                _ => String::new(),
            });
        });
    }

    pub(super) fn usage_graph(&mut self, m: &MetricsData) {
        let how = self.prefs.chart("usage");
        if how == "off" {
            return;
        }
        let hist = vec_of(&m.mem_history);
        let (label, total) = (t("popup.usage"), m.mem.total as f64);
        let now = if m.offline { "\u{2014}".to_string() } else { pct(m.mem.pct) };
        self.one_graph(how, &label, &now, m.mem.pct, &hist, &|v| format!("{label}: {} \u{00B7} {}", pct(v), format_bytes((v.clamp(0.0, 1.0) as f64 * total) as u64)));
    }

    pub(super) fn gpu_graph(&mut self, m: &MetricsData) {
        // the video memory in bytes from the shown adapter's size (an agent sends its total)
        let size = m.gpu_primary.as_ref().map(|a| a.dedicated).filter(|d| *d > 0).unwrap_or(m.vram_total);
        let how = self.prefs.chart("gpu");
        if how == "engines" {
            self.engines(m);
        } else {
            self.dual_graph(how, m.gpu.filter(|_| !m.offline), &m.gpu_history, &t("popup.video_memory"), &m.vram_history, size);
        }
    }

    pub(super) fn npu_graph(&mut self, m: &MetricsData) {
        // the busiest one's memory
        let total = m.npus.iter().filter_map(|a| a.memory()).map(|x| x.1).max().unwrap_or(0);
        let how = self.prefs.chart("npu");
        self.dual_graph(how, m.npu.filter(|_| !m.offline), &m.npu_history, &t("popup.memory"), &m.npu_mem_history, total);
    }

    /// A load with the memory it works in: a line over the area, two graphs, two rings, columns.
    fn dual_graph(&mut self, how: &str, now: Option<f32>, load: &VecDeque<f32>, mem_label: &str, mem: &VecDeque<f32>, mem_total: u64) {
        let (load, mem) = (vec_of(load), vec_of(mem));
        let (cl, cm) = self.colors();
        let label = t("popup.load");
        let share = now.unwrap_or(0.0);
        let value = now.map(pct).unwrap_or_else(|| "\u{2014}".into());
        let ink = self.t.usage(share, self.t.text);
        let mem_text = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            if mem_total > 0 { format!("{mem_label}: {} ({})", format_bytes((v as f64 * mem_total as f64) as u64), pct(v)) } else { format!("{mem_label}: {}", pct(v)) }
        };
        let both = |at: &dyn Fn(&[f32]) -> Option<f32>| {
            let mut parts = Vec::new();
            if let Some(v) = at(&load) {
                parts.push(format!("{label}: {}", pct(v)));
            }
            if let Some(v) = at(&mem) {
                parts.push(mem_text(v));
            }
            parts.join(" \u{00B7} ")
        };
        match how {
            "off" => {}
            "ring" => self.one_graph("ring", &label, &value, share, &load, &|v| format!("{label}: {}", pct(v))),
            "rings" => self.card(|ui| {
                let d = ui.t.s(if ui.bare { 116.0 } else { 104.0 });
                let h = if ui.bare { ui.tall(0.0) } else { d };
                let y = ui.y + ui.t.s(4.0);
                let c = ui.load_color(share);
                let last = mem.last().cloned().unwrap_or(0.0);
                ui.ring(ui.x0 + ui.w / 4, y + h / 2, d, &[(share, c)], &value, &label.to_lowercase());
                ui.ring(ui.x0 + ui.w * 3 / 4, y + h / 2, d, &[(last, cm)], &pct(last), &t("popup.memory").to_lowercase());
                ui.y = y + h + ui.t.s(4.0);
                let (x, w) = (ui.x0 + ui.w / 2, ui.w / 2);
                if !ui.bare && mem_total > 0 {
                    ui.tips_for_rect(x, y, w, h, mem_text(last));
                }
            }),
            "two" => self.card_to(true, |ui| {
                let h = if ui.bare { 0.4 } else { 1.0 };
                ui.small_head(&label, &value, false);
                let rect = ui.sub_plot(46.0 * if ui.bare { h * 2.6 } else { h });
                ui.area(rect, &load, cl);
                ui.probe(rect, false, load.len(), &[Line { v: &load, c: cl, y: rect.1, h: rect.3, down: false }], |at| at(&load).map(|v| format!("{label}: {}", pct(v))).unwrap_or_default());
                ui.space(7.0);
                ui.small_head(mem_label, &mem.last().map(|v| pct(*v)).unwrap_or_else(|| "\u{2014}".into()), false);
                let rect = ui.sub_plot(46.0 * if ui.bare { h * 2.6 } else { h });
                ui.area(rect, &mem, cm);
                ui.probe(rect, false, mem.len(), &[Line { v: &mem, c: cm, y: rect.1, h: rect.3, down: false }], |at| at(&mem).map(mem_text).unwrap_or_default());
            }),
            _ => self.card_to(true, |ui| {
                ui.big_value(&label, &value, ink);
                if !ui.bare {
                    ui.legend(&[(&label, cl), (mem_label, cm)]);
                }
                let rect = ui.plot(66.0);
                let (x, y, w, h) = rect;
                let columns = how == "columns";
                if columns {
                    ui.columns(rect, load.len(), &[(&load, cl)], &[]);
                } else {
                    ui.area(rect, &load, cl);
                }
                let lw = (ui.t.scale * 1.3).max(1.0);
                ui.c.area_chart(x, y, w, h, &mem, cm, 0.0, lw);
                let lines = [Line { v: &load, c: cl, y, h, down: false }, Line { v: &mem, c: cm, y, h, down: false }];
                ui.probe(rect, columns, load.len(), if columns { &[] } else { &lines }, both);
            }),
        }
    }

    /// A smaller graph from edge to edge, one of several in a card.
    fn sub_plot(&mut self, dip: f32) -> Rect {
        let edge = if self.bare { 0 } else { self.inset - 1 };
        let h = self.t.s(dip);
        let rect = (self.x0 - edge, self.y, self.w + edge * 2, h);
        self.y += h;
        self.grid(rect);
        rect
    }

    /// A row with a small graph between its name and its value.
    fn lane(&mut self, label: &str, value: &str, hist: &[f32], color: Color, lanes: usize, tip: &dyn Fn(f32) -> String) {
        let (f, fb) = (self.font(12.0, FW_NORMAL), self.font(12.0, FW_SEMIBOLD));
        // a picture is filled by the lanes there are
        let h = self.t.s(if self.bare { (140.0 / lanes.max(1) as f32 - 5.0).clamp(18.0, 60.0) } else { 24.0 });
        let lh = self.c.measure_text("Xg", f).1;
        let (left, right) = (self.w * 36 / 100, self.t.s(42.0).max(self.c.measure_text(value, fb).0 + self.t.s(8.0)));
        self.clipped(label, self.x0, self.y + (h - lh) / 2, left - self.t.s(8.0), f, self.t.text);
        let vw = self.c.measure_text(value, fb).0;
        self.c.draw_text(value, self.x0 + self.w - vw, self.y + (h - lh) / 2, fb, self.t.text);
        let rect = (self.x0 + left, self.y, self.w - left - right, h - self.t.s(2.0));
        self.c.fill_rect(rect.0, rect.1 + rect.3, rect.2, 1, self.t.text.alpha(0.1));
        self.area(rect, hist, color);
        self.probe(rect, false, hist.len(), &[], |at| at(hist).map(tip).unwrap_or_default());
        self.y += h + self.t.s(5.0);
    }

    fn engines(&mut self, m: &MetricsData) {
        let color = self.colors().0;
        let ink = self.t.usage(m.gpu.unwrap_or(0.0), self.t.text);
        let now = m.gpu.filter(|_| !m.offline).map(pct).unwrap_or_else(|| "\u{2014}".into());
        self.card(|ui| {
            ui.big_value(&t("popup.load"), &now, ink);
            ui.space(if ui.bare { 0.0 } else { 6.0 });
            if m.gpu_engines.is_empty() {
                // a machine that does not tell its engines apart
                let hist = vec_of(&m.gpu_history);
                ui.lane(&t("popup.load"), &now, &hist, color, 1, &pct);
            }
            for (engine, v) in &m.gpu_engines {
                let hist = m.engine_histories.iter().find(|h| h.0 == *engine).map(|h| vec_of(&h.1)).unwrap_or_default();
                ui.lane(&engine_name(*engine).2, &pct(*v), &hist, color, m.gpu_engines.len(), &pct);
            }
        });
    }

    // ------------------------------------------------------------ two rates

    pub(super) fn net_graph(&mut self, m: &MetricsData) {
        let how = self.prefs.chart("net");
        let bits = self.t.net_bits;
        // a click on a value switches its line
        let on = (self.t.net_rx, self.t.net_tx);
        let a: Vec<f32> = m.net_history.iter().map(|v| v.0).collect();
        let b: Vec<f32> = m.net_history.iter().map(|v| v.1).collect();
        self.rates(how, [&t("popup.download"), &t("popup.upload")], (m.net_rx, m.net_tx), [&a, &b], on, Some([Action::ToggleNetSeries(true), Action::ToggleNetSeries(false)]), &|v| format_net_rate(v, bits), 10.0 * 1024.0);
    }

    pub(super) fn disk_graph(&mut self, m: &MetricsData) {
        let how = self.prefs.chart("disk");
        if how == "disks" {
            self.disk_lanes(m);
            return;
        }
        let a: Vec<f32> = m.disk_history.iter().map(|v| v.0).collect();
        let b: Vec<f32> = m.disk_history.iter().map(|v| v.1).collect();
        self.rates(how, [&t("popup.read"), &t("popup.write")], (m.disk_read, m.disk_write), [&a, &b], (true, true), None, &format_bytes_rate, 1024.0 * 1024.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn rates(&mut self, how: &str, names: [&str; 2], now: (f64, f64), series: [&Vec<f32>; 2], on: (bool, bool), actions: Option<[Action; 2]>, rate: &dyn Fn(f64) -> String, floor: f32) {
        let (ca, cb) = self.colors();
        let empty = Vec::new();
        let (a, b) = (if on.0 { series[0] } else { &empty }, if on.1 { series[1] } else { &empty });
        let len = a.len().max(b.len());
        let top = |v: &[f32]| v.iter().cloned().fold(floor, f32::max);
        let both = |at: &dyn Fn(&[f32]) -> Option<f32>| {
            let mut parts = Vec::new();
            for (name, v) in [(names[0], a), (names[1], b)] {
                if let Some(v) = at(v) {
                    parts.push(format!("{name}: {}", rate(v as f64)));
                }
            }
            parts.join(" \u{00B7} ")
        };
        let note = |v: f32| tf("popup.scale", &[("rate", &rate(v as f64))]);
        let actions = actions.map_or([None, None], |[x, y]| [Some(x), Some(y)]);
        if how == "off" {
            // the values stay: nothing else in the popup says them
            let [x, y] = actions;
            self.card(|ui| {
                ui.two_values([(names[0], &rate(now.0), ca, on.0, x), (names[1], &rate(now.1), cb, on.1, y)]);
                ui.space(2.0);
            });
            return;
        }
        self.card_to(true, |ui| {
            let [x, y] = actions;
            ui.two_values([(names[0], &rate(now.0), ca, on.0, x), (names[1], &rate(now.1), cb, on.1, y)]);
            match how {
                "two" => {
                    for (name, v, c) in [(names[0], a, ca), (names[1], b, cb)] {
                        let max = top(v);
                        if !ui.bare {
                            ui.small_head(name, &note(max), true);
                        }
                        let rect = ui.sub_plot(if ui.bare { 64.0 } else { 42.0 });
                        let s = scaled(v, max);
                        ui.area(rect, &s, c);
                        ui.probe(rect, false, v.len(), &[], |at| at(v).map(|v| format!("{name}: {}", rate(v as f64))).unwrap_or_default());
                        if c == ca && a.as_ptr() != b.as_ptr() {
                            ui.space(if ui.bare { 12.0 } else { 7.0 });
                        }
                    }
                }
                "mirror" => {
                    let max = top(a).max(top(b));
                    let rect = ui.plot(88.0);
                    let (x, y, w, h) = rect;
                    let (sa, sb) = (scaled(a, max), scaled(b, max));
                    // disks in columns, the network in areas: as their pictures show them
                    if ui.kind == Kind::Disk {
                        ui.columns(rect, len, &[(&sa, ca)], &[(&sb, cb)]);
                        ui.probe(rect, true, len, &[], both);
                    } else {
                        let half = h / 2;
                        ui.area((x, y, w, half), &sa, ca);
                        ui.area_dir((x, y + half, w, h - half), &sb, cb, true);
                        ui.c.fill_rect(x, y + half, w, 1, ui.t.text.alpha(0.18));
                        ui.probe(rect, false, len, &[], both);
                    }
                    ui.scale_note(rect, &note(max));
                }
                "sum" => {
                    let max = a.iter().zip(b.iter()).map(|(x, y)| x + y).fold(floor, f32::max);
                    let rect = ui.plot(72.0);
                    ui.columns(rect, len, &[(&scaled(a, max), ca), (&scaled(b, max), cb)], &[]);
                    ui.probe(rect, true, len, &[], both);
                    ui.scale_note(rect, &note(max));
                }
                "log" => {
                    // from 1 KB/s up, a tenfold step per line: small and large rates in one view
                    let max = top(a).max(top(b));
                    let hi = max.log10().ceil().max(6.0);
                    let lo = 3.0f32;
                    let h = ui.tall(88.0);
                    let edge = if ui.bare { 0 } else { ui.inset - 1 };
                    // the rates of the lines stand left of the graph
                    let left = if ui.bare { 0 } else { ui.t.s(56.0) };
                    let rect = (ui.x0 - edge + left, ui.y, ui.w + edge * 2 - left, h);
                    ui.y += h;
                    let f = ui.font(11.0, FW_NORMAL);
                    for k in (lo as i32 + 1)..hi as i32 {
                        let ly = rect.1 + h - ((k as f32 - lo) / (hi - lo) * h as f32) as i32;
                        ui.c.fill_rect(rect.0, ly, rect.2, 1, ui.t.text.alpha(0.08));
                        if !ui.bare {
                            // round numbers of the unit in use: 100 KB, not 98
                            let text = rate(1024f64.powi(k / 3) * 10f64.powi(k % 3));
                            let (tw, th) = ui.c.measure_text(&text, f);
                            ui.c.draw_text(&text, rect.0 - ui.t.s(5.0) - tw, ly - th / 2, f, ui.t.dim);
                        }
                    }
                    let log = |v: &[f32]| -> Vec<f32> { v.iter().map(|x| ((x.max(1.0).log10() - lo) / (hi - lo)).clamp(0.0, 1.0)).collect() };
                    let lw = ui.t.scale * 1.5;
                    for (v, c) in [(log(a), ca), (log(b), cb)] {
                        ui.c.area_chart(rect.0, rect.1, rect.2, rect.3, &v, c, 0.0, lw);
                    }
                    ui.probe(rect, false, len, &[], both);
                }
                _ => {
                    let max = top(a).max(top(b));
                    let rect = ui.plot(72.0);
                    let (sa, sb) = (scaled(a, max), scaled(b, max));
                    ui.area(rect, &sa, ca);
                    ui.area(rect, &sb, cb);
                    ui.scale_note(rect, &note(max));
                    if let Some(mx) = ui.mouse.map(|m| m.0) {
                        // the dots sit on the scaled lines, the text reads the rates
                        let at = |v: &[f32]| series_index(v.len(), rect.2, mx - rect.0).map(|i| v[i]);
                        let dots: Vec<([f32; 1], Color)> = [(at(&sa), ca), (at(&sb), cb)].into_iter().filter_map(|(v, c)| v.map(|v| ([v], c))).collect();
                        let lines: Vec<Line> = dots.iter().map(|(v, c)| Line { v, c: *c, y: rect.1, h: rect.3, down: false }).collect();
                        ui.probe(rect, false, len, &lines, both);
                    } else {
                        ui.probe(rect, false, len, &[], both);
                    }
                }
            }
        });
    }

    fn disk_lanes(&mut self, m: &MetricsData) {
        let (color, cb) = self.colors();
        let sums: Vec<Vec<f32>> = (0..m.disks.len()).map(|i| m.disk_histories.get(i).map(|h| h.iter().map(|v| v.0 + v.1).collect()).unwrap_or_default()).collect();
        let max = sums.iter().flatten().cloned().fold(1024.0 * 1024.0, f32::max);
        self.card(|ui| {
            ui.two_values([(&t("popup.read"), &format_bytes_rate(m.disk_read), color, true, None), (&t("popup.write"), &format_bytes_rate(m.disk_write), cb, true, None)]);
            for (d, v) in m.disks.iter().zip(&sums) {
                let value = d.active.map(pct).unwrap_or_else(|| "\u{2014}".into());
                let hist = scaled(v, max);
                ui.lane(&d.model, &value, &hist, color, m.disks.len(), &|x| format_bytes_rate((x * max) as f64));
            }
        });
    }

    // ------------------------------------------------------------ cores

    /// What a core is called: "CPU 5 (E, SMT)".
    fn core_name(m: &MetricsData, i: usize) -> String {
        let top = m.cpu_classes.iter().cloned().max().unwrap_or(0);
        let class = m.cpu_classes.get(i).cloned().unwrap_or(top);
        let id = m.cpu_ids.get(i).map_or(i, |d| *d as usize);
        let name = tf("popup.cpu_n", &[("n", &id.to_string())]);
        let mut tags: Vec<&str> = Vec::new();
        if m.cpu_hybrid() {
            tags.push(if class == top { "P" } else { "E" });
        }
        if m.cpu_smt.get(i).cloned().unwrap_or(false) {
            tags.push("SMT");
        }
        if tags.is_empty() { name } else { format!("{name} ({})", tags.join(", ")) }
    }

    /// Short names for the small pictures: "P1", "E3", or the number.
    fn core_tags(m: &MetricsData) -> Vec<String> {
        let top = m.cpu_classes.iter().cloned().max().unwrap_or(0);
        let hybrid = m.cpu_hybrid();
        let (mut p, mut e) = (0, 0);
        (0..m.cpu_cores.len())
            .map(|i| {
                if !hybrid {
                    m.cpu_ids.get(i).map_or(i, |d| *d as usize).to_string()
                } else if m.cpu_classes.get(i).cloned().unwrap_or(top) == top {
                    p += 1;
                    format!("P{p}")
                } else {
                    e += 1;
                    format!("E{e}")
                }
            })
            .collect()
    }

    fn core_history(m: &MetricsData, i: usize) -> Vec<f32> {
        let id = m.cpu_ids.get(i).map_or(i, |d| *d as usize);
        m.core_histories.get(id).map(vec_of).unwrap_or_default()
    }

    pub(super) fn cores_graph(&mut self, m: &MetricsData) {
        let n = m.cpu_cores.len();
        let how = self.prefs.chart("cores");
        if how == "off" || n == 0 {
            return;
        }
        self.card(|ui| {
            ui.space(if ui.bare { 0.0 } else { 2.0 });
            match how {
                "heat" => ui.core_heat(m),
                "mini" | "tiles" => ui.core_tiles(m, how == "mini"),
                _ => ui.core_bars(m),
            }
            if ui.bare || how == "bars" && m.cpu_hybrid() {
                return;
            }
            // how many there are, where the bars' own captions do not say it
            let sockets = if m.cpu_sockets > 1 { tf("popup.sockets_suffix", &[("n", &m.cpu_sockets.to_string())]) } else { String::new() };
            let text = if m.cpu_hybrid() {
                let (p, e, _, _) = m.cpu_pe();
                tf("popup.cores_pe", &[("p", &p.to_string()), ("e", &e.to_string()), ("sockets", &sockets)])
            } else {
                tf("popup.cores", &[("n", &n.to_string()), ("sockets", &sockets)])
            };
            let f = ui.font(12.0, FW_NORMAL);
            let (_, h) = ui.clipped(&text, ui.x0, ui.y, ui.w, f, ui.t.dim);
            ui.y += h;
        });
    }

    /// Bars; the two threads of an SMT core sit close together with the virtual one lighter,
    /// E-cores are lighter too, and the core kinds and processors stand apart.
    fn core_bars(&mut self, m: &MetricsData) {
        let n = m.cpu_cores.len();
        let breaks = m.cpu_breaks();
        let has_smt = m.cpu_smt.iter().any(|s| *s);
        let gap_core = if n > 48 { 1 } else if has_smt { self.t.s(4.0) } else { self.t.s(3.0) };
        let gap_thread = self.t.s(1.0).max(1);
        let gap_group = self.t.s(14.0);
        let smt = |i: usize| m.cpu_smt.get(i).cloned().unwrap_or(false);
        let gap_at = |i: usize| -> i32 {
            if i == 0 { 0 } else if breaks[i] { gap_group } else if smt(i) { gap_thread } else { gap_core }
        };
        let gaps: i32 = (0..n).map(gap_at).sum();
        let bars = (self.w - gaps).max(n as i32) as f32;
        let h = self.tall(36.0);
        let top = m.cpu_classes.iter().cloned().max().unwrap_or(0);
        let hybrid = m.cpu_hybrid();
        let (y, f) = (self.y, self.font(12.0, FW_NORMAL));
        let mut offset = 0;
        // (from, to, class) of every group, for its caption
        let mut groups: Vec<(i32, i32, u8, usize)> = Vec::new();
        for (i, v) in m.cpu_cores.iter().enumerate() {
            let class = m.cpu_classes.get(i).cloned().unwrap_or(top);
            offset += gap_at(i);
            // the widths share the rounding, so that the bars end at the edge
            let a = (bars * i as f32 / n as f32).round() as i32;
            let b = (bars * (i + 1) as f32 / n as f32).round() as i32;
            let (x, bw) = (self.x0 + offset + a, (b - a).max(1));
            let mut col = self.load_color(*v);
            if class != top {
                col = col.alpha(0.6);
            }
            if smt(i) {
                col = col.alpha(0.55);
            }
            let r = (self.t.scale * 2.0).min(bw as f32 / 2.0);
            self.c.fill_round_rect(x, y, bw, h, r, self.t.text.alpha(0.07));
            self.c.fill_bar(x, y + h, bw, (v * h as f32).max(1.0), col);
            if !self.bare {
                self.tips.push(Tip { ax: None, x, y, w: bw, h, font: f, text: format!("{}: {}", Self::core_name(m, i), pct(*v)) });
            }
            match groups.last_mut() {
                Some(g) if !breaks[i] => (g.1, g.3) = (x + bw, g.3 + 1),
                _ => groups.push((x, x + bw, class, 1)),
            }
        }
        self.y += h + self.t.s(3.0);
        if hybrid && !self.bare {
            let mut th = 0;
            for (from, to, class, count) in groups {
                let text = tf(if class == top { "popup.p_cores" } else { "popup.e_cores" }, &[("n", &count.to_string())]);
                // a narrow group's caption may run into the gap
                th = self.clipped(&text, from, self.y, to - from + gap_group - self.t.s(4.0), f, self.t.dim).1;
            }
            self.y += th;
        }
    }

    /// Every core a line of cells through time, the busier the stronger.
    fn core_heat(&mut self, m: &MetricsData) {
        let n = m.cpu_cores.len();
        let breaks = m.cpu_breaks();
        let hybrid = m.cpu_hybrid();
        let top = m.cpu_classes.iter().cloned().max().unwrap_or(0);
        let left = if hybrid { self.t.s(18.0) } else { 0 };
        let row = (self.tall(126.0) / n as i32).clamp(2, self.t.s(12.0));
        let gap = if row >= 5 { self.t.s(1.0).max(1) } else { 0 };
        let cols = column_layout((0..n).map(|i| Self::core_history(m, i).len()).max().unwrap_or(0)).1;
        let step = (self.w - left) as f32 / cols as f32;
        let f = self.font(12.0, FW_NORMAL);
        let mut group_top = self.y;
        for i in 0..n {
            if breaks[i] {
                self.y += self.t.s(6.0);
                group_top = self.y;
            }
            let hist = Self::core_history(m, i);
            let list = buckets(hist.len(), self.samples);
            for (k, &(a, b)) in list.iter().enumerate() {
                let k = cols - list.len().min(cols) + k;
                let (cx, cx2) = (self.x0 + left + (step * k as f32).round() as i32, self.x0 + left + (step * (k + 1) as f32).round() as i32);
                let v = mean(&hist[a..b]).clamp(0.0, 1.0);
                let c = self.load_color(v).alpha(0.07 + 0.93 * v.powf(0.8));
                self.c.fill_rect(cx, self.y, (cx2 - cx - gap).max(1), row - gap, c);
            }
            if !self.bare {
                self.tips.push(Tip { ax: None, x: self.x0, y: self.y, w: self.w, h: row, font: f, text: format!("{}: {}", Self::core_name(m, i), pct(m.cpu_cores[i])) });
            }
            self.y += row;
            // the group's letter beside its middle
            if hybrid && (i + 1 == n || breaks[i + 1]) {
                let letter = if m.cpu_classes.get(i).cloned().unwrap_or(top) == top { "P" } else { "E" };
                let th = self.c.measure_text(letter, f).1;
                self.c.draw_text(letter, self.x0, group_top + (self.y - group_top - th) / 2, f, self.t.dim);
            }
        }
        self.space(3.0);
    }

    /// Every core a tile: with its small graph, or coloured by its load with the number.
    fn core_tiles(&mut self, m: &MetricsData, graphs: bool) {
        let n = m.cpu_cores.len();
        let cols = match (n, graphs) {
            (0..=8, _) => 4,
            (_, true) if n <= 20 => 5,
            (_, false) if n <= 21 => 7,
            _ if n <= 48 => 8,
            _ => 12,
        };
        let gap = self.t.s(3.0);
        let rows = (n as i32 + cols - 1) / cols;
        let h = if self.bare { self.tall(0.0) / rows - gap } else { self.t.s(if n > 48 { 22.0 } else if graphs { 34.0 } else { 38.0 }) };
        let tags = Self::core_tags(m);
        let color = self.colors().0;
        let (f, fb) = (self.font(10.0, FW_NORMAL), self.font(12.0, FW_SEMIBOLD));
        let r = self.t.s(3.0) as f32;
        let top = self.y;
        for (i, v) in m.cpu_cores.iter().enumerate() {
            let (cx, cy) = (i as i32 % cols, i as i32 / cols);
            let x = self.x0 + (self.w + gap) * cx / cols;
            let w = self.x0 + (self.w + gap) * (cx + 1) / cols - gap - x;
            let y = top + cy * (h + gap);
            if graphs {
                self.c.fill_round_rect(x, y, w, h, r, self.t.text.alpha(0.04));
                let hist = Self::core_history(m, i);
                self.area((x, y, w, h), &hist, color);
                if n <= 48 {
                    self.c.draw_text(&tags[i], x + self.t.s(4.0), y + self.t.s(1.0), f, self.t.dim);
                }
            } else {
                let c = self.load_color(*v).alpha(0.10 + 0.55 * v.clamp(0.0, 1.0));
                self.c.fill_round_rect(x, y, w, h, r, c);
                let text = pct(*v);
                let (tw, th) = self.c.measure_text(&text, fb);
                if n <= 48 {
                    let (lw, lh) = self.c.measure_text(&tags[i], f);
                    let ty = y + (h - th - lh) / 2;
                    self.c.draw_text(&tags[i], x + (w - lw) / 2, ty, f, self.t.dim);
                    self.c.draw_text(&text, x + (w - tw) / 2, ty + lh, fb, self.t.text);
                } else {
                    self.c.draw_text_clipped(&text, x + ((w - tw) / 2).max(0), y + (h - th) / 2, w, fb, self.t.text);
                }
            }
            if !self.bare {
                let font = self.font(12.0, FW_NORMAL);
                self.tips.push(Tip { ax: None, x, y, w, h, font, text: format!("{}: {}", Self::core_name(m, i), pct(*v)) });
            }
        }
        self.y = top + rows * (h + gap) + self.t.s(2.0);
    }

    // ------------------------------------------------------------ parts of a whole

    /// Rows naming the parts of a whole: swatch, name, amount, share.
    pub(super) fn part_rows(&mut self, parts: &[(String, String, f32, Color)]) {
        let f = self.font(if self.bare { 12.0 } else { 14.0 }, FW_NORMAL);
        let gap = self.t.s(if self.bare { 2.0 } else { 6.0 });
        let (sw, pw) = (self.t.s(10.0), self.t.s(44.0));
        for (label, value, share, color) in parts {
            let (vw, h) = self.c.measure_text(value, f);
            self.c.fill_round_rect(self.x0, self.y + (h - sw) / 2, sw, sw, self.t.s(2.0) as f32, *color);
            let left = sw + self.t.s(8.0);
            self.clipped(label, self.x0 + left, self.y, self.w - left - vw - pw - self.t.s(8.0), f, self.t.dim);
            self.c.draw_text(value, self.x0 + self.w - pw - vw, self.y, f, self.t.text);
            let p = pct(*share);
            let w = self.c.measure_text(&p, f).0;
            self.c.draw_text(&p, self.x0 + self.w - w, self.y, f, self.t.dim);
            self.y += h + gap;
        }
    }

    /// A pie (or, with `hole` texts, a ring) with the parts named beside it. The part under the
    /// mouse is lighter and slightly larger, its name in the text colour.
    pub(super) fn pie(&mut self, slices: &[(String, String, f32, Color)], hole: Option<&str>) {
        let total: f32 = slices.iter().map(|s| s.2).sum();
        if total <= 0.0 {
            return;
        }
        let d = self.t.s(if self.bare { 116.0 } else { 104.0 });
        let r = d as f32 / 2.0;
        let top = self.y + self.t.s(3.0);
        let room = if self.bare { self.tall(0.0) } else { d };
        let (cx, cy) = ((self.x0 + self.t.s(3.0)) as f32 + r, top as f32 + room as f32 / 2.0);
        let tau = std::f32::consts::PI * 2.0;
        let inner = r * 0.66;
        let gap = self.t.scale * 1.5 / r;
        let mut a = 0.0f32;
        let mut geom = PieGeom { cx, cy, r, slices: Vec::new() };
        for (i, (_, _, v, col)) in slices.iter().enumerate() {
            let end = if i + 1 == slices.len() { tau } else { a + tau * v / total };
            let (rr, c) = if self.hover == Some(i) { (r + self.t.s(3.0) as f32, lighten(*col)) } else { (r, *col) };
            // a hair of the card between the parts
            let to = if slices.len() > 1 { end - gap } else { end };
            if to > a {
                match hole {
                    Some(_) => self.c.fill_ring(cx, cy, rr, inner, a, to, c),
                    None => self.c.fill_pie(cx, cy, rr, a, to, c),
                }
            }
            geom.slices.push((a, end));
            a = end;
        }
        if let Some(text) = hole {
            let mut f = self.font(18.0, FW_SEMIBOLD);
            if self.c.measure_text(text, f).0 as f32 > inner * 1.7 {
                f = self.font(14.0, FW_SEMIBOLD);
            }
            let (tw, th) = self.c.measure_text(text, f);
            self.c.draw_text(text, cx as i32 - tw / 2, cy as i32 - th / 2, f, self.t.text);
        }
        let f = self.font(12.0, FW_NORMAL);
        let lx = d + self.t.s(24.0);
        let sw = self.t.s(8.0);
        let step = self.c.measure_text("Xg", f).1 + self.t.s(6.0);
        // centred on the pie
        let mut ly = top + ((room - step * slices.len() as i32) / 2).max(0) + self.t.s(3.0);
        for (i, (label, value, _, col)) in slices.iter().enumerate() {
            let (vw, th) = self.c.measure_text(value, f);
            self.c.fill_round_rect(self.x0 + lx, ly + (th - sw) / 2, sw, sw, self.t.s(2.0) as f32, *col);
            let left = lx + sw + self.t.s(8.0);
            let colour = if self.hover == Some(i) { self.t.text } else { self.t.dim };
            self.clipped(label, self.x0 + left, ly, self.w - left - vw - self.t.s(6.0), f, colour);
            self.c.draw_text(value, self.x0 + self.w - vw, ly, f, self.t.text);
            ly += step;
        }
        self.y = (top + room + self.t.s(6.0)).max(ly + self.t.s(2.0));
        if !self.bare {
            self.pie = Some(geom);
        }
    }

    /// Where the physical memory goes: the programs' private sets, the kernel pools, the rest of
    /// "used" (driver-locked pages such as VM memory, shared and mapped pages) and what is still
    /// available (the standby file cache lives in there).
    pub(super) fn mem_graph(&mut self, m: &MetricsData) {
        let how = self.prefs.chart("mem");
        if how == "off" || m.mem_processes == 0 || m.mem.total == 0 {
            return;
        }
        if !self.bare {
            let strip = vec![(t("settings.look_pie"), how == "pie" || how == "ring", Action::MemBar(false)), (t("settings.look_bar"), how == "bar", Action::MemBar(true))];
            self.section_with(&t("popup.where_it_goes"), &[strip]);
        }
        let (programs, kernel, other) = m.mem_parts();
        // red, not the accent: a dark system accent vanishes on the dark popup
        let [c1, c2, c3] = self.part_colors3();
        let total = m.mem.total;
        let part = |name: &str, v: u64, c: Color| (t(name), format_bytes(v), (v as f64 / total as f64) as f32, c);
        let parts = [
            part("popup.processes_private", programs, c1),
            part("popup.kernel_pools", kernel, c2),
            part("popup.other_memory", other, c3),
            part("popup.available_memory", total - m.mem.used.min(total), self.t.dim.alpha(0.45)),
        ];
        let cache = |ui: &mut Self| {
            if !ui.bare && !ui.prefs.hidden.contains("mem.file_cache") {
                ui.row(&t("popup.file_cache"), &format_bytes(m.mem_cache));
            }
        };
        if how == "time" {
            let hist: Vec<[f32; 3]> = m.mem_parts_history.iter().cloned().collect();
            let layer = |n: usize| -> Vec<f32> { hist.iter().map(|p| p[..n].iter().sum()).collect() };
            let (l1, l2, l3) = (layer(1), layer(2), layer(3));
            let label = |i: usize| parts[i].0.clone();
            self.card_to(true, |ui| {
                if !ui.bare {
                    ui.legend(&[(&label(0), c1), (&label(1), c2), (&label(2), c3)]);
                    cache(ui);
                }
                let rect = ui.plot(88.0);
                let (x, y, w, h) = rect;
                // solid layers, each over the lower part of the one before
                for (v, c) in [(&l3, c3), (&l2, c2), (&l1, c1)] {
                    ui.c.area_chart_ex(x, y, w, h, v, c, 1.0, true, false, 1.0);
                }
                ui.probe(rect, false, hist.len(), &[], |at| match (at(&l1), at(&l2), at(&l3)) {
                    (Some(a), Some(b), Some(c)) => {
                        let size = |v: f32| format_bytes((v.max(0.0) as f64 * total as f64) as u64);
                        format!("{}: {} \u{00B7} {}: {} \u{00B7} {}: {}", label(0), size(a), label(1), size(b - a), label(2), size(c - b))
                    }
                    _ => String::new(),
                });
            });
            return;
        }
        self.card(|ui| {
            match how {
                "bar" => {
                    if ui.bare {
                        ui.space(18.0);
                    }
                    let slices: Vec<(String, u64, Color)> = [programs, kernel, other, total - m.mem.used.min(total)].iter().zip(&parts).map(|(v, p)| (p.0.clone(), *v, p.3)).collect();
                    ui.stacked_bar(&slices);
                    ui.part_rows(&parts);
                }
                "ring" => ui.pie(&parts, Some(&pct(m.mem.pct))),
                _ => ui.pie(&parts, None),
            }
            cache(ui);
        });
    }

    /// Three colours for the parts of the memory: the usual ones or steps of the chosen pair.
    fn part_colors3(&self) -> [Color; 3] {
        if self.prefs.look(self.kind).palette == 0 {
            return [Color::rgb(0xFF, 0x45, 0x3A), Color::rgb(0xAF, 0x52, 0xDE), Color::rgb(0xFF, 0x95, 0x00)];
        }
        let (a, b) = self.colors();
        [a, crate::canvas::mix_color(a, b, 0.5), b]
    }
}

/// An engine of a GPU: its row key, shown at once by default, its name.
pub(super) fn engine_name(engine: crate::metrics::gpu::Engine) -> (&'static str, bool, String) {
    use crate::metrics::gpu::Engine;
    match engine {
        Engine::Graphics => ("gpu.engine_3d", true, "3D".to_string()),
        Engine::Compute => ("gpu.engine_compute", true, t("popup.engine_compute")),
        Engine::Copy => ("gpu.engine_copy", true, t("popup.engine_copy")),
        Engine::Decode => ("gpu.engine_decode", true, t("popup.engine_decode")),
        Engine::Encode => ("gpu.engine_encode", true, t("popup.engine_encode")),
        Engine::Codec => ("gpu.engine_codec", true, t("popup.engine_codec")),
        Engine::Other => ("gpu.engine_other", false, t("popup.engine_other")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_keep_their_samples() {
        // few samples: a column each
        assert_eq!(buckets(3, 100), vec![(0, 1), (1, 2), (2, 3)]);
        assert!(buckets(0, 5).is_empty());
        // a full history: never more columns than there is room for, none empty, all at the end
        for at in 360..400 {
            let b = buckets(360, at);
            assert!(b.len() <= COLUMNS && b.iter().all(|r| r.1 > r.0));
            assert_eq!(b.last().unwrap().1, 360);
        }
        // one sample later the groups moved with their samples: same absolute borders
        let abs = |at: u64| -> Vec<u64> { buckets(360, at).iter().skip(1).map(|r| at - 360 + r.0 as u64).collect() };
        let (a, b) = (abs(1000), abs(1001));
        assert!(a.iter().filter(|x| b.contains(x)).count() >= a.len() - 1);
    }

    #[test]
    fn unknown_graph_kinds_fall_back() {
        let mut p = Prefs::default();
        assert_eq!(p.chart("load"), "area");
        p.charts.insert("load".into(), "ring".into());
        assert_eq!(p.chart("load"), "ring");
        p.charts.insert("load".into(), "from the future".into());
        assert_eq!(p.chart("load"), "area");
        p.charts.insert("load".into(), "off".into());
        assert_eq!(p.chart("load"), "off");
        assert_eq!(p.rows(Kind::Cpu), 8);
        p.look.insert("cpu".into(), PopupLook { processes: Some(0), ..Default::default() });
        assert_eq!(p.rows(Kind::Cpu), 0);
    }
}
