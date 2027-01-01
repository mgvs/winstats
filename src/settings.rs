//! The settings window: pages of cards on the right of a navigation list, drawn by winstats
//! itself like the popups. The pages of the modules show the popup live as it will look.
//!
//! Drawing gives a list of clickable places, each with an `Act`; `run` carries one out, mostly
//! through the commands of the context menu, so both do the same.

use super::*;
use crate::canvas::{mix_color, FontSpec, FW_NORMAL, FW_SEMIBOLD};
use crate::metrics::MetricsData;
use crate::icons::Icon;
use crate::popup::preview::{self, More, Stage};
use crate::popup::{arrange, merge_order, Item, Prefs, GROUPS, PAIRS};
use std::collections::{BTreeMap, HashMap, HashSet};
use crate::config::PopupLook;
use windows::Win32::Graphics::Gdi::{ClientToScreen, InvalidateRect, MonitorFromPoint};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};

pub const CLASS: &str = "WinStatsSettings";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Strip,
    Module(Kind),
    Remotes,
    About,
    /// settings of one machine copied to others
    Copy,
}

/// What a click does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Page(Page),
    /// a command of the context menu
    Cmd(usize),
    /// a dropdown opens
    Menu(Vec<Opt>),
    Display(String),
    /// graph -> kind or "off"
    Chart(&'static str, &'static str),
    Palette(Kind, u8),
    Fill(Kind, &'static str),
    Grid(Kind),
    /// rows of the process list, 0 = none
    Rows(Kind, u32),
    /// an item of a popup on or off altogether
    Hide(String),
    /// an item at once or under "More"
    Fold(String),
    /// new order of the popup's items
    Order(Vec<String>),
    Reset(Kind),
    /// the machine whose settings the Remote page shows
    Machine(String),
    /// a command from a machine's submenu: its config key or beacon id, the item
    Remote(String, usize),
    /// a fold of the example popup
    More(String),
    Url(&'static str),
    /// the machine the module pages set up: None = this PC, else a remote machine's key
    Target(Option<String>),
    /// all settings of a remote machine: it becomes the target, its first module page opens
    Setup(String),
    /// the page that copies the target's settings to other machines
    CopyOpen,
    CopyMod(Kind),
    CopyTo(Option<String>),
    CopyLink(bool),
    CopyName,
    CopyRun,
    /// a remote machine follows a preset ("" = settings of its own)
    Preset(String, String),
    /// a remote machine starts a preset of its own, named in a dialog
    PresetNew(String),
}

/// An entry of a dropdown.
#[derive(Clone, Debug, PartialEq)]
pub struct Opt {
    pub label: String,
    pub on: bool,
    pub color: Option<Color>,
    pub act: Act,
}

fn opt(label: String, on: bool, act: Act) -> Opt {
    Opt { label, on, color: None, act }
}

/// What the pages read.
pub struct Model<'a> {
    pub cfg: &'a Config,
    pub m: &'a MetricsData,
    pub theme: Theme,
    pub hybrid: bool,
    pub splittable: bool,
    pub available: [bool; widgets::MODULE_COUNT],
    pub autostart: bool,
    pub update: Option<String>,
    pub remotes: Vec<RemoteEntry>,
    pub displays: Vec<(String, String)>,
    pub vertical: bool,
    pub strip_light: bool,
    /// the strip as it is on the taskbar now
    pub strip: Option<&'a Canvas>,
    /// where each machine's widgets are on the strip: machine (None = this PC), from, to
    pub parts: Vec<(Option<String>, i32, i32)>,
    /// the machine the module pages set up (None = this PC) and its latest data
    pub target: Option<String>,
    pub target_data: Option<&'a MetricsData>,
}

/// The copy page: from the target to the machines ticked.
#[derive(Clone, Debug, Default)]
struct CopyState {
    mods: Vec<Kind>,
    to: Vec<Option<String>>,
    link: bool,
    name: String,
    back: Option<Page>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Nav,
    Page,
    Preview,
}

#[derive(Clone)]
struct Spot {
    zone: Zone,
    /// in the zone's own coordinates
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    /// names the control for the keyboard focus, whatever its state
    id: String,
    act: Act,
}

/// A control at the right of a row.
enum Ctl {
    Check(bool, Act),
    Switch(bool, Act),
    Drop(String, Vec<Opt>),
    Button(String, Act),
    Text(String),
    Segments(Vec<(String, bool, Act)>),
    /// colour squares: one or two colours, chosen
    Swatches(Vec<(Color, Color, bool, Act)>),
    /// two arrows: up / down or left / right; None = the end is reached
    Arrows(bool, Option<Act>, Option<Act>),
    /// a tick mark, drawn from strokes (no symbol font needed)
    Tick,
}

const NAV_DIP: f32 = 224.0;
const NAV_SLIM_DIP: f32 = 56.0;
const PREVIEW_DIP: f32 = 400.0;
const ROW_DIP: f32 = 60.0;
const LINE_DIP: f32 = 42.0;

struct Shades {
    window: Color,
    page: Color,
    card: Color,
    line: Color,
    control: Color,
    control_line: Color,
    hover: Color,
    side: Color,
}

fn shades(light: bool) -> Shades {
    if light {
        Shades {
            window: Color::rgb(0xF0, 0xF3, 0xF8),
            page: Color::rgb(0xF9, 0xFA, 0xFC),
            card: Color::rgb(0xFF, 0xFF, 0xFF),
            line: Color::rgba(0, 0, 0, 20),
            control: Color::rgb(0xFE, 0xFE, 0xFE),
            control_line: Color::rgba(0, 0, 0, 38),
            hover: Color::rgba(0, 0, 0, 12),
            side: Color::rgb(0xDB, 0xE6, 0xF4),
        }
    } else {
        Shades {
            window: Color::rgb(0x20, 0x20, 0x22),
            page: Color::rgb(0x27, 0x28, 0x2B),
            card: Color::rgb(0x32, 0x33, 0x37),
            line: Color::rgba(255, 255, 255, 24),
            control: Color::rgb(0x3D, 0x3E, 0x43),
            control_line: Color::rgba(255, 255, 255, 34),
            hover: Color::rgba(255, 255, 255, 14),
            side: Color::rgb(0x1B, 0x24, 0x30),
        }
    }
}

/// Lays a page out on its canvas, top to bottom.
struct Pen<'a> {
    c: &'a mut Canvas,
    t: &'a Theme,
    sh: &'a Shades,
    zone: Zone,
    x0: i32,
    w: i32,
    y: i32,
    mouse: Option<(i32, i32)>,
    focus: Option<&'a str>,
    spots: Vec<Spot>,
    /// names of the controls start with the row they are in
    row: String,
    n: usize,
}

impl Pen<'_> {
    fn s(&self, dip: f32) -> i32 {
        self.t.s(dip)
    }

    fn font(&self, dip: f32, weight: i32) -> FontSpec {
        FontSpec { px: self.t.s(dip), weight }
    }

    fn over(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        self.mouse.map_or(false, |(mx, my)| mx >= x && mx < x + w && my >= y && my < y + h)
    }

    /// A clickable place; draws the focus ring when the keyboard is on it.
    fn spot(&mut self, x: i32, y: i32, w: i32, h: i32, act: Act) {
        let id = format!("{}#{}", self.row, self.n);
        self.n += 1;
        if self.focus == Some(id.as_str()) {
            let p = self.s(2.0);
            let r = self.s(5.0) as f32;
            for i in 0..self.s(2.0).max(1) {
                self.c.stroke_round_rect_r(x - p + i, y - p + i, w + (p - i) * 2, h + (p - i) * 2, r, self.t.text);
            }
        }
        self.spots.push(Spot { zone: self.zone, x, y, w, h, id, act });
    }

    fn begin(&mut self, row: &str) {
        self.row = row.to_string();
        self.n = 0;
    }

    /// `text` in lines of at most `w`.
    fn wrap(&mut self, text: &str, w: i32, f: FontSpec) -> Vec<String> {
        let mut out = vec![String::new()];
        for word in text.split(' ') {
            let line = out.last().unwrap();
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if line.is_empty() || self.c.measure_text(&longer, f).0 <= w {
                *out.last_mut().unwrap() = longer;
            } else {
                out.push(word.to_string());
            }
        }
        out
    }

    fn paragraph(&mut self, text: &str, x: i32, w: i32, f: FontSpec, color: Color) {
        for line in self.wrap(text, w, f) {
            let (_, h) = self.c.draw_text_clipped(&line, x, self.y, w, f, color);
            self.y += h;
        }
    }

    fn title(&mut self, text: &str, reset: Option<Act>) {
        let f = self.font(28.0, FW_SEMIBOLD);
        self.begin("title");
        let mut free = self.w;
        let h = self.c.measure_text(text, f).1;
        if let Some(act) = reset {
            let w = self.controls(self.x0 + self.w, self.y + h / 2, vec![Ctl::Button(t("settings.reset"), act)]);
            free -= w + self.s(16.0);
        }
        self.c.draw_text_clipped(text, self.x0, self.y, free, f, self.t.text);
        self.y += h + self.s(8.0);
    }

    /// A page title with buttons at the right.
    fn title_ex(&mut self, text: &str, buttons: Vec<Ctl>) {
        let f = self.font(28.0, FW_SEMIBOLD);
        self.begin("title");
        let h = self.c.measure_text(text, f).1;
        let w = self.controls(self.x0 + self.w, self.y + h / 2, buttons);
        self.c.draw_text_clipped(text, self.x0, self.y, self.w - w - self.s(16.0), f, self.t.text);
        self.y += h + self.s(8.0);
    }

    fn head(&mut self, text: &str) {
        self.y += self.s(12.0);
        let f = self.font(14.0, FW_SEMIBOLD);
        let (_, h) = self.c.draw_text_clipped(text, self.x0, self.y, self.w, f, self.t.text);
        self.y += h + self.s(6.0);
    }

    /// A section title with a checkbox in front and controls at the right.
    fn check_head(&mut self, text: &str, on: bool, act: Act, right: Vec<Ctl>) {
        self.y += self.s(12.0);
        self.begin(text);
        let f = self.font(14.0, FW_SEMIBOLD);
        let h = self.s(28.0);
        let cy = self.y + h / 2;
        self.checkbox(self.x0, cy, on, act);
        let w = if right.is_empty() { 0 } else { self.controls(self.x0 + self.w, cy, right) };
        let th = self.c.measure_text(text, f).1;
        let tx = self.x0 + self.s(28.0);
        self.c.draw_text_clipped(text, tx, cy - th / 2, self.w - self.s(28.0) - w, f, self.t.text);
        self.y += h + self.s(4.0);
    }

    fn checkbox(&mut self, x: i32, cy: i32, on: bool, act: Act) {
        let s = self.s(18.0);
        let y = cy - s / 2;
        let hover = self.over(x, y, s, s);
        let r = self.s(3.0) as f32;
        if on {
            self.c.fill_round_rect(x, y, s, s, r, if hover { self.t.accent.alpha(0.9) } else { self.t.accent });
            Icon::Check.draw(self.c, x + self.s(1.0), y + self.s(1.0), s - self.s(2.0), popup::cards::on_color(self.t.accent));
        } else {
            self.c.fill_round_rect(x, y, s, s, r, if hover { self.sh.hover } else { self.sh.control });
            self.c.stroke_round_rect_r(x, y, s, s, r, self.t.text.alpha(0.5));
        }
        self.spot(x, y, s, s, act);
    }

    /// Draw `list` so that it ends at `right`, centred on `cy`; returns the width taken.
    fn controls(&mut self, right: i32, cy: i32, list: Vec<Ctl>) -> i32 {
        let widths: Vec<i32> = list.iter().map(|c| self.width(c)).collect();
        let gap = self.s(8.0);
        let total = widths.iter().sum::<i32>() + gap * (list.len() as i32 - 1).max(0);
        let mut x = right - total;
        for (ctl, w) in list.into_iter().zip(widths) {
            self.control(x, cy, w, ctl);
            x += w + gap;
        }
        total
    }

    fn width(&mut self, c: &Ctl) -> i32 {
        let f = self.font(14.0, FW_NORMAL);
        match c {
            Ctl::Check(..) => self.s(18.0),
            Ctl::Switch(..) => self.s(40.0),
            Ctl::Drop(text, _) => (self.c.measure_text(text, f).0 + self.s(48.0)).clamp(self.s(168.0), self.s(270.0)),
            Ctl::Button(text, _) => self.c.measure_text(text, f).0 + self.s(28.0),
            Ctl::Text(text) => self.c.measure_text(text, f).0,
            Ctl::Segments(list) => {
                let f = self.font(12.0, FW_NORMAL);
                let texts: i32 = list.iter().map(|s| self.c.measure_text(&s.0, f).0).sum();
                texts + list.len() as i32 * self.s(22.0) + self.s(4.0)
            }
            Ctl::Swatches(list) => list.len() as i32 * self.s(if list.iter().any(|s| s.0 != s.1) { 44.0 } else { 34.0 }),
            Ctl::Arrows(..) => self.s(60.0),
            Ctl::Tick => self.s(16.0),
        }
    }

    fn control(&mut self, x: i32, cy: i32, w: i32, ctl: Ctl) {
        let f = self.font(14.0, FW_NORMAL);
        let r = self.s(4.0) as f32;
        match ctl {
            Ctl::Check(on, act) => self.checkbox(x, cy, on, act),
            Ctl::Switch(on, act) => {
                let h = self.s(20.0);
                let hover = self.over(x, cy - h / 2, w, h);
                popup::cards::switch(self.c, self.t, x, cy - h / 2, on, hover);
                self.spot(x, cy - h / 2, w, h, act);
            }
            Ctl::Drop(text, opts) => {
                let h = self.s(32.0);
                let y = cy - h / 2;
                self.box_(x, y, w, h);
                let th = self.c.measure_text(&text, f).1;
                self.c.draw_text_clipped(&text, x + self.s(12.0), cy - th / 2, w - self.s(40.0), f, self.t.text);
                self.arrow(x + w - self.s(18.0), cy, 2, self.t.dim);
                self.spot(x, y, w, h, Act::Menu(opts));
            }
            Ctl::Button(text, act) => {
                let h = self.s(32.0);
                let y = cy - h / 2;
                self.box_(x, y, w, h);
                let (tw, th) = self.c.measure_text(&text, f);
                self.c.draw_text(&text, x + (w - tw) / 2, cy - th / 2, f, self.t.text);
                self.spot(x, y, w, h, act);
            }
            Ctl::Text(text) => {
                let th = self.c.measure_text(&text, f).1;
                self.c.draw_text(&text, x, cy - th / 2, f, self.t.dim);
            }
            Ctl::Segments(list) => {
                let f = self.font(12.0, FW_NORMAL);
                let (h, edge) = (self.s(28.0), self.s(2.0));
                let y = cy - h / 2;
                self.c.fill_round_rect(x, y, w, h, r, self.t.text.alpha(0.07));
                let mut sx = x + edge;
                for (text, on, act) in list {
                    let (tw, th) = self.c.measure_text(&text, f);
                    let sw = tw + self.s(22.0);
                    let ir = self.s(3.0) as f32;
                    if on {
                        self.c.fill_round_rect(sx, y + edge, sw, h - edge * 2, ir, if self.t.light { WHITE } else { Color::rgba(255, 255, 255, 38) });
                        self.c.stroke_round_rect_r(sx, y + edge, sw, h - edge * 2, ir, self.t.text.alpha(0.13));
                    } else if self.over(sx, y, sw, h) {
                        self.c.fill_round_rect(sx, y + edge, sw, h - edge * 2, ir, self.sh.hover);
                    }
                    self.c.draw_text(&text, sx + self.s(11.0), cy - th / 2, f, if on { self.t.text } else { self.t.dim });
                    self.spot(sx, y, sw, h, act);
                    sx += sw;
                }
            }
            Ctl::Swatches(list) => {
                let two = list.iter().any(|s| s.0 != s.1);
                let (sw, sh, step) = if two { (self.s(38.0), self.s(28.0), self.s(44.0)) } else { (self.s(28.0), self.s(28.0), self.s(34.0)) };
                let y = cy - sh / 2;
                let mut sx = x + step - sw;
                for (a, b, on, act) in list {
                    let p = self.s(5.0);
                    if on {
                        self.c.stroke_round_rect_r(sx, y, sw, sh, r + 1.0, self.t.accent);
                        self.c.stroke_round_rect_r(sx + 1, y + 1, sw - 2, sh - 2, r, self.t.accent);
                    } else if self.over(sx, y, sw, sh) {
                        self.c.stroke_round_rect_r(sx, y, sw, sh, r + 1.0, self.t.dim.alpha(0.5));
                    }
                    let (ix, iy, iw, ih) = (sx + p, y + p, sw - p * 2, sh - p * 2);
                    self.c.fill_round_rect(ix, iy, iw, ih, self.s(2.0) as f32, a);
                    if a != b {
                        self.c.fill_rect(ix + iw / 2, iy, iw - iw / 2, ih, b);
                    }
                    // white on white and black on black still show
                    self.c.stroke_round_rect_r(ix, iy, iw, ih, self.s(2.0) as f32, self.t.text.alpha(0.12));
                    self.spot(sx, y, sw, sh, act);
                    sx += step;
                }
            }
            Ctl::Tick => {
                let sz = self.s(16.0);
                Icon::Check.draw(self.c, x, cy - sz / 2, sz, self.t.dim);
            }
            Ctl::Arrows(vertical, back, on) => {
                let (bw, h) = (self.s(28.0), self.s(28.0));
                let y = cy - h / 2;
                for (i, act) in [back, on].into_iter().enumerate() {
                    let bx = x + i as i32 * (bw + self.s(4.0));
                    let dir = if vertical { i as i32 * 2 } else { 3 - i as i32 * 2 };
                    if act.is_some() && self.over(bx, y, bw, h) {
                        self.c.fill_round_rect(bx, y, bw, h, r, self.sh.hover);
                    }
                    self.arrow(bx + bw / 2, cy, dir, self.t.text.alpha(if act.is_some() { 0.8 } else { 0.25 }));
                    match act {
                        Some(a) => self.spot(bx, y, bw, h, a),
                        // the numbering stays the same at the ends of a list
                        None => self.n += 1,
                    }
                }
            }
        }
    }

    fn box_(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let r = self.s(4.0) as f32;
        let hover = self.over(x, y, w, h);
        self.c.fill_round_rect(x, y, w, h, r, if hover { mix_color(self.sh.control, self.t.text, 0.04) } else { self.sh.control });
        self.c.stroke_round_rect_r(x, y, w, h, r, self.sh.control_line);
    }

    /// A small chevron centred on a point: 0 up, 1 right, 2 down, 3 left.
    fn arrow(&mut self, cx: i32, cy: i32, dir: i32, color: Color) {
        let (a, b) = (self.t.s(4.0) as f32, self.t.s(2.0) as f32);
        let (cx, cy, w) = (cx as f32, cy as f32, self.t.s(1.2) as f32);
        let pts = match dir {
            0 => [(-a, b), (0.0, -b), (a, b)],
            1 => [(-b, -a), (b, 0.0), (-b, a)],
            2 => [(-a, -b), (0.0, b), (a, -b)],
            _ => [(b, -a), (-b, 0.0), (b, a)],
        };
        for p in pts.windows(2) {
            self.c.draw_line(cx + p[0].0, cy + p[0].1, cx + p[1].0, cy + p[1].1, w, color);
        }
    }

    fn card(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let r = self.s(4.0) as f32;
        self.c.under_round_rect(x, y, w, h, r, self.sh.card, Some(self.sh.line));
    }

    /// One setting in a card of its own.
    fn row(&mut self, name: &str, desc: &str, controls: Vec<Ctl>) {
        self.row_ex(name, desc, None, None, controls);
    }

    /// `row` with a status dot and an action for a click on the row itself.
    fn row_ex(&mut self, name: &str, desc: &str, dot: Option<Color>, act: Option<Act>, controls: Vec<Ctl>) {
        self.begin(name);
        let (f, fd) = (self.font(14.0, FW_NORMAL), self.font(12.0, FW_NORMAL));
        let pad = self.s(16.0);
        let cw: i32 = controls.iter().map(|c| self.width(c)).sum::<i32>() + self.s(8.0) * (controls.len() as i32 - 1).max(0);
        let left = if dot.is_some() { self.s(26.0) } else { 0 };
        let tw = (self.w - pad * 2 - left - cw - self.s(16.0)).max(self.s(60.0));
        let names = self.wrap(name, tw, f);
        let descs = if desc.is_empty() { Vec::new() } else { self.wrap(desc, tw, fd) };
        let (nh, dh) = (self.c.measure_text("Ag", f).1, self.c.measure_text("Ag", fd).1);
        let text_h = nh * names.len() as i32 + dh * descs.len() as i32;
        let h = (text_h + self.s(20.0)).max(self.s(ROW_DIP));
        let y0 = self.y;
        if let Some(a) = act {
            if self.over(self.x0, y0, self.w, h) {
                self.c.fill_round_rect(self.x0, y0, self.w, h, self.s(4.0) as f32, self.sh.hover);
            }
            self.spot(self.x0, y0, self.w, h, a);
        }
        let mut y = y0 + (h - text_h) / 2;
        let x = self.x0 + pad + left;
        if let Some(c) = dot {
            self.c.fill_circle((self.x0 + pad + self.s(5.0)) as f32, (y0 + h / 2) as f32, self.s(5.0) as f32, c);
        }
        for l in names {
            self.c.draw_text_clipped(&l, x, y, tw, f, self.t.text);
            y += nh;
        }
        for l in descs {
            self.c.draw_text_clipped(&l, x, y, tw, fd, self.t.dim);
            y += dh;
        }
        if !controls.is_empty() {
            self.controls(self.x0 + self.w - pad, y0 + h / 2, controls);
        }
        self.card(self.x0, y0, self.w, h);
        self.y += h + self.s(4.0);
    }

    /// The head of a machine's card on the Remote page: a dot, the name, a line under it, a
    /// chevron and controls; a click elsewhere on it unfolds the machine. The card itself is
    /// drawn by the caller once the unfolded part is there. Returns the top of the card.
    fn machine_head(&mut self, name: &str, desc: &str, dot: Color, open: bool, act: Act, controls: Vec<Ctl>) -> i32 {
        self.begin(name);
        let (f, fd) = (self.font(14.0, FW_NORMAL), self.font(12.0, FW_NORMAL));
        let pad = self.s(16.0);
        let cw: i32 = controls.iter().map(|c| self.width(c)).sum::<i32>() + self.s(8.0) * (controls.len() as i32 - 1).max(0);
        let left = self.s(26.0);
        let chevron = self.s(24.0);
        let tw = (self.w - pad * 2 - left - cw - chevron - self.s(16.0)).max(self.s(60.0));
        let (nh, dh) = (self.c.measure_text("Ag", f).1, self.c.measure_text("Ag", fd).1);
        let descs = if desc.is_empty() { Vec::new() } else { self.wrap(desc, tw, fd) };
        let text_h = nh + dh * descs.len() as i32;
        let h = (text_h + self.s(20.0)).max(self.s(ROW_DIP));
        let y0 = self.y;
        if self.over(self.x0, y0, self.w, h) {
            self.c.fill_round_rect(self.x0, y0, self.w, h, self.s(4.0) as f32, self.sh.hover);
        }
        self.spot(self.x0, y0, self.w, h, act);
        let x = self.x0 + pad + left;
        self.c.fill_circle((self.x0 + pad + self.s(5.0)) as f32, (y0 + h / 2) as f32, self.s(5.0) as f32, dot);
        let mut y = y0 + (h - text_h) / 2;
        self.c.draw_text_clipped(name, x, y, tw, f, self.t.text);
        y += nh;
        for l in descs {
            self.c.draw_text_clipped(&l, x, y, tw, fd, self.t.dim);
            y += dh;
        }
        let right = self.x0 + self.w - pad;
        self.controls(right, y0 + h / 2, controls);
        self.arrow(right - cw - self.s(16.0), y0 + h / 2, if open { 0 } else { 2 }, self.t.dim);
        self.y = y0 + h;
        y0
    }

    /// Lines of one card: a checkbox (or none), the name and controls.
    fn lines(&mut self, list: Vec<(Option<(bool, Act)>, String, Vec<Ctl>)>) {
        let y0 = self.y;
        let pad = self.s(14.0);
        let f = self.font(14.0, FW_NORMAL);
        let lh = self.s(LINE_DIP);
        for (i, (check, name, controls)) in list.into_iter().enumerate() {
            self.begin(&name);
            if i > 0 {
                self.c.fill_rect(self.x0 + pad, self.y, self.w - pad * 2, 1, self.sh.line);
            }
            let cy = self.y + lh / 2;
            let mut x = self.x0 + pad;
            let mut color = self.t.text;
            if let Some((on, act)) = check {
                self.checkbox(x, cy, on, act);
                x += self.s(30.0);
                if !on {
                    color = self.t.dim;
                }
            }
            let right = self.x0 + self.w - pad;
            let cw = if controls.is_empty() { 0 } else { self.controls(right, cy, controls) + self.s(12.0) };
            let th = self.c.measure_text(&name, f).1;
            self.c.draw_text_clipped(&name, x, cy - th / 2, right - cw - x, f, color);
            self.y += lh;
        }
        self.card(self.x0, y0, self.w, self.y - y0);
        self.y += self.s(4.0);
    }
}

/// Dropdown: the text of the chosen entry and the entries.
fn drop(opts: Vec<Opt>) -> Ctl {
    let text = opts.iter().filter(|o| o.on).map(|o| o.label.clone()).collect::<Vec<_>>().join(", ");
    Ctl::Drop(if text.is_empty() { t("settings.not_shown") } else { text }, opts)
}

fn drop_of<T>(list: &[T], entry: impl Fn(usize, &T) -> (String, bool, usize)) -> Ctl {
    drop(
        list.iter()
            .enumerate()
            .map(|(i, v)| {
                let (label, on, cmd) = entry(i, v);
                opt(label, on, Act::Cmd(cmd))
            })
            .collect(),
    )
}

/// Entries for a module's colour, as in the context menu: `act` takes the entry's number.
fn color_opts(cfg: &Config, current: &str, act: impl Fn(usize) -> Act) -> Vec<Opt> {
    let mut out = Vec::new();
    for (i, (name, title)) in COLOR_MODES.iter().enumerate() {
        out.push(Opt { label: t(title), on: current == *name, color: (*name == "accent").then(|| palette_color(&cfg.accent, widgets::BLUE)).flatten(), act: act(i) });
    }
    for (i, (name, title, c)) in widgets::PALETTE.iter().enumerate() {
        out.push(Opt { label: t(title), on: current == *name, color: palette_color(name, *c), act: act(COLOR_MODES.len() + i) });
    }
    out
}

fn general(p: &mut Pen, md: &Model) {
    let cfg = md.cfg;
    p.title(&t("settings.general"), None);
    p.head(&t("settings.start_language"));
    p.row(&t("menu.start_with_windows"), &t("settings.autostart_d"), vec![Ctl::Switch(md.autostart, Act::Cmd(MENU_AUTOSTART))]);
    let mut langs = vec![opt(t("menu.lang_system"), cfg.language == "auto", Act::Cmd(MENU_LANG_BASE))];
    langs.extend(i18n::LOCALES.iter().enumerate().map(|(i, (code, name, _))| opt(name.to_string(), cfg.language == *code, Act::Cmd(MENU_LANG_BASE + 1 + i))));
    p.row(&t("menu.language"), "", vec![drop(langs)]);
    p.head(&t("settings.data"));
    p.row(&t("menu.update_interval"), &t("settings.interval_d"), vec![drop_of(INTERVALS, |i, (ms, n)| (n.to_string(), cfg.update_ms == *ms, MENU_INTERVAL_BASE + i))]);
    p.row(&t("menu.proc_interval"), &t("settings.proc_interval_d"), vec![drop_of(INTERVALS, |i, (ms, n)| (n.to_string(), cfg.proc_update_ms == *ms, MENU_PROC_INTERVAL_BASE + i))]);
    let f = cfg.temp_unit == "fahrenheit";
    p.row(&t("menu.temp_units"), "", vec![drop(vec![opt(t("menu.celsius"), !f, Act::Cmd(MENU_TEMP_CELSIUS)), opt(t("menu.fahrenheit"), f, Act::Cmd(MENU_TEMP_FAHRENHEIT))])]);
    p.head(&t("settings.config"));
    p.row(&t("menu.open_config"), &t("settings.config_d"), vec![Ctl::Button(t("settings.open"), Act::Cmd(MENU_CONFIG))]);
    p.row(&t("menu.reload_config"), &t("settings.reload_d"), vec![Ctl::Button(t("settings.reload"), Act::Cmd(MENU_RELOAD))]);
}

fn look(p: &mut Pen, md: &Model) {
    let cfg = md.cfg;
    p.title(&t("settings.appearance"), None);
    p.head(&t("settings.theme_colour"));
    p.row(
        &t("menu.theme"),
        &t("settings.theme_d"),
        vec![drop(vec![
            opt(t("menu.theme_auto"), cfg.theme != "dark" && cfg.theme != "light", Act::Cmd(MENU_THEME_AUTO)),
            opt(t("menu.theme_dark"), cfg.theme == "dark", Act::Cmd(MENU_THEME_DARK)),
            opt(t("menu.theme_light"), cfg.theme == "light", Act::Cmd(MENU_THEME_LIGHT)),
        ])],
    );
    let now = style::Style::from_config(&cfg.style);
    p.row(&t("menu.style"), &t("settings.style_d"), vec![drop_of(&style::STYLES, |i, (v, key)| (t(key), style::Style::from_config(v) == now, MENU_STYLE_BASE + i))]);
    // the Windows and Mono styles take the system's accent
    if !now.system_accent() {
        let list = widgets::PALETTE.iter().enumerate().map(|(i, (name, _, c))| {
            let c = palette_color(name, *c).unwrap_or(*c);
            (c, c, cfg.accent == *name, Act::Cmd(MENU_ACCENT_BASE + i))
        });
        p.row(&t("menu.accent_colour"), &t("settings.accent_d"), vec![Ctl::Swatches(list.collect())]);
    } else {
        p.row(&t("menu.accent_colour"), &t("settings.accent_d"), vec![Ctl::Text(t("colour.system"))]);
    }
    if now == style::Style::Classic {
        p.row(&t("menu.popup_opacity"), &t("settings.opacity_d"), vec![drop_of(&POPUP_OPACITY, |i, (v, key)| (t(key), cfg.popup_opacity == *v, MENU_OPACITY_BASE + i))]);
    }
    let mode = cfg.animation_mode.as_str();
    p.row(
        &t("menu.animations"),
        &t("settings.anim_d"),
        vec![drop(vec![
            opt(t("menu.anim_auto"), mode != "on" && mode != "off", Act::Cmd(MENU_ANIM_AUTO)),
            opt(t("menu.anim_on"), mode == "on", Act::Cmd(MENU_ANIM_ON)),
            opt(t("menu.anim_off"), mode == "off", Act::Cmd(MENU_ANIM_OFF)),
        ])],
    );
}

/// Names of the widgets in `cfg.widgets` that `take` accepts.
fn widget_names(cfg: &Config, take: impl Fn(&str, Kind) -> bool) -> String {
    let mut out: Vec<String> = Vec::new();
    for w in &cfg.widgets {
        let (src, name) = widgets::split_name(w);
        if let Some((k, _, title)) = widgets::CATALOG.iter().find(|(_, n, _)| *n == name) {
            if take(src, *k) {
                let title = t(title);
                if !out.contains(&title) {
                    out.push(title);
                }
            }
        }
    }
    out.join(", ")
}

fn strip(p: &mut Pen, md: &Model) {
    let cfg = md.cfg;
    p.title(&t("settings.strip"), None);
    if let Some(strip) = md.strip.filter(|s| !md.vertical && s.w > 1) {
        let h = strip.h.max(p.s(40.0)) + p.s(8.0);
        let r = p.s(4.0) as f32;
        let bg = if md.strip_light { Color::rgb(0xE8, 0xEE, 0xF6) } else { Color::rgb(0x20, 0x22, 0x26) };
        p.c.fill_round_rect(p.x0, p.y, p.w, h, r, bg);
        p.c.stroke_round_rect_r(p.x0, p.y, p.w, h, r, p.sh.line);
        let w = strip.w.min(p.w - p.s(16.0));
        p.c.blit_rect(strip, strip.w - w, 0, w, strip.h, p.x0 + p.w - p.s(8.0) - w, p.y + (h - strip.h) / 2);
        p.y += h;
    }
    p.head(&t("settings.place"));
    let mut displays = vec![opt(t("menu.primary_display"), cfg.monitor.is_empty(), Act::Cmd(MENU_DISPLAY_BASE))];
    displays.extend(md.displays.iter().map(|(id, label)| opt(label.clone(), cfg.monitor == *id, Act::Display(id.clone()))));
    p.row(&t("menu.display"), &t("settings.display_d"), vec![drop(displays)]);
    let left = cfg.position == "left";
    p.row(&t("menu.position"), "", vec![drop(vec![opt(t("menu.pos_right"), !left, Act::Cmd(MENU_POS_RIGHT)), opt(t("menu.pos_left"), left, Act::Cmd(MENU_POS_LEFT))])]);
    p.head(&t("settings.strip_look"));
    p.row(&t("menu.labels"), &t("settings.labels_d"), vec![Ctl::Switch(cfg.labels, Act::Cmd(MENU_LABELS))]);
    p.row(&t("menu.font_size"), "", vec![drop_of(FONT_SIZES, |i, (v, key)| (t(key), (cfg.font_scale - v).abs() < 0.01, MENU_FONT_BASE + i))]);
    p.row(&t("menu.chart_width"), "", vec![drop_of(CHART_WIDTHS, |i, (v, key)| (t(key), cfg.chart_width == *v, MENU_CHART_BASE + i))]);
    p.row(&t("menu.bar_width"), "", vec![drop_of(widgets::BAR_WIDTHS, |i, (v, _, key)| (t(key), cfg.bar_width == *v, MENU_BAR_BASE + i))]);
    let current = if md.strip_light { &cfg.outline_light } else { &cfg.outline_dark };
    let mut outline = vec![opt(t("menu.outline_default"), current.is_empty(), Act::Cmd(MENU_OUTLINE_BASE))];
    outline.extend(widgets::PALETTE.iter().enumerate().skip(1).map(|(i, (name, title, c))| Opt { label: t(title), on: current == name, color: Some(*c), act: Act::Cmd(MENU_OUTLINE_BASE + i) }));
    p.row(&t("menu.outline_colour"), &t("settings.outline_d"), vec![drop(outline)]);

    // the blocks of the strip in their order: this machine's modules and the other machines
    let mut blocks: Vec<(String, Option<Kind>)> = Vec::new();
    for w in &cfg.widgets {
        let (src, name) = widgets::split_name(w);
        let Some((kind, ..)) = widgets::CATALOG.iter().find(|(_, n, _)| *n == name) else { continue };
        let b = (src.to_string(), src.is_empty().then_some(*kind));
        if !blocks.contains(&b) {
            blocks.push(b);
        }
    }
    p.head(&t("settings.order"));
    let n = blocks.len();
    for (i, (src, kind)) in blocks.into_iter().enumerate() {
        let (name, desc, back, on) = match kind {
            Some(k) => {
                let mi = widgets::MODULES.iter().position(|m| *m == k).unwrap_or(0);
                (k.title(), widget_names(cfg, |s, k2| s.is_empty() && k2 == k), Act::Cmd(MENU_MOVE_BASE + mi * 2), Act::Cmd(MENU_MOVE_BASE + mi * 2 + 1))
            }
            None => {
                let name = cfg.remotes.get(&src).map(|r| r.name.clone()).filter(|n| !n.is_empty()).unwrap_or(src.clone());
                (name, t("menu.remote"), Act::Remote(src.clone(), RM_LEFT), Act::Remote(src.clone(), RM_RIGHT))
            }
        };
        p.row(&name, &desc, vec![Ctl::Arrows(false, (i > 0).then_some(back), (i + 1 < n).then_some(on))]);
    }
}

fn remotes(p: &mut Pen, md: &Model, machine: Option<&str>) {
    let cfg = md.cfg;
    p.title(&t("menu.remote"), None);
    p.head(&Kind::Net.title());
    p.row(&t("menu.discovery"), &t("settings.discovery_d"), vec![Ctl::Switch(cfg.discovery, Act::Cmd(MENU_REMOTE_DISCOVERY))]);
    p.row(&t("menu.share"), &t("settings.share_d"), vec![Ctl::Switch(cfg.share, Act::Cmd(MENU_REMOTE_SHARE))]);
    p.row(t("menu.add_address").trim_end_matches('\u{2026}'), &t("settings.address_d"), vec![Ctl::Button(t("settings.add"), Act::Cmd(MENU_REMOTE_ADD))]);
    p.row(t("menu.install_agent").trim_end_matches('\u{2026}'), "Linux, macOS, Raspberry Pi", vec![Ctl::Button(t("settings.guide"), Act::Cmd(MENU_REMOTE_INSTALL))]);
    p.head(&t("settings.machines"));
    if md.remotes.is_empty() {
        p.row(&t(if cfg.discovery { "menu.no_agents" } else { "menu.discovery_off" }), "", vec![]);
    }
    let presets = cfg.presets();
    for e in &md.remotes {
        let mut parts: Vec<String> = Vec::new();
        if !e.os.is_empty() {
            parts.push(format!("{} {}", e.os, e.arch).trim().to_string());
        }
        if let Some((c, m)) = e.load.filter(|_| e.online || e.key.is_none()) {
            parts.push(format!("{} {:.0}%", Kind::Cpu.title(), c * 100.0));
            parts.push(format!("{} {:.0}%", Kind::Mem.title(), m * 100.0));
        }
        if !e.state.is_empty() {
            parts.push(e.state.clone());
        }
        let desc = parts.join(" \u{00B7} ");
        let dot = if e.online { Color::rgb(0x2E, 0xB8, 0x4F) } else { Color::rgb(0x9A, 0xA0, 0xA6) };
        let Some(key) = e.key.as_deref() else {
            // only heard on the network: connect it first
            p.row_ex(&e.name, &desc, Some(dot), None, vec![Ctl::Button(t("menu.connect"), Act::Remote(e.id.clone(), RM_CONNECT))]);
            continue;
        };
        let rc = cfg.remotes.get(key).cloned().unwrap_or_default();
        let open = machine == Some(key);
        let mut popts = vec![opt(t("settings.own_settings"), rc.preset.is_empty(), Act::Preset(key.into(), String::new()))];
        popts.extend(presets.iter().map(|n| opt(n.clone(), rc.preset == *n, Act::Preset(key.into(), n.clone()))));
        popts.push(opt(t("settings.new_preset"), false, Act::PresetNew(key.into())));
        let ptext = if rc.preset.is_empty() { t("settings.own_settings") } else { rc.preset.clone() };
        let ctls = vec![Ctl::Drop(ptext, popts), Ctl::Switch(e.enabled, Act::Remote(key.into(), RM_CONNECT))];
        let y0 = p.machine_head(&e.name, &desc, dot, open, Act::Machine(key.into()), ctls);
        if open {
            machine_body(p, md, key, e);
        }
        let y1 = p.y;
        p.card(p.x0, y0, p.w, y1 - y0);
        p.y += p.s(4.0);
    }
}

/// The unfolded part of a machine on the Remote page: its widgets by module, its preset,
/// its label and the rest.
fn machine_body(p: &mut Pen, md: &Model, key: &str, e: &RemoteEntry) {
    let cfg = md.cfg;
    let rc = cfg.remotes.get(key).cloned().unwrap_or_default();
    let cmd = |item: usize| Act::Remote(key.to_string(), item);
    let pad = p.s(16.0);
    let x = p.x0 + pad + p.s(26.0);
    let w = p.x0 + p.w - pad - x;
    let (f, fs, fb) = (p.font(13.0, FW_NORMAL), p.font(12.0, FW_NORMAL), p.font(13.0, FW_SEMIBOLD));
    p.c.fill_rect(p.x0 + pad, p.y, p.w - pad * 2, 1, p.sh.line);
    p.y += p.s(10.0);
    if !rc.preset.is_empty() {
        p.begin(&format!("{key} preset"));
        let mates: Vec<String> = cfg.preset_mates(key).iter().map(|m| md.remotes.iter().find(|e| e.key.as_deref() == Some(m.as_str())).map(|e| e.name.clone()).unwrap_or(m.clone())).collect();
        let text = format!(
            "{}. {}",
            tf("settings.preset_banner", &[("name", &rc.preset)]),
            if mates.is_empty() { t("settings.preset_alone") } else { tf("settings.preset_mates", &[("list", &mates.join(", "))]) }
        );
        let lh = p.s(34.0);
        let bw = p.controls(x + w, p.y + lh / 2, vec![Ctl::Button(t("settings.unlink"), Act::Preset(key.to_string(), String::new()))]);
        let lines = p.wrap(&text, w - bw - p.s(12.0), f);
        let th = p.c.measure_text("Ag", f).1;
        let mut ty = p.y + (lh - th * lines.len() as i32).max(0) / 2;
        for l in &lines {
            p.c.draw_text_clipped(l, x, ty, w - bw - p.s(12.0), f, p.t.text);
            ty += th;
        }
        p.y += lh.max(th * lines.len() as i32) + p.s(8.0);
    }
    p.c.draw_text_clipped(&t("settings.remote_widgets"), x, p.y, w, fs, p.t.dim);
    p.y += p.c.measure_text("Ag", fs).1 + p.s(8.0);
    // the modules the agent sends, in columns of ticks
    let kinds: Vec<Kind> = widgets::MODULES.iter().copied().filter(|k| feeds(&e.has, *k)).collect();
    // columns wide enough for "Bars per core"
    let cols = (w / p.s(150.0)).clamp(2, 4).min(kinds.len().max(1) as i32);
    let gap = p.s(14.0);
    let cw = (w - gap * (cols - 1)) / cols;
    let ih = p.s(28.0);
    let th = p.c.measure_text("Ag", fb).1;
    for row in kinds.chunks(cols as usize) {
        let top = p.y;
        let mut bottom = top;
        for (ci, kind) in row.iter().enumerate() {
            let cx = x + ci as i32 * (cw + gap);
            p.begin(&format!("{key} {}", kind.key()));
            p.c.draw_text_clipped(&kind.title(), cx, top, cw, fb, p.t.text);
            let mut y = top + th + p.s(6.0);
            for (i, (_, name, title)) in widgets::CATALOG.iter().enumerate().filter(|(_, (k, ..))| k == kind) {
                let on = cfg.widgets.iter().any(|w| *w == format!("{key}/{name}"));
                let cy = y + ih / 2;
                p.checkbox(cx, cy, on, cmd(RM_WIDGET + i));
                let tx = cx + p.s(26.0);
                let lh = p.c.measure_text("Ag", f).1;
                p.c.draw_text_clipped(&t(title), tx, cy - lh / 2, cw - p.s(26.0), f, if on { p.t.text } else { p.t.dim });
                y += ih;
            }
            bottom = bottom.max(y);
        }
        p.y = bottom + p.s(8.0);
    }
    // label, token, order, all settings, forget
    p.c.fill_rect(p.x0 + pad, p.y, p.w - pad * 2, 1, p.sh.line);
    p.begin(&format!("{key} footer"));
    let lh = p.s(48.0);
    let cy = p.y + lh / 2;
    let label = if rc.label.is_empty() { default_label(&e.name) } else { rc.label.clone() };
    let ctls = vec![
        Ctl::Button(t("settings.all_settings"), Act::Setup(key.to_string())),
        Ctl::Button(t("settings.edit"), cmd(RM_EDIT_LABEL)),
        Ctl::Switch(rc.labels, cmd(RM_LABELS)),
        Ctl::Button(t("menu.edit_token").trim_end_matches('\u{2026}').to_string() + "\u{2026}", cmd(RM_EDIT_TOKEN)),
        Ctl::Arrows(false, Some(cmd(RM_LEFT)), Some(cmd(RM_RIGHT))),
        Ctl::Button(t("menu.forget"), cmd(RM_FORGET)),
    ];
    let cwid = p.controls(x + w, cy, ctls);
    let tw = w - cwid - p.s(12.0);
    if tw > p.s(40.0) {
        let lh2 = p.c.measure_text("Ag", f).1;
        p.c.draw_text_clipped(&tf("settings.label_is", &[("label", &label)]), x, cy - lh2 / 2, tw, f, p.t.text);
    }
    p.y += lh;
}

/// Beside the Remote page: how the machine looks on the strip now and what its agent sends.
fn remote_side(p: &mut Pen, md: &Model, key: Option<&str>) {
    let Some(e) = key.and_then(|k| md.remotes.iter().find(|e| e.key.as_deref() == Some(k))) else { return };
    p.head(&t("settings.on_strip_now"));
    let span = md.parts.iter().filter(|(src, ..)| src.as_deref() == key).fold(None, |acc: Option<(i32, i32)>, (_, a, b)| Some(acc.map_or((*a, *b), |(x, y)| (x.min(*a), y.max(*b)))));
    match (md.strip.filter(|s| s.w > 1 && !md.vertical), span) {
        (Some(strip), Some((a, b))) => {
            let h = strip.h.max(p.s(40.0)) + p.s(8.0);
            let r = p.s(4.0) as f32;
            let bg = if md.strip_light { Color::rgb(0xE8, 0xEE, 0xF6) } else { Color::rgb(0x20, 0x22, 0x26) };
            p.c.fill_round_rect(p.x0, p.y, p.w, h, r, bg);
            p.c.stroke_round_rect_r(p.x0, p.y, p.w, h, r, p.sh.line);
            let pad = p.s(8.0);
            let w = (b - a + pad).min(p.w - pad * 2).min(strip.w - (a - pad / 2).max(0));
            p.c.blit_rect(strip, (a - pad / 2).max(0), 0, w, strip.h, p.x0 + pad, p.y + (h - strip.h) / 2);
            p.y += h;
        }
        _ => {
            let (x, w, f, dim) = (p.x0, p.w, p.font(13.0, FW_NORMAL), p.t.dim);
            p.paragraph(&t("settings.not_on_strip"), x, w, f, dim);
        }
    }
    p.head(&tf("settings.gives", &[("name", &e.name)]));
    if !e.os.is_empty() {
        let (x, w, f, dim) = (p.x0, p.w, p.font(12.0, FW_NORMAL), p.t.dim);
        p.paragraph(&format!("{} {}", e.os, e.arch).trim().to_string(), x, w, f, dim);
        p.y += p.s(4.0);
    }
    let lines = widgets::MODULES
        .iter()
        .map(|k| {
            let there = feeds(&e.has, *k);
            (None, k.title(), vec![if there { Ctl::Tick } else { Ctl::Text(t("settings.absent")) }])
        })
        .collect();
    p.lines(lines);
}

/// The target's settings copied to other machines, once or linked by a preset.
fn copy_page(p: &mut Pen, md: &Model, c: &CopyState) {
    let cfg = md.cfg;
    let from = md.target.as_deref().filter(|k| cfg.remotes.contains_key(*k));
    let name_of = |m: Option<&str>| match m {
        None => t("settings.this_pc"),
        Some(k) => md.remotes.iter().find(|e| e.key.as_deref() == Some(k)).map(|e| e.name.clone()).unwrap_or(k.to_string()),
    };
    let has = |m: Option<&str>, k: Kind| match m {
        None => widgets::MODULES.iter().position(|x| *x == k).map_or(true, |i| md.available[i]),
        Some(key) => md.remotes.iter().find(|e| e.key.as_deref() == Some(key)).map_or(true, |e| feeds(&e.has, k)),
    };
    p.title(&t("settings.copy_title"), None);
    let (x, w, f, dim) = (p.x0, p.w, p.font(14.0, FW_NORMAL), p.t.dim);
    p.paragraph(&tf("settings.copy_from", &[("name", &name_of(from))]), x, w, f, dim);

    p.head(&t("settings.copy_what"));
    let mut lines = Vec::new();
    for k in widgets::MODULES.iter().filter(|k| has(from, **k)) {
        let names = cfg.module_settings(from, *k).map(|m| {
            m.widgets.iter().filter_map(|n| widgets::CATALOG.iter().find(|(_, c, _)| c == n).map(|(_, _, title)| t(title))).collect::<Vec<_>>().join(", ")
        });
        let desc = names.filter(|n| !n.is_empty()).unwrap_or_else(|| t("settings.not_shown"));
        lines.push((Some((c.mods.contains(k), Act::CopyMod(*k))), format!("{} \u{00B7} {desc}", k.title()), vec![]));
    }
    p.lines(lines);

    p.head(&t("settings.copy_to"));
    let mut lines = Vec::new();
    let mut all: Vec<Option<String>> = vec![None];
    all.extend(md.remotes.iter().filter_map(|e| e.key.clone()).map(Some));
    for m in all.into_iter().filter(|m| m.as_deref() != from) {
        let mut label = name_of(m.as_deref());
        if let Some(rc) = m.as_deref().and_then(|k| cfg.remotes.get(k)) {
            if !rc.preset.is_empty() {
                label = format!("{label} \u{00B7} {}", rc.preset);
            }
        }
        lines.push((Some((c.to.contains(&m), Act::CopyTo(m.clone()))), label, vec![]));
    }
    p.lines(lines);

    p.head(&t("settings.copy_how"));
    p.lines(vec![
        (Some((!c.link, Act::CopyLink(false))), format!("{} \u{00B7} {}", t("settings.copy_once"), t("settings.copy_once_d")), vec![]),
        (Some((c.link, Act::CopyLink(true))), tf("settings.copy_link", &[("name", &c.name)]), vec![Ctl::Button(t("settings.rename"), Act::CopyName)]),
    ]);
    let (x, w, f, dim) = (p.x0, p.w, p.font(12.0, FW_NORMAL), p.t.dim);
    p.y += p.s(4.0);
    p.paragraph(&t("settings.copy_skip"), x, w, f, dim);
    if c.link && c.to.contains(&None) {
        p.paragraph(&t("settings.copy_local"), x, w, f, dim);
    }
    p.y += p.s(8.0);
    let ready = !c.mods.is_empty() && !c.to.is_empty();
    let back = c.back.unwrap_or(Page::General);
    let mut ctls = vec![Ctl::Button(t("settings.cancel"), Act::Page(back))];
    if ready {
        ctls.push(Ctl::Button(t("settings.copy_run"), Act::CopyRun));
    }
    p.row("", "", ctls);
}

fn about_page(p: &mut Pen, md: &Model) {
    p.title(&t("menu.about"), None);
    p.head("WinStats");
    p.row(&tf("about.version", &[("v", about::VERSION)]), &format!("\u{00A9} {} \u{00B7} {}", about::AUTHOR, t("about.license")), vec![Ctl::Button(t("about.license"), Act::Url(about::LICENSE_URL))]);
    match &md.update {
        Some(v) => p.row(&t("settings.updates"), &tf("menu.update_available", &[("v", v)]), vec![Ctl::Button(t("settings.open"), Act::Cmd(MENU_GET_UPDATE))]),
        None => p.row(&t("settings.updates"), "", vec![Ctl::Button(t("menu.check_updates"), Act::Cmd(MENU_CHECK_UPDATE))]),
    }
    p.row(&t("settings.source"), "github.com/mgvs/winstats", vec![Ctl::Button(t("settings.open"), Act::Url(about::REPO_URL))]);
}

/// Pictures of the graph kinds, kept while the colours stay the same.
#[derive(Default)]
struct Pictures {
    look: String,
    made: HashMap<(&'static str, &'static str, i32), Canvas>,
}

/// What a module's page needs besides the model.
struct Parts<'a> {
    prefs: &'a Prefs,
    items: &'a [Item],
    pictures: &'a mut Pictures,
    stage: &'a mut Stage,
    sample: &'a MetricsData,
}

/// This PC's widgets of `kind` on the strip and their colours.
fn local_strip_lines(p: &mut Pen, md: &Model, kind: Kind, mi: usize) {
    let cfg = md.cfg;
    p.head(&t("settings.on_taskbar"));
    let mut lines: Vec<(Option<(bool, Act)>, String, Vec<Ctl>)> = Vec::new();
    for (i, (_, name, title)) in widgets::CATALOG.iter().enumerate().filter(|(_, (k, ..))| *k == kind) {
        let on = cfg.widgets.iter().any(|w| w == name);
        let mut ctls = vec![];
        if md.vertical && on && widgets::is_chart(name) {
            ctls = vec![Ctl::Text(t("menu.stretch_chart")), Ctl::Switch(cfg.stretched.iter().any(|w| w == name), Act::Cmd(MENU_STRETCH_BASE + i))];
        }
        lines.push((Some((on, Act::Cmd(MENU_WIDGET_BASE + i))), t(title), ctls));
    }
    if kind == Kind::Battery {
        let now = widgets::BatteryView::parse(&cfg.battery_view);
        lines.push((None, t("menu.battery_view"), vec![drop_of(&widgets::BatteryView::ALL, |i, (v, _, title)| (t(title), *v == now, MENU_BATTERY_VIEW_BASE + i))]));
    } else {
        let current = cfg.colors.get(kind.key()).map(String::as_str).unwrap_or("accent");
        lines.push((None, t("menu.colour"), vec![drop(color_opts(cfg, current, |i| Act::Cmd(MENU_COLOR_BASE + mi * MENU_COLOR_STRIDE + i)))]));
    }
    if kind == Kind::Cpu && md.splittable {
        lines.push((None, t(if md.hybrid { "menu.show_pe_splitter" } else { "menu.show_splitter" }), vec![Ctl::Switch(cfg.split_pe_cores, Act::Cmd(MENU_SPLIT_PE))]));
    }
    if kind == Kind::Cpu && md.hybrid {
        lines.push((None, t("menu.group_pe_cores"), vec![Ctl::Switch(cfg.group_pe_cores, Act::Cmd(MENU_GROUP_PE))]));
    }
    if kind == Kind::Net {
        let bits = cfg.net_unit == "bits";
        lines.push((None, t("menu.speed_units"), vec![drop(vec![opt(t("menu.bytes_per_second"), !bits, Act::Cmd(MENU_NET_BYTES)), opt(t("menu.bits_per_second"), bits, Act::Cmd(MENU_NET_BITS))])]));
        lines.push((None, t("menu.upload_first"), vec![Ctl::Switch(cfg.net_upload_first, Act::Cmd(MENU_NET_UPLOAD_FIRST))]));
    }
    p.lines(lines);

}

/// A remote machine's widgets of `kind` on the strip and their colours.
fn remote_strip_lines(p: &mut Pen, md: &Model, kind: Kind, key: &str, e: &RemoteEntry) {
    let cfg = md.cfg;
    let rc = &cfg.remotes[key];
    let mi = widgets::MODULES.iter().position(|k| *k == kind).unwrap_or(0);
    let cmd = |item: usize| Act::Remote(key.to_string(), item);
    p.head(&t("settings.on_taskbar"));
    let mut lines: Vec<(Option<(bool, Act)>, String, Vec<Ctl>)> = Vec::new();
    for (i, (_, name, title)) in widgets::CATALOG.iter().enumerate().filter(|(_, (k, ..))| *k == kind) {
        let full = format!("{key}/{name}");
        let on = cfg.widgets.iter().any(|w| *w == full);
        let mut ctls = vec![];
        if md.vertical && on && widgets::is_chart(name) {
            ctls = vec![Ctl::Text(t("menu.stretch_chart")), Ctl::Switch(cfg.stretched.contains(&full), cmd(RM_STRETCH + i))];
        }
        lines.push((Some((on, cmd(RM_WIDGET + i))), t(title), ctls));
    }
    if kind == Kind::Battery {
        let now = widgets::BatteryView::parse(&rc.battery_view);
        lines.push((None, t("menu.battery_view"), vec![drop(widgets::BatteryView::ALL.iter().enumerate().map(|(i, (v, _, title))| opt(t(title), *v == now, cmd(RM_BATTERY_VIEW + i))).collect())]));
    } else {
        let current = rc.colors.get(kind.key()).map(String::as_str).unwrap_or("accent");
        lines.push((None, t("menu.colour"), vec![drop(color_opts(cfg, current, |i| cmd(RM_COLOR + mi * RM_COLOR_STRIDE + i)))]));
    }
    if kind == Kind::Cpu && e.splittable {
        lines.push((None, t(if e.hybrid { "menu.show_pe_splitter" } else { "menu.show_splitter" }), vec![Ctl::Switch(rc.split_pe, cmd(RM_SPLIT_PE))]));
    }
    if kind == Kind::Cpu && e.hybrid {
        lines.push((None, t("menu.group_pe_cores"), vec![Ctl::Switch(rc.group_pe, cmd(RM_GROUP_PE))]));
    }
    p.lines(lines);
}

fn module(p: &mut Pen, md: &Model, kind: Kind, parts: &mut Parts) {
    let cfg = md.cfg;
    let mi = widgets::MODULES.iter().position(|k| *k == kind).unwrap_or(0);
    let target = md.target.as_deref().filter(|k| cfg.remotes.contains_key(*k));
    let entry = target.and_then(|k| md.remotes.iter().find(|e| e.key.as_deref() == Some(k)));
    p.title_ex(&kind.title(), vec![Ctl::Button(t("settings.apply_others"), Act::CopyOpen), Ctl::Button(t("settings.reset"), Act::Reset(kind))]);
    if let (Some(key), Some(e)) = (target, entry) {
        let rc = &cfg.remotes[key];
        let (x, w, f, dim) = (p.x0, p.w, p.font(13.0, FW_NORMAL), p.t.dim);
        p.paragraph(&format!("{} \u{00B7} {} {}", e.name, e.os, e.arch).trim().to_string(), x, w, f, dim);
        if !rc.preset.is_empty() {
            let mates: Vec<String> = cfg.preset_mates(key).iter().map(|m| md.remotes.iter().find(|e| e.key.as_deref() == Some(m.as_str())).map(|e| e.name.clone()).unwrap_or(m.clone())).collect();
            let desc = if mates.is_empty() { t("settings.preset_alone") } else { tf("settings.preset_mates", &[("list", &mates.join(", "))]) };
            p.row(&tf("settings.preset_banner", &[("name", &rc.preset)]), &desc, vec![Ctl::Button(t("settings.unlink"), Act::Preset(key.to_string(), String::new()))]);
        }
        if !feeds(&e.has, kind) {
            p.row(&tf("settings.not_sent", &[("name", &e.name)]), "", vec![]);
            return;
        }
        remote_strip_lines(p, md, kind, key, e);
    } else {
        local_strip_lines(p, md, kind, mi);
    }

    for g in GROUPS.iter().filter(|g| g.kind == kind) {
        graph_cards(p, g, parts);
    }

    p.head(&t("settings.chart_look"));
    let l = parts.prefs.look(kind);
    let own = popup::graphs::own_colors(p.t, kind);
    let mut pairs = vec![(own.0, own.1, l.palette == 0, Act::Palette(kind, 0))];
    for (i, (light, dark)) in PAIRS.iter().enumerate() {
        let c = if p.t.light { light } else { dark };
        pairs.push((c[0], c[1], l.palette as usize == i + 1, Act::Palette(kind, i as u8 + 1)));
    }
    let fills = [("gradient", "settings.fill_gradient"), ("flat", "settings.fill_flat"), ("none", "settings.fill_none")];
    p.lines(vec![
        (None, t("settings.colours"), vec![Ctl::Swatches(pairs)]),
        (None, t("settings.fill"), vec![Ctl::Segments(fills.iter().map(|(id, key)| (t(key), l.fill == *id, Act::Fill(kind, id))).collect())]),
        (None, t("settings.grid"), vec![Ctl::Check(l.grid, Act::Grid(kind))]),
    ]);

    let order_list = match target.and_then(|k| cfg.remotes.get(k)) {
        Some(rc) => &rc.popup_order,
        None => &cfg.popup_order,
    };
    if !parts.items.is_empty() {
        p.head(&t("settings.rows"));
        let f = p.font(12.0, FW_NORMAL);
        let (x, w, dim) = (p.x0, p.w, p.t.dim);
        p.paragraph(&t("settings.rows_hint"), x, w, f, dim);
        p.y += p.s(6.0);
        // rows, then blocks: each sorts among its own
        for block in [false, true] {
            let list: Vec<&Item> = parts.items.iter().filter(|i| i.block == block).collect();
            if list.is_empty() {
                continue;
            }
            let keys: Vec<&str> = list.iter().map(|i| i.key).collect();
            let place = arrange(&keys, order_list);
            let n = place.len();
            let shown: Vec<String> = place.iter().map(|i| keys[*i].to_string()).collect();
            let swapped = |a: usize, b: usize| {
                let mut v = shown.clone();
                v.swap(a, b);
                Act::Order(merge_order(order_list, &v))
            };
            let mut lines = Vec::new();
            for (at, i) in place.iter().enumerate() {
                let it = list[*i];
                let mut ctls = Vec::new();
                // the file cache belongs to its graph: it only switches off
                if it.key != "mem.file_cache" {
                    if it.hidden {
                        ctls.push(Ctl::Text(t("settings.off")));
                    } else {
                        let flip = |on: bool| if on { Act::Fold(it.key.into()) } else { Act::More(String::new()) };
                        ctls.push(Ctl::Segments(vec![(t("settings.at_once"), it.on, flip(!it.on)), (t("settings.under_more"), !it.on, flip(it.on))]));
                    }
                    if n > 1 {
                        ctls.push(Ctl::Arrows(true, (at > 0).then(|| swapped(at, at - 1)), (at + 1 < n).then(|| swapped(at, at + 1))));
                    }
                }
                lines.push((Some((!it.hidden, Act::Hide(it.key.into()))), it.label.clone(), ctls));
            }
            p.lines(lines);
        }
    }

    if !matches!(kind, Kind::Net | Kind::Battery) {
        let rows = parts.prefs.rows(kind) as u32;
        let mut ctls = Vec::new();
        if rows > 0 {
            let mut counts = vec![3u32, 5, 8, 10, 15, 20];
            if !counts.contains(&rows) {
                counts.push(rows);
                counts.sort();
            }
            ctls = vec![Ctl::Text(t("settings.rows_n")), Ctl::Segments(counts.into_iter().map(|n| (n.to_string(), n == rows, Act::Rows(kind, n))).collect())];
        }
        let on = if rows > 0 { 0 } else { cfg.top_processes.max(3) };
        p.check_head(&t("settings.processes"), rows > 0, Act::Rows(kind, on), ctls);
    }
}

/// A graph of the popup: switched on or off, and a card with a picture for every kind.
fn graph_cards(p: &mut Pen, g: &'static popup::Group, parts: &mut Parts) {
    let now = parts.prefs.chart(g.key);
    let off = now == "off";
    let title = t(g.title);
    p.check_head(&title, !off, Act::Chart(g.key, if off { g.kinds[0].0 } else { "off" }), vec![]);
    let gap = p.s(8.0);
    let cols = if p.w < p.s(440.0) { 2 } else { 4 };
    let cw = (p.w - gap * (cols - 1)) / cols;
    let pad = p.s(8.0);
    let (pw, ph) = (cw - pad * 2, (cw - pad * 2) * 150 / 300);
    let f = p.font(12.0, FW_NORMAL);
    let th = p.c.measure_text("Ag", f).1;
    let names: Vec<Vec<String>> = g.kinds.iter().map(|k| p.wrap(&t(k.1), pw, f)).collect();
    // pictures of other widths (the window was resized) are not needed again
    parts.pictures.made.retain(|(key, _, w), _| *key != g.key || *w == pw);
    for (r, row) in g.kinds.chunks(cols as usize).enumerate() {
        let lines = names.iter().skip(r * cols as usize).take(row.len()).map(|n| n.len()).max().unwrap_or(1) as i32;
        let h = pad * 2 + ph + p.s(6.0) + th * lines;
        for (i, (id, _)) in row.iter().enumerate() {
            let x = p.x0 + i as i32 * (cw + gap);
            let y = p.y;
            let picture = parts.pictures.made.entry((g.key, id, pw)).or_insert_with(|| {
                let mut c = Canvas::new();
                c.resize(pw.max(1), ph.max(1));
                c.clear();
                parts.stage.picture(&mut c, p.t, g, id, parts.sample, parts.prefs);
                c
            });
            p.c.blit_rect(picture, 0, 0, pw, ph, x + pad, y + pad);
            for (l, text) in names[r * cols as usize + i].iter().enumerate() {
                p.c.draw_text_clipped(text, x + pad, y + pad + ph + p.s(6.0) + l as i32 * th, pw, f, p.t.text);
            }
            if off {
                p.c.fill_rect(x + 1, y + 1, cw - 2, h - 2, p.sh.page.alpha(0.6));
            }
            let on = now == *id;
            if !on && p.over(x, y, cw, h) {
                p.c.fill_round_rect(x, y, cw, h, p.s(4.0) as f32, p.sh.hover);
            }
            p.card(x, y, cw, h);
            let (radius, line) = (p.s(4.0) as f32, if on { p.t.accent } else { p.sh.line });
            p.c.stroke_round_rect_r(x, y, cw, h, radius, line);
            if on {
                for k in 1..p.s(2.0).max(2) {
                    p.c.stroke_round_rect_r(x + k, y + k, cw - k * 2, h - k * 2, radius, line);
                }
            }
            p.spot(x, y, cw, h, Act::Chart(g.key, id));
        }
        p.y += h + gap;
    }
}

pub struct SettingsWindow {
    hinstance: HINSTANCE,
    pub hwnd: HWND,
    pub visible: bool,
    pub page: Page,
    machine: Option<String>,
    /// the machine the module pages set up: None = this PC
    pub target: Option<String>,
    copy: CopyState,
    canvas: Canvas,
    body: Canvas,
    popup: Canvas,
    dirty: bool,
    /// the example popup is out of date
    stale: bool,
    /// only the data changed since the last frame: a module page can keep its drawn body
    data_only: bool,
    /// the controls of the page as last drawn, for a frame that keeps the body
    page_spots: Vec<Spot>,
    spots: Vec<Spot>,
    /// page area and preview area in client coordinates
    page_rect: (i32, i32, i32, i32),
    side_rect: (i32, i32, i32, i32),
    scroll: i32,
    side_scroll: i32,
    page_h: i32,
    side_h: i32,
    /// dragging the scroll bar: mouse y and scroll at the press
    drag: Option<(i32, i32)>,
    mouse: Option<(i32, i32)>,
    pressed: Option<String>,
    focus: Option<String>,
    /// the focus ring shows once the keyboard is used
    keys: bool,
    stage: Stage,
    sample: MetricsData,
    pictures: Pictures,
    items: Vec<Item>,
    more: Vec<More>,
    /// folds open in the example
    open: HashSet<String>,
    pub displays: Vec<(String, String)>,
}

impl SettingsWindow {
    pub fn new(hinstance: HINSTANCE) -> Self {
        Self {
            hinstance,
            hwnd: HWND::default(),
            visible: false,
            page: Page::General,
            machine: None,
            target: None,
            copy: CopyState::default(),
            canvas: Canvas::new(),
            body: Canvas::new(),
            popup: Canvas::new(),
            dirty: true,
            stale: true,
            data_only: false,
            page_spots: Vec::new(),
            spots: Vec::new(),
            page_rect: (0, 0, 0, 0),
            side_rect: (0, 0, 0, 0),
            scroll: 0,
            side_scroll: 0,
            page_h: 0,
            side_h: 0,
            drag: None,
            mouse: None,
            pressed: None,
            focus: None,
            keys: false,
            stage: Stage::default(),
            sample: preview::sample(),
            pictures: Pictures::default(),
            items: Vec::new(),
            more: Vec::new(),
            open: HashSet::new(),
            displays: Vec::new(),
        }
    }

    /// The module whose page is on screen: its details are sampled as for an open popup.
    pub fn kind(&self) -> Option<Kind> {
        match self.page {
            Page::Module(k) if self.visible => Some(k),
            _ => None,
        }
    }

    pub fn dpi(&self) -> Option<u32> {
        if self.hwnd.is_invalid() { None } else { util::dpi_for_window(self.hwnd) }
    }

    /// Open (or bring forward) the window, centred on the screen under the mouse the first time.
    pub fn show(&mut self, page: Option<Page>, dpi: u32, light: bool) {
        if let Some(p) = page {
            self.go(p);
        }
        if self.hwnd.is_invalid() {
            let cls = wide(CLASS);
            let name = wide(&title());
            let s = |dip: i32| dip * dpi as i32 / 96;
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            unsafe {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi);
            }
            let r = mi.rcWork;
            let (w, h) = (s(1240).min(r.right - r.left), s(860).min(r.bottom - r.top));
            let (x, y) = (r.left + (r.right - r.left - w) / 2, r.top + (r.bottom - r.top - h) / 2);
            let hwnd = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), pcwstr(&cls), pcwstr(&name), WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, self.hinstance, None) };
            let Ok(hwnd) = hwnd else {
                log!("settings window: CreateWindowExW failed");
                return;
            };
            self.hwnd = hwnd;
            // the application icon (winresource puts it under id 32512) in the title bar and Alt+Tab
            unsafe {
                for (which, dip) in [(ICON_SMALL, 16), (ICON_BIG, 32)] {
                    let px = s(dip);
                    if let Ok(icon) = LoadImageW(self.hinstance, PCWSTR(32512 as *const u16), IMAGE_ICON, px, px, LR_DEFAULTCOLOR) {
                        SendMessageW(hwnd, WM_SETICON, WPARAM(which as usize), LPARAM(icon.0 as isize));
                    }
                }
            }
        }
        self.dress(light);
        unsafe {
            let _ = ShowWindow(self.hwnd, if IsIconic(self.hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.visible = true;
        self.refresh();
    }

    /// The title bar follows the theme, its text the language.
    pub fn dress(&self, light: bool) {
        if self.hwnd.is_invalid() {
            return;
        }
        let dark = BOOL(if light { 0 } else { 1 });
        // DWMWA_CAPTION_COLOR (Windows 11): the title bar in the window's own colour
        let bg = shades(light).window;
        let caption = bg.r as u32 | (bg.g as u32) << 8 | (bg.b as u32) << 16;
        let name = wide(&title());
        unsafe {
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(self.hwnd, windows::Win32::Graphics::Dwm::DWMWA_CAPTION_COLOR, &caption as *const _ as _, 4);
            let _ = SetWindowTextW(self.hwnd, pcwstr(&name));
        }
    }

    pub fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
            self.mouse = None;
            // a hidden window keeps no frame buffers: they come back with the next frame
            self.canvas = Canvas::new();
            self.body = Canvas::new();
            self.popup = Canvas::new();
            self.pictures = Pictures::default();
            self.page_spots.clear();
            self.stale = true;
            self.dirty = true;
        }
    }

    fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.scroll = 0;
            self.side_scroll = 0;
            self.items.clear();
            self.open.clear();
        }
        self.stale = true;
    }

    /// New data or settings: draw again on the next paint.
    pub fn refresh(&mut self) {
        if self.visible {
            self.stale = true;
            self.invalidate();
        }
    }

    /// Set up another machine on the module pages (None = this PC).
    pub fn set_target(&mut self, target: Option<String>) {
        if self.target != target {
            self.target = target;
            self.items.clear();
            self.open.clear();
            if self.page == Page::Copy {
                self.page = self.copy.back.unwrap_or(Page::General);
            }
        }
        self.stale = true;
    }

    /// The window changed size: draw again with what is already built.
    pub fn resized(&mut self) {
        if self.visible {
            self.invalidate();
        }
    }

    /// New data, nothing else: the example is drawn again, a module page keeps its body.
    pub fn data_tick(&mut self) {
        if self.visible {
            self.stale = true;
            if !self.dirty {
                self.data_only = true;
            }
            self.dirty = true;
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }

    fn invalidate(&mut self) {
        self.data_only = false;
        self.dirty = true;
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    pub fn dirty(&self) -> bool {
        self.visible && self.dirty
    }

    pub fn client(&self) -> (i32, i32) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        (rc.right - rc.left, rc.bottom - rc.top)
    }

    /// Draw the window, `w` x `h` px, into the back buffer.
    pub fn render(&mut self, md: &Model, w: i32, h: i32) {
        if w < 40 || h < 40 {
            return;
        }
        self.dirty = false;
        let th = &md.theme;
        let sh = shades(th.light);
        let s = |dip: f32| th.s(dip);
        let kind = match self.page {
            Page::Module(k) => Some(k),
            _ => None,
        };
        let slim = w < s(720.0);
        let nav_w = s(if slim { NAV_SLIM_DIP } else { NAV_DIP });
        let sided = kind.is_some() || (self.page == Page::Remotes && md.remotes.iter().any(|e| e.key.is_some()));
        let side_w = if sided && w >= nav_w + s(PREVIEW_DIP) + s(400.0) { s(PREVIEW_DIP) } else { 0 };
        let mut spots = Vec::new();
        self.canvas.resize(w, h);
        self.canvas.fill_rect(0, 0, w, h, sh.window);

        // the example first: it tells which items the popup has
        let items_before = self.items.clone();
        // of the machine the module pages set up
        let target = md.target.as_deref().filter(|k| md.cfg.remotes.contains_key(*k));
        let prefs = md.cfg.popup_prefs_for(target);
        if let Some(k) = kind {
            if self.stale || self.items.is_empty() {
                let (own, theme_t) = match target {
                    None => (md.m, th.clone()),
                    Some(key) => (md.target_data.unwrap_or(&self.sample), remote_theme(md.cfg, th, key)),
                };
                let data = if preview::has_data(own, k) { own } else { &self.sample };
                let (rows, order) = match target.and_then(|k| md.cfg.remotes.get(k)) {
                    None => (&md.cfg.popup_rows, &md.cfg.popup_order),
                    Some(rc) => (&rc.popup_rows, &rc.popup_order),
                };
                let flipped: HashSet<String> = rows.iter().cloned().collect();
                let (ph, items, more) = self.stage.popup(&mut self.popup, &theme_t, k, data, s(360.0), &prefs, &flipped, order, &self.open);
                self.side_h = ph + s(64.0);
                self.items = items;
                self.more = more;
            }
        }
        self.stale = false;

        // the pages
        let focus = self.focus.as_deref().filter(|_| self.keys);
        let page = (nav_w, 0, w - nav_w - side_w, h);
        self.page_rect = page;
        self.scroll = self.scroll.clamp(0, (self.page_h - h).max(0));
        let margin = s(if slim { 16.0 } else { 24.0 });
        let look_key = format!("{} {} {:?} {:?} {:?}", th.light, th.scale, kind.map(|k| prefs.look(k)), kind.map(|k| popup::graphs::own_colors(th, k)), target);
        if self.pictures.look != look_key {
            self.pictures = Pictures { look: look_key, made: HashMap::new() };
        }
        // some slack: a narrower window wraps text and makes the page a little taller, which
        // would otherwise cost a second pass on nearly every resize step
        let mut tall = (self.page_h + s(96.0)).max(h).max(s(400.0));
        // a data tick on a module page whose items did not change: the body drawn last time
        // still holds (it shows settings, not data), only the example is new
        let keep = self.data_only && kind.is_some() && self.items == items_before && self.body.w == page.2 && !self.page_spots.is_empty();
        self.data_only = false;
        if keep {
            spots.extend(self.page_spots.iter().cloned());
        }
        while !keep {
            self.body.resize(page.2, tall);
            self.body.clear();
            let mouse = self.mouse.filter(|(x, _)| *x >= page.0 && *x < page.0 + page.2 && self.drag.is_none()).map(|(x, y)| (x - page.0, y + self.scroll));
            let mut p = Pen {
                c: &mut self.body,
                t: th,
                sh: &sh,
                zone: Zone::Page,
                x0: margin,
                w: (page.2 - margin * 2).min(s(960.0)),
                y: s(16.0),
                mouse,
                focus,
                spots: Vec::new(),
                row: String::new(),
                n: 0,
            };
            match self.page {
                Page::General => general(&mut p, md),
                Page::Look => look(&mut p, md),
                Page::Strip => strip(&mut p, md),
                Page::Remotes => remotes(&mut p, md, self.machine.as_deref()),
                Page::About => about_page(&mut p, md),
                Page::Module(k) => module(&mut p, md, k, &mut Parts { prefs: &prefs, items: &self.items, pictures: &mut self.pictures, stage: &mut self.stage, sample: &self.sample }),
                Page::Copy => copy_page(&mut p, md, &self.copy),
            }
            let used = p.y + s(24.0);
            let found = std::mem::take(&mut p.spots);
            self.page_h = used;
            if used > tall && tall < 30_000 {
                tall = used;
                continue;
            }
            self.page_spots = found.clone();
            spots.extend(found);
            break;
        }
        self.scroll = self.scroll.clamp(0, (self.page_h - h).max(0));
        self.canvas.fill_rect(page.0, 0, page.2, h, sh.page);
        self.canvas.fill_rect(page.0, 0, 1, h, sh.line);
        self.canvas.blit_rect(&self.body, 0, self.scroll, page.2, h.min(self.body.h - self.scroll), page.0, 0);
        if self.page_h > h {
            let (len, at) = self.thumb();
            let hot = self.drag.is_some() || self.mouse.map_or(false, |(x, _)| self.on_bar(x));
            let bw = s(if hot { 6.0 } else { 3.0 });
            self.canvas.fill_round_rect(page.0 + page.2 - bw - s(3.0), at, bw, len, bw as f32 / 2.0, th.text.alpha(0.42));
        }

        // the strip of the machine unfolded on the Remote page
        if side_w > 0 && kind.is_none() {
            let x = w - side_w;
            self.side_rect = (x, 0, side_w, h);
            self.side_scroll = self.side_scroll.clamp(0, (self.side_h - h).max(0));
            self.canvas.fill_rect(x, 0, side_w, h, sh.side);
            self.canvas.fill_rect(x, 0, 1, h, sh.line);
            let key = self.machine.clone().filter(|k| md.cfg.remotes.contains_key(k)).or_else(|| md.remotes.iter().find_map(|e| e.key.clone()));
            let mut p = Pen { c: &mut self.canvas, t: th, sh: &sh, zone: Zone::Preview, x0: x + s(20.0), w: side_w - s(40.0), y: s(4.0) - self.side_scroll, mouse: None, focus: None, spots: Vec::new(), row: "side".into(), n: 0 };
            remote_side(&mut p, md, key.as_deref());
            self.side_h = p.y + self.side_scroll + s(24.0);
        } else if side_w > 0 {
            let x = w - side_w;
            self.side_rect = (x, 0, side_w, h);
            self.side_scroll = self.side_scroll.clamp(0, (self.side_h - h).max(0));
            self.canvas.fill_rect(x, 0, side_w, h, sh.side);
            self.canvas.fill_rect(x, 0, 1, h, sh.line);
            let y = s(16.0) - self.side_scroll;
            let f = FontSpec { px: s(14.0), weight: FW_SEMIBOLD };
            let (_, fh) = self.canvas.draw_text_clipped(&t("settings.preview"), x + s(20.0), y, side_w - s(40.0), f, th.text);
            let (px, py) = (x + (side_w - self.popup.w) / 2, y + fh + s(12.0));
            self.canvas.fill_shadow(px, py, self.popup.w, self.popup.h, s(8.0) as f32, s(12.0) as f32, s(4.0), Color::rgba(0, 0, 0, 50));
            let (sy, dy) = ((-py).max(0), py.max(0));
            self.canvas.blit_rect(&self.popup, 0, sy, self.popup.w, (self.popup.h - sy).min(h - dy), px, dy);
            for (mx, my, mw, mh, key) in &self.more {
                spots.push(Spot { zone: Zone::Preview, x: px + mx, y: py + my, w: *mw, h: *mh, id: format!("more {key}"), act: Act::More(key.clone()) });
            }
        } else {
            self.side_rect = (0, 0, 0, 0);
        }

        // navigation
        let mut p = Pen { c: &mut self.canvas, t: th, sh: &sh, zone: Zone::Nav, x0: s(8.0), w: nav_w - s(16.0), y: s(8.0), mouse: self.mouse, focus, spots: Vec::new(), row: "nav".into(), n: 0 };
        // everything fits: the rows get lower on a low window
        let rh = ((h - s(16.0) - s(44.0) - s(if slim { 44.0 } else { 86.0 })) / 12 - s(4.0)).clamp(s(24.0), s(36.0));
        nav(&mut p, md, self.page, slim, rh);
        let mut all = std::mem::take(&mut p.spots);
        all.extend(spots);
        self.spots = all;
    }

    /// The scroll bar's thumb: length and top.
    fn thumb(&self) -> (i32, i32) {
        let (_, _, _, h) = self.page_rect;
        let len = (h as i64 * h as i64 / self.page_h.max(1) as i64) as i32;
        let len = len.max(24).min(h);
        let range = (self.page_h - h).max(1);
        (len, ((h - len) as i64 * self.scroll as i64 / range as i64) as i32)
    }

    fn on_bar(&self, x: i32) -> bool {
        let (px, _, pw, h) = self.page_rect;
        self.page_h > h && x >= px + pw - 14 && x < px + pw
    }

    pub fn paint(&mut self) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            self.canvas.paint_dc(hdc);
            let _ = EndPaint(self.hwnd, &ps);
        }
    }

    /// Rectangle of a control in client coordinates.
    fn place(&self, s: &Spot) -> (i32, i32, i32, i32) {
        match s.zone {
            Zone::Page => (s.x + self.page_rect.0, s.y - self.scroll, s.w, s.h),
            _ => (s.x, s.y, s.w, s.h),
        }
    }

    /// The control under a point; the smaller of two that overlap (a switch in a clickable row).
    fn at(&self, x: i32, y: i32) -> Option<&Spot> {
        self.spots
            .iter()
            .filter(|s| {
                let (sx, sy, sw, sh) = self.place(s);
                x >= sx && x < sx + sw && y >= sy && y < sy + sh
            })
            .min_by_key(|s| s.w * s.h)
    }

    pub fn mouse_at(&mut self, p: Option<(i32, i32)>) {
        if let (Some((y0, from)), Some((_, y))) = (self.drag, p) {
            let (_, _, _, h) = self.page_rect;
            let (len, _) = self.thumb();
            let range = (self.page_h - h).max(0);
            self.scroll = (from as i64 + (y - y0) as i64 * range as i64 / (h - len).max(1) as i64).clamp(0, range as i64) as i32;
            self.mouse = p;
            self.invalidate();
            return;
        }
        let name = |w: &Self, p: Option<(i32, i32)>| p.and_then(|(x, y)| w.at(x, y).map(|s| s.id.clone()).or_else(|| w.on_bar(x).then(|| "bar".into())));
        let before = name(self, self.mouse);
        self.mouse = p;
        if name(self, p) != before {
            self.invalidate();
        }
    }

    /// The button went down; true when the mouse is to be captured.
    pub fn press(&mut self, x: i32, y: i32) -> bool {
        self.keys = false;
        if self.on_bar(x) {
            let (len, at) = self.thumb();
            if y < at || y >= at + len {
                // beside the thumb: a page on
                let h = self.page_rect.3;
                self.wheel(x, y, if y < at { h } else { -h });
                return false;
            }
            self.drag = Some((y, self.scroll));
            return true;
        }
        self.pressed = self.at(x, y).map(|s| s.id.clone());
        self.focus = self.pressed.clone();
        false
    }

    /// The button went up: what was clicked.
    pub fn release(&mut self, x: i32, y: i32) -> Option<(Act, (i32, i32, i32, i32))> {
        if self.drag.take().is_some() {
            self.invalidate();
            return None;
        }
        let pressed = self.pressed.take()?;
        let s = self.at(x, y).filter(|s| s.id == pressed)?;
        Some((s.act.clone(), self.place(s)))
    }

    /// Scroll by `dy` px (up is positive) what is under the point.
    pub fn wheel(&mut self, x: i32, _y: i32, dy: i32) {
        let (sx, _, sw, h) = self.side_rect;
        if sw > 0 && x >= sx {
            self.side_scroll = (self.side_scroll - dy).clamp(0, (self.side_h - h).max(0));
        } else {
            self.scroll = (self.scroll - dy).clamp(0, (self.page_h - self.page_rect.3).max(0));
        }
        self.invalidate();
    }

    /// A key: what it chose, if anything.
    pub fn key(&mut self, vk: u32, shift: bool, line: i32) -> Option<(Act, (i32, i32, i32, i32))> {
        let h = self.page_rect.3;
        let x = self.page_rect.0;
        let at = self.focus.as_ref().and_then(|f| self.spots.iter().position(|s| s.id == *f));
        let nav = at.map_or(false, |i| self.spots[i].zone == Zone::Nav);
        match vk {
            // Tab; the arrows walk the navigation list
            0x09 | 0x26 | 0x28 if vk == 0x09 || nav => {
                let back = if vk == 0x09 { shift } else { vk == 0x26 };
                let n = self.spots.len();
                if n == 0 {
                    return None;
                }
                let next = match at {
                    Some(i) => (i + if back { n - 1 } else { 1 }) % n,
                    None => 0,
                };
                self.focus = Some(self.spots[next].id.clone());
                self.keys = true;
                let s = self.spots[next].clone();
                if s.zone == Zone::Page {
                    let edge = line;
                    if s.y - edge < self.scroll {
                        self.scroll = (s.y - edge).max(0);
                    } else if s.y + s.h + edge > self.scroll + h {
                        self.scroll = s.y + s.h + edge - h;
                    }
                }
                self.invalidate();
            }
            // Space, Enter
            0x20 | 0x0D => {
                let s = &self.spots[at?];
                self.keys = true;
                return Some((s.act.clone(), self.place(s)));
            }
            0x26 => self.wheel(x, 0, line),
            0x28 => self.wheel(x, 0, -line),
            0x21 => self.wheel(x, 0, h - line),
            0x22 => self.wheel(x, 0, line - h),
            0x24 => self.wheel(x, 0, i32::MAX / 4),
            0x23 => self.wheel(x, 0, -(i32::MAX / 4)),
            _ => {}
        }
        None
    }
}

fn nav(p: &mut Pen, md: &Model, now: Page, slim: bool, rh: i32) {
    // the machine the module pages set up
    let target = md.target.as_deref().filter(|k| md.cfg.remotes.contains_key(*k));
    let entry = target.and_then(|k| md.remotes.iter().find(|e| e.key.as_deref() == Some(k)));
    let tname = entry.map(|e| e.name.clone()).unwrap_or_else(|| t("settings.this_pc"));
    let dot = |online: bool| if online { Color::rgb(0x2E, 0xB8, 0x4F) } else { Color::rgb(0x9A, 0xA0, 0xA6) };
    let mut opts = vec![Opt { label: t("settings.this_pc"), on: target.is_none(), color: Some(dot(true)), act: Act::Target(None) }];
    for e in &md.remotes {
        let Some(k) = e.key.clone() else { continue };
        let preset = md.cfg.remotes.get(&k).map(|r| r.preset.clone()).unwrap_or_default();
        let label = if preset.is_empty() { e.name.clone() } else { format!("{}  \u{00B7}  {preset}", e.name) };
        opts.push(Opt { label, on: target == Some(k.as_str()), color: Some(dot(e.online)), act: Act::Target(Some(k)) });
    }
    {
        let (x, y) = (p.x0, p.y);
        let h = p.s(if slim { 36.0 } else { 52.0 });
        p.begin("machine");
        p.box_(x, y, p.w, h);
        let online = entry.map_or(true, |e| e.online);
        let r = p.s(5.0) as f32;
        if slim {
            p.c.fill_circle((x + p.w / 2) as f32, (y + h / 2) as f32, r, dot(online));
        } else {
            p.c.fill_circle((x + p.s(16.0)) as f32, (y + h / 2) as f32, r, dot(online));
            let (f, fd) = (p.font(14.0, FW_SEMIBOLD), p.font(12.0, FW_NORMAL));
            let desc = match entry {
                Some(e) => format!("{} {}", e.os, e.arch).trim().to_string(),
                None => "Windows".to_string(),
            };
            let (nh, dh) = (p.c.measure_text("Ag", f).1, p.c.measure_text("Ag", fd).1);
            let ty = y + (h - nh - dh) / 2;
            let tx = x + p.s(30.0);
            let tw = p.w - p.s(30.0) - p.s(28.0);
            p.c.draw_text_clipped(&tname, tx, ty, tw, f, p.t.text);
            p.c.draw_text_clipped(&desc, tx, ty + nh, tw, fd, p.t.dim);
            p.arrow(x + p.w - p.s(16.0), y + h / 2, 2, p.t.dim);
        }
        p.spot(x, y, p.w, h, Act::Menu(opts));
        p.y += h + p.s(6.0);
    }
    let mut list: Vec<(Option<String>, Page, Icon, String)> = vec![
        (Some(t("settings.all_machines")), Page::General, Icon::Home, t("settings.general")),
        (None, Page::Look, Icon::Look, t("settings.appearance")),
        (None, Page::Strip, Icon::Strip, t("settings.strip")),
    ];
    for (i, k) in widgets::MODULES.iter().enumerate() {
        let head = if entry.is_some() { tf("settings.for_machine", &[("name", &tname)]) } else { t("settings.this_pc") };
        list.push(((i == 0).then(|| head.clone()), Page::Module(*k), Icon::of(*k), k.title()));
    }
    list.push((Some(t("settings.other")), Page::Remotes, Icon::Remote, t("menu.remote")));
    list.push((None, Page::About, Icon::Info, t("menu.about")));
    let f = p.font(14.0, FW_NORMAL);
    let fs = p.font(12.0, FW_NORMAL);
    for (head, page, icon, text) in list {
        if let Some(h) = head {
            if slim {
                p.c.fill_rect(p.x0 + p.s(8.0), p.y + p.s(4.0), p.w - p.s(16.0), 1, p.sh.line);
                p.y += p.s(9.0);
            } else {
                p.c.draw_text_clipped(&h, p.x0 + p.s(12.0), p.y + p.s(3.0), p.w - p.s(12.0), fs, p.t.dim);
                p.y += p.s(22.0);
            }
        }
        // modules this machine lacks stay reachable, greyed: remote machines may have them
        let there = match (page, entry) {
            (Page::Module(k), Some(e)) => feeds(&e.has, k),
            (Page::Module(k), None) => widgets::MODULES.iter().position(|m| *m == k).map_or(true, |i| md.available[i]),
            _ => true,
        };
        let (x, y) = (p.x0, p.y);
        let r = p.s(4.0) as f32;
        if page == now {
            p.c.fill_round_rect(x, y, p.w, rh, r, p.t.text.alpha(0.07));
            let bar = p.s(16.0);
            p.c.fill_round_rect(x, y + (rh - bar) / 2, p.s(3.0), bar, p.s(1.5) as f32, p.t.accent);
        } else if p.over(x, y, p.w, rh) {
            p.c.fill_round_rect(x, y, p.w, rh, r, p.sh.hover);
        }
        let color = if there { p.t.text } else { p.t.dim.alpha(0.55) };
        let size = p.s(16.0);
        icon.draw(p.c, x + p.s(12.0), y + (rh - size) / 2, size, color);
        if !slim {
            let th = p.c.measure_text(&text, f).1;
            let tx = p.s(42.0);
            p.c.draw_text_clipped(&text, x + tx, y + (rh - th) / 2, p.w - tx - p.s(4.0), f, color);
        }
        p.spot(x, y, p.w, rh, Act::Page(page));
        p.y += rh + p.s(4.0);
    }
}

/// The window's title in the current language.
pub fn title() -> String {
    format!("WinStats \u{00B7} {}", t("menu.settings"))
}

/// Open the window, on `page` when one is given.
pub fn open(page: Option<Page>) {
    let displays = taskbar::displays();
    with_app(|app| {
        app.popup.hide("settings");
        app.settings.displays = displays.into_iter().map(|d| (d.id, d.label)).collect();
        let dpi = app.taskbar.as_ref().map(|t| t.dpi()).unwrap_or(96);
        let light = app.is_light();
        app.settings.show(page, dpi, light);
    });
    // the details of the page's module are sampled from now on
    with_app(|app| app.tick());
}

/// WM_PAINT of the window.
pub fn paint(app: &mut App) {
    if app.settings.dirty() {
        let mut theme = app.popup_theme();
        if let Some(d) = app.settings.dpi() {
            theme.scale = d as f32 / 96.0;
        }
        let mut available = [true; widgets::MODULE_COUNT];
        for (i, k) in widgets::MODULES.iter().enumerate() {
            available[i] = match k {
                Kind::Gpu => app.metrics.gpu_available,
                Kind::Npu => app.metrics.npu_available,
                Kind::Battery => app.metrics.battery_available,
                _ => true,
            };
        }
        // a machine forgotten meanwhile: back to this PC
        if app.settings.target.as_ref().map_or(false, |k| !app.cfg.remotes.contains_key(k)) {
            app.settings.set_target(None);
        }
        let target = app.settings.target.clone();
        let md = Model {
            cfg: &app.cfg,
            m: &app.metrics,
            theme,
            hybrid: app.metrics.cpu_hybrid(),
            splittable: app.metrics.cpu_breaks().iter().any(|b| *b),
            available,
            autostart: app.settings.page == Page::General && util::autostart_enabled(),
            update: app.update_available.clone(),
            remotes: app.remote_entries(),
            displays: app.settings.displays.clone(),
            vertical: app.taskbar.as_ref().map_or(false, |t| t.vertical()),
            strip_light: app.strip_light(),
            strip: Some(&app.canvas),
            parts: app.layout.iter().map(|(i, _, a, b, ..)| (app.widgets.get(*i).and_then(|w| w.source().map(str::to_string)), *a, *b)).collect(),
            target: target.clone(),
            target_data: target.as_ref().and_then(|k| app.remotes.agents.get(k)).map(|a| &a.data),
        };
        let (w, h) = app.settings.client();
        app.settings.render(&md, w, h);
    }
    app.settings.paint();
}

/// Carry out a click. `rect` is the control's place in the window (for a dropdown). Called
/// outside `with_app`: dialogs and menus run their own message loops.
pub fn run(hwnd: HWND, act: Act, rect: (i32, i32, i32, i32)) {
    match act {
        Act::Page(p) => {
            with_app(|app| app.settings.go(p));
            with_app(|app| app.tick());
        }
        Act::Cmd(c) => menu_command(c as u32),
        Act::Url(u) => open_url(u),
        Act::Menu(opts) => {
            if let Some(a) = choose(hwnd, &opts, rect) {
                run(hwnd, a, rect);
            }
            return;
        }
        Act::Machine(key) => {
            // a second click folds the machine again
            with_app(|app| app.settings.machine = if app.settings.machine.as_deref() == Some(key.as_str()) { None } else { Some(key) });
        }
        Act::More(key) => {
            with_app(|app| {
                if !key.is_empty() && !app.settings.open.remove(&key) {
                    app.settings.open.insert(key);
                }
            });
        }
        Act::Remote(id, item) => {
            // the entry's place in the list as it is now: the command ids go by it
            let entry = with_app(|app| {
                app.menu_remote = app.remote_entries();
                app.menu_remote.iter().position(|e| e.key.as_deref() == Some(id.as_str())).or_else(|| app.menu_remote.iter().position(|e| e.key.is_none() && e.id == id))
            })
            .flatten();
            if let Some(i) = entry {
                menu_command((MENU_REMOTE_BASE + i * MENU_REMOTE_STRIDE + item) as u32);
            }
        }
        Act::Display(id) => {
            with_app(|app| {
                app.cfg.monitor = id;
                app.cfg.save();
                app.tick();
            });
        }
        Act::Target(t) => with_app(|app| app.settings.set_target(t)).unwrap_or(()),
        Act::Setup(key) => {
            with_app(|app| {
                app.settings.set_target(Some(key));
                let first = widgets::MODULES.iter().copied().find(|k| app.settings_feeds(*k)).unwrap_or(Kind::Cpu);
                app.settings.go(Page::Module(first));
                app.tick();
            });
        }
        Act::CopyOpen => with_app(|app| app.copy_open()).unwrap_or(()),
        Act::CopyMod(k) => with_app(|app| flip(&mut app.settings.copy.mods, k)).unwrap_or(()),
        Act::CopyTo(m) => with_app(|app| flip(&mut app.settings.copy.to, m)).unwrap_or(()),
        Act::CopyLink(on) => with_app(|app| app.settings.copy.link = on).unwrap_or(()),
        Act::CopyName => {
            if let Some((name, place)) = with_app(|app| (app.settings.copy.name.clone(), dialog_place(app))) {
                if let Some(n) = input::prompt(&t("settings.preset_name"), &t("settings.preset_name"), &name, 40, place, &t("dialog.ok"), &t("dialog.cancel")) {
                    let n = n.trim().to_string();
                    if !n.is_empty() {
                        with_app(|app| app.settings.copy.name = n);
                    }
                }
            }
        }
        Act::CopyRun => with_app(|app| app.copy_run()).unwrap_or(()),
        Act::Preset(key, name) => with_app(|app| app.join_preset(&key, &name)).unwrap_or(()),
        Act::PresetNew(key) => {
            if let Some((name, place)) = with_app(|app| (app.next_preset_name(), dialog_place(app))) {
                if let Some(n) = input::prompt(&t("settings.preset_name"), &t("settings.preset_name"), &name, 40, place, &t("dialog.ok"), &t("dialog.cancel")) {
                    let n = n.trim().to_string();
                    if !n.is_empty() {
                        with_app(|app| app.join_preset(&key, &n));
                    }
                }
            }
        }
        other => {
            with_app(|app| {
                let target = app.settings.target.clone().filter(|k| app.cfg.remotes.contains_key(k));
                change(&mut app.cfg, other, target.as_deref());
                if let Some(k) = &target {
                    app.sync_preset(k);
                }
                app.cfg.save();
                app.apply_prefs();
                app.popup.relayout();
                app.render_popup(false);
            });
        }
    }
    with_app(|app| {
        let light = app.is_light();
        app.settings.dress(light);
        app.settings.refresh();
    });
}

/// The changes that are only a new value in the configuration, of the popups of `target`
/// (None = this PC; a remote machine gets its own copy of this PC's settings first).
fn change(cfg: &mut Config, act: Act, target: Option<&str>) {
    let top = cfg.top_processes;
    let legacy_bar = cfg.mem_breakdown_bar;
    if let Some(k) = target {
        cfg.own_popup_prefs(k);
    }
    let (charts, look, hidden, rows, order) = match target {
        None => (&mut cfg.charts, &mut cfg.popup_look, &mut cfg.popup_hidden, &mut cfg.popup_rows, &mut cfg.popup_order),
        Some(k) => {
            let Some(rc) = cfg.remotes.get_mut(k) else { return };
            let (Some(c), Some(l), Some(h)) = (rc.charts.as_mut(), rc.popup_look.as_mut(), rc.popup_hidden.as_mut()) else { return };
            (c, l, h, &mut rc.popup_rows, &mut rc.popup_order)
        }
    };
    let clean = |look: &mut BTreeMap<String, PopupLook>, kind: Kind| {
        // a look back at the defaults needs no entry
        if look.get(kind.key()) == Some(&Default::default()) {
            look.remove(kind.key());
        }
    };
    let mut mem_bar = None;
    match act {
        Act::Chart(group, id) => {
            if group == "mem" {
                mem_bar = Some(id == "bar");
            }
            let default = GROUPS.iter().any(|g| g.key == group && g.kinds[0].0 == id);
            // the old switch of the memory breakdown would bring the bar back on a remote machine
            if default && !(target.is_some() && group == "mem" && legacy_bar) {
                charts.remove(group);
            } else {
                charts.insert(group.into(), id.into());
            }
        }
        Act::Palette(k, n) => {
            look.entry(k.key().into()).or_default().palette = n;
            clean(look, k);
        }
        Act::Fill(k, f) => {
            look.entry(k.key().into()).or_default().fill = f.into();
            clean(look, k);
        }
        Act::Grid(k) => {
            let l = look.entry(k.key().into()).or_default();
            l.grid = !l.grid;
            clean(look, k);
        }
        Act::Rows(k, n) => {
            let n = (n != top).then_some(n);
            look.entry(k.key().into()).or_default().processes = n;
            clean(look, k);
        }
        Act::Hide(key) => toggle(hidden, key),
        Act::Fold(key) => toggle(rows, key),
        Act::Order(list) => *order = list,
        Act::Reset(k) => {
            for g in GROUPS.iter().filter(|g| g.kind == k) {
                charts.remove(g.key);
            }
            if k == Kind::Mem {
                mem_bar = Some(false);
            }
            look.remove(k.key());
            let prefix = format!("{}.", k.key());
            for list in [hidden, rows, order] {
                list.retain(|s| !s.starts_with(&prefix));
            }
        }
        _ => {}
    }
    if let (None, Some(on)) = (target, mem_bar) {
        cfg.mem_breakdown_bar = on;
    }
}

/// A dropdown under the control at `rect`: what was chosen.
fn choose(hwnd: HWND, opts: &[Opt], rect: (i32, i32, i32, i32)) -> Option<Act> {
    let (x, y, w, h) = rect;
    let dpi = util::dpi_for_window(hwnd).unwrap_or(96);
    with_app(|app| menu::set_dark(!app.is_light()));
    let r = unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (i, o) in opts.iter().enumerate() {
            menu_color_item(menu, i + 1, &o.label.replace('&', "&&"), o.on, o.color, dpi);
        }
        let mut a = POINT { x, y };
        let mut b = POINT { x: x + w, y: y + h };
        let _ = ClientToScreen(hwnd, &mut a);
        let _ = ClientToScreen(hwnd, &mut b);
        // the control stays uncovered when the menu opens upwards
        let params = TPMPARAMS { cbSize: std::mem::size_of::<TPMPARAMS>() as u32, rcExclude: RECT { left: a.x, top: a.y, right: b.x, bottom: b.y } };
        let r = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTALIGN | TPM_VERTICAL).0, b.x, b.y, hwnd, Some(&params));
        let _ = DestroyMenu(menu);
        menu::free_bitmaps();
        r
    };
    opts.get((r.0 as usize).checked_sub(1)?).map(|o| o.act.clone())
}

pub unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let xy = |l: LPARAM| ((l.0 & 0xFFFF) as i16 as i32, ((l.0 >> 16) & 0xFFFF) as i16 as i32);
    match msg {
        WM_PAINT => {
            if with_app(paint).is_none() {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            // the example does not depend on the window size: only draw again, do not rebuild it
            with_app(|app| app.settings.resized());
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let r = lparam.0 as *const RECT;
            if !r.is_null() {
                unsafe {
                    let r = *r;
                    let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
            with_app(|app| app.settings.refresh());
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = lparam.0 as *mut MINMAXINFO;
            if !mmi.is_null() {
                let k = util::dpi_for_window(hwnd).unwrap_or(96) as i32;
                unsafe {
                    (*mmi).ptMinTrackSize = POINT { x: 560 * k / 96, y: 480 * k / 96 };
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
            with_app(|app| app.settings.mouse_at(Some(p)));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| app.settings.mouse_at(None));
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = xy(lparam);
            if with_app(|app| app.settings.press(x, y)) == Some(true) {
                unsafe { SetCapture(hwnd) };
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = xy(lparam);
            let hit = with_app(|app| app.settings.release(x, y)).flatten();
            unsafe {
                let _ = ReleaseCapture();
            }
            if let Some((act, rect)) = hit {
                run(hwnd, act, rect);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with_app(|app| app.settings.drag = None);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let (x, y) = xy(lparam);
            let turn = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut p = POINT { x, y };
            let dpi = util::dpi_for_window(hwnd).unwrap_or(96) as i32;
            unsafe {
                let _ = ScreenToClient(hwnd, &mut p);
            }
            with_app(|app| app.settings.wheel(p.x, p.y, turn * dpi / 96 * 3 / 5));
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == 0x1B => {
            with_app(|app| app.settings.hide());
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let shift = unsafe { GetKeyState(0x10) } < 0;
            let line = util::dpi_for_window(hwnd).unwrap_or(96) as i32 / 2;
            if let Some((act, rect)) = with_app(|app| app.settings.key(wparam.0 as u32, shift, line)).flatten() {
                run(hwnd, act, rect);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            with_app(|app| app.settings.hide());
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: Option<&str>, name: &str, os: &str, online: bool) -> RemoteEntry {
        RemoteEntry {
            key: key.map(Into::into),
            id: format!("id-{name}"),
            name: name.into(),
            os: os.into(),
            arch: "aarch64".into(),
            address: String::new(),
            enabled: key.is_some(),
            state: t(if key.is_none() { "remote.found" } else if online { "remote.online" } else { "remote.offline" }),
            online,
            load: online.then_some((0.59, 0.41)),
            has: ["cpu", "mem", "net", "disk", "gpu"].iter().map(|s| s.to_string()).collect(),
            hybrid: true,
            splittable: true,
        }
    }

    /// Draw a page `w` x `h` DIP as the window would.
    fn draw(win: &mut SettingsWindow, cfg: &Config, m: &MetricsData, light: bool, scale: f32, w: f32, h: f32) {
        let strip = {
            let mut c = Canvas::new();
            c.resize(300, 48);
            c.clear();
            c
        };
        let md = Model {
            cfg,
            m,
            theme: preview::test_theme(light, scale),
            hybrid: true,
            splittable: true,
            available: [true; widgets::MODULE_COUNT],
            autostart: true,
            update: None,
            remotes: vec![entry(Some("rpi5"), "rpi5", "Linux", true), entry(Some("node2"), "node2", "Linux", false), entry(None, "nas", "Linux", false)],
            displays: vec![("a".into(), "Dell U2723QE".into())],
            vertical: false,
            strip_light: light,
            strip: Some(&strip),
            parts: vec![(None, 0, 200), (Some("rpi5".into()), 200, 300)],
            target: win.target.clone(),
            target_data: None,
        };
        win.stale = true;
        win.render(&md, (w * scale) as i32, (h * scale) as i32);
    }

    fn config() -> Config {
        let mut cfg = Config::default();
        cfg.remotes.insert("rpi5".into(), config::RemoteCfg { name: "rpi5".into(), enabled: true, label: "rpi".into(), ..Default::default() });
        cfg.widgets.push("rpi5/cpu_line".into());
        cfg
    }

    const PAGES: [Page; 12] = [
        Page::General,
        Page::Look,
        Page::Strip,
        Page::Module(Kind::Cpu),
        Page::Module(Kind::Gpu),
        Page::Module(Kind::Npu),
        Page::Module(Kind::Mem),
        Page::Module(Kind::Disk),
        Page::Module(Kind::Net),
        Page::Module(Kind::Battery),
        Page::Remotes,
        Page::About,
    ];

    /// Every page draws at every width and scale, its controls inside the page and each with a
    /// name of its own (the keyboard focus goes by it).
    #[test]
    fn pages_draw_and_their_controls_fit() {
        i18n::set_language("en");
        let (cfg, m) = (config(), MetricsData::default());
        for page in PAGES {
            for (scale, w) in [(1.0, 1240.0), (1.0, 560.0), (1.5, 900.0)] {
                let mut win = SettingsWindow::new(HINSTANCE::default());
                win.go(page);
                draw(&mut win, &cfg, &m, true, scale, w, 700.0);
                assert!(win.spots.len() > 12, "{page:?}");
                let mut ids: Vec<&str> = win.spots.iter().map(|s| s.id.as_str()).collect();
                ids.sort();
                let n = ids.len();
                ids.dedup();
                assert_eq!(n, ids.len(), "{page:?}: two controls with one name");
                let pw = win.page_rect.2;
                for s in win.spots.iter().filter(|s| s.zone == Zone::Page) {
                    assert!(s.x >= 0 && s.x + s.w <= pw && s.y >= 0 && s.y + s.h <= win.page_h, "{page:?} at {w} x{scale}: {} outside", s.id);
                }
            }
        }
    }

    #[test]
    fn clicks_find_the_smaller_control_and_scroll_with_the_page() {
        i18n::set_language("en");
        let (cfg, m) = (config(), MetricsData::default());
        let mut win = SettingsWindow::new(HINSTANCE::default());
        win.go(Page::Remotes);
        draw(&mut win, &cfg, &m, true, 1.0, 1240.0, 500.0);
        let sw = win.spots.iter().find(|s| s.act == Act::Remote("rpi5".into(), RM_CONNECT)).unwrap().clone();
        let (x, y, w, h) = win.place(&sw);
        assert_eq!(win.at(x + w / 2, y + h / 2).unwrap().act, sw.act);
        // left of the preset dropdown: the row itself, which unfolds the machine
        assert_eq!(win.at(x - 400, y + h / 2).unwrap().act, Act::Machine("rpi5".into()));
        win.scroll = 40;
        assert_eq!(win.at(x + w / 2, y + h / 2 - 40).unwrap().act, sw.act);
    }

    #[test]
    fn changes_reach_the_configuration_and_reset_undoes_them() {
        let mut cfg = Config::default();
        let before = toml::to_string(&cfg).unwrap();
        for a in [
            Act::Chart("load", "ring"),
            Act::Chart("cores", "off"),
            Act::Palette(Kind::Cpu, 2),
            Act::Fill(Kind::Cpu, "flat"),
            Act::Grid(Kind::Cpu),
            Act::Rows(Kind::Cpu, 3),
            Act::Hide("cpu.uptime".into()),
            Act::Fold("cpu.load".into()),
            Act::Order(vec!["cpu.uptime".into(), "cpu.load".into()]),
        ] {
            change(&mut cfg, a, None);
        }
        let p = cfg.popup_prefs();
        assert_eq!((p.chart("load"), p.chart("cores"), p.rows(Kind::Cpu)), ("ring", "off", 3));
        assert!(p.hidden.contains("cpu.uptime"));
        assert_eq!(p.look(Kind::Cpu).palette, 2);
        change(&mut cfg, Act::Hide("mem.free".into()), None);
        change(&mut cfg, Act::Reset(Kind::Cpu), None);
        assert_eq!(cfg.popup_hidden, ["mem.free"], "other modules keep theirs");
        cfg.popup_hidden.clear();
        assert_eq!(toml::to_string(&cfg).unwrap(), before);
    }

    /// The pages as pictures, for a look by eye.
    #[test]
    #[ignore]
    fn settings_previews() {
        let dir = std::path::Path::new("target/previews");
        let _ = std::fs::create_dir_all(dir);
        i18n::set_language(&std::env::var("PREVIEW_LANG").unwrap_or("ru".into()));
        let cfg = config();
        for light in [true, false] {
            for (i, page) in PAGES.iter().enumerate() {
                let mut win = SettingsWindow::new(HINSTANCE::default());
                win.go(*page);
                let sample = preview::sample();
                draw(&mut win, &cfg, &sample, light, 1.0, 1240.0, 860.0);
                let h = win.page_h.max(win.side_h) as f32;
                draw(&mut win, &cfg, &sample, light, 1.0, 1240.0, h);
                win.canvas.save_bmp(&dir.join(format!("set_{i}_{}.bmp", if light { "light" } else { "dark" })), WHITE).unwrap();
            }
        }
    }

    /// GDI and USER objects and the pagefile-backed memory of this process.
    fn resources() -> (u32, u32, usize) {
        use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        use windows::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS};
        unsafe {
            let p = GetCurrentProcess();
            let mut pmc = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
            let _ = GetProcessMemoryInfo(p, &mut pmc, pmc.cb);
            (GetGuiResources(p, GR_GDIOBJECTS), GetGuiResources(p, GR_USEROBJECTS), pmc.PagefileUsage)
        }
    }

    /// Every page, for this PC and a remote machine, light and dark, at three sizes and two
    /// scales, with the mouse over different places, drawn again and again: how long a frame
    /// takes, and whether GDI objects or memory grow. Run with --release --nocapture.
    #[test]
    #[ignore]
    fn settings_soak() {
        i18n::set_language("ru");
        let mut cfg = config();
        cfg.remotes.insert("node2".into(), config::RemoteCfg { name: "node2".into(), enabled: true, preset: "Servers".into(), ..Default::default() });
        cfg.remotes.get_mut("rpi5").unwrap().preset = "Servers".into();
        cfg.widgets.extend(["rpi5/mem".to_string(), "node2/cpu_bars".to_string()]);
        let sample = preview::sample();
        let mut pages: Vec<Page> = PAGES.to_vec();
        pages.push(Page::Copy);
        let sizes = [(1240.0, 860.0), (900.0, 640.0), (1700.0, 1100.0)];
        let mut win = SettingsWindow::new(HINSTANCE::default());
        win.machine = Some("rpi5".into());
        let mut stats: HashMap<String, (f64, f64, u32)> = HashMap::new();
        let mut pass = |win: &mut SettingsWindow, record: bool, round: u32| {
            for light in [true, false] {
                for target in [None, Some("rpi5")] {
                    for page in &pages {
                        win.set_target(target.map(Into::into));
                        win.copy = CopyState { mods: vec![Kind::Cpu], to: vec![Some("node2".into())], link: true, name: "Servers".into(), back: Some(Page::Module(Kind::Cpu)) };
                        win.go(*page);
                        for (si, (w, h)) in sizes.iter().enumerate() {
                            let scale = if (si as u32 + round) % 2 == 0 { 1.0 } else { 1.5 };
                            win.mouse = Some((((round * 97 + si as u32 * 331) % 1200) as i32, ((round * 53 + si as u32 * 211) % 800) as i32));
                            let t0 = std::time::Instant::now();
                            draw(win, &cfg, &sample, light, scale, *w, *h);
                            let ms = t0.elapsed().as_secs_f64() * 1000.0;
                            if record {
                                let e = stats.entry(format!("{page:?} {}", if target.is_some() { "remote" } else { "local" })).or_insert((0.0, 0.0, 0));
                                e.0 += ms;
                                e.1 = e.1.max(ms);
                                e.2 += 1;
                            }
                        }
                    }
                }
            }
        };
        pass(&mut win, false, 0);
        let start = resources();
        let rounds = std::env::var("SOAK_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(20u32);
        let mut trace = Vec::new();
        for r in 1..=rounds {
            pass(&mut win, true, r);
            trace.push(resources());
        }
        let end = resources();
        let mut rows: Vec<_> = stats.into_iter().collect();
        rows.sort_by(|a, b| (b.1 .0 / b.1 .2 as f64).total_cmp(&(a.1 .0 / a.1 .2 as f64)));
        println!("{:<28} {:>8} {:>8} {:>6}", "page", "avg ms", "max ms", "n");
        for (k, (sum, max, n)) in &rows {
            println!("{k:<28} {:>8.1} {:>8.1} {n:>6}", sum / *n as f64, max);
        }
        println!("GDI {} -> {}, USER {} -> {}, pagefile {:.1} MB -> {:.1} MB", start.0, end.0, start.1, end.1, start.2 as f64 / 1048576.0, end.2 as f64 / 1048576.0);
        println!("per round (GDI, USER, MB): {:?}", trace.iter().map(|t| (t.0, t.1, (t.2 as f64 / 1048576.0 * 10.0).round() / 10.0)).collect::<Vec<_>>());
        assert!(end.0 <= start.0 + 8, "GDI objects grew: {} -> {}", start.0, end.0);
        assert!(end.1 <= start.1 + 4, "USER objects grew: {} -> {}", start.1, end.1);
    }

    /// The pages of remote machines: one unfolded in a preset, its CPU page, the copy page.
    #[test]
    #[ignore]
    fn remote_settings_previews() {
        let dir = std::path::Path::new("target/previews");
        let _ = std::fs::create_dir_all(dir);
        i18n::set_language(&std::env::var("PREVIEW_LANG").unwrap_or("ru".into()));
        let mut cfg = config();
        cfg.remotes.insert("node2".into(), config::RemoteCfg { name: "node2".into(), enabled: true, ..Default::default() });
        for k in ["rpi5", "node2"] {
            cfg.remotes.get_mut(k).unwrap().preset = "Servers".into();
        }
        cfg.widgets.push("rpi5/mem".into());
        let sample = preview::sample();
        let shots: [(&str, Page, Option<&str>); 3] = [("remotes", Page::Remotes, None), ("target_cpu", Page::Module(Kind::Cpu), Some("rpi5")), ("copy", Page::Copy, Some("rpi5"))];
        for (name, page, target) in shots {
            let mut win = SettingsWindow::new(HINSTANCE::default());
            win.machine = Some("rpi5".into());
            win.target = target.map(Into::into);
            if page == Page::Copy {
                win.copy = CopyState { mods: vec![Kind::Cpu, Kind::Mem], to: vec![Some("node2".into())], link: true, name: "Servers".into(), back: Some(Page::Module(Kind::Cpu)) };
            }
            win.go(page);
            draw(&mut win, &cfg, &sample, true, 1.0, 1240.0, 860.0);
            let h = win.page_h.max(win.side_h) as f32;
            draw(&mut win, &cfg, &sample, true, 1.0, 1240.0, h.max(860.0));
            win.canvas.save_bmp(&dir.join(format!("remote_{name}.bmp")), WHITE).unwrap();
        }
    }
}

/// Tick or untick `x` in a list.
fn flip<T: PartialEq>(list: &mut Vec<T>, x: T) {
    match list.iter().position(|v| *v == x) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(x),
    }
}

/// The module ids of a machine's agent, or all of them for this PC.
fn machine_feeds(app: &App, machine: Option<&str>, kind: Kind) -> bool {
    match machine {
        None => widgets::MODULES.iter().position(|k| *k == kind).map_or(true, |i| match kind {
            Kind::Gpu => app.metrics.gpu_available,
            Kind::Npu => app.metrics.npu_available,
            Kind::Battery => app.metrics.battery_available,
            _ => i < widgets::MODULE_COUNT,
        }),
        Some(k) => app.remote_entries().iter().find(|e| e.key.as_deref() == Some(k)).map_or(true, |e| feeds(&e.has, kind)),
    }
}

impl App {
    /// Whether the machine the module pages set up can show `kind`.
    fn settings_feeds(&self, kind: Kind) -> bool {
        machine_feeds(self, self.settings.target.as_deref(), kind)
    }

    /// A preset name not in use yet.
    fn next_preset_name(&self) -> String {
        let used = self.cfg.presets();
        (1..).map(|n| tf("settings.preset_default", &[("n", &n.to_string())])).find(|n| !used.contains(n)).unwrap_or_default()
    }

    /// Open the copy page for the target machine: its module on screen ticked, the machines of
    /// its preset as the destination.
    fn copy_open(&mut self) {
        let from = self.settings.target.clone();
        let mods = match self.settings.page {
            Page::Module(k) => vec![k],
            _ => vec![Kind::Cpu, Kind::Mem],
        };
        let preset = from.as_ref().and_then(|k| self.cfg.remotes.get(k)).map(|r| r.preset.clone()).unwrap_or_default();
        let to = from.as_deref().map(|k| self.cfg.preset_mates(k).into_iter().map(Some).collect()).unwrap_or_default();
        let name = if preset.is_empty() { self.next_preset_name() } else { preset.clone() };
        self.settings.copy = CopyState { mods, to, link: !preset.is_empty(), name, back: Some(self.settings.page) };
        self.settings.go(Page::Copy);
    }

    /// Copy the ticked modules of the target to the ticked machines; link the remote ones by a
    /// preset when asked.
    fn copy_run(&mut self) {
        let from = self.settings.target.clone();
        let c = self.settings.copy.clone();
        for kind in &c.mods {
            let Some(m) = self.cfg.module_settings(from.as_deref(), *kind) else { continue };
            for to in &c.to {
                if *to == from {
                    continue;
                }
                let f = machine_feeds(self, to.as_deref(), *kind);
                self.cfg.set_module_settings(to.as_deref(), &m, f);
            }
        }
        // copied once into a machine of a preset: the rest of that preset follows it
        if !c.link {
            for to in c.to.iter().flatten() {
                self.sync_preset(to);
            }
        }
        if c.link && !c.name.is_empty() {
            let members: Vec<String> = c.to.iter().chain(std::iter::once(&from)).flatten().cloned().collect();
            for k in members {
                if let Some(rc) = self.cfg.remotes.get_mut(&k) {
                    rc.preset = c.name.clone();
                }
            }
        }
        // the whole preset now matches the machine it was made from (from this PC: the first
        // remote machine, which has just got this PC's settings)
        let model = if c.link { from.clone().or_else(|| c.to.iter().flatten().next().cloned()) } else { None };
        if let Some(k) = model {
            self.sync_preset(&k);
        }
        for to in c.to.iter().flatten() {
            if let Some(on) = self.cfg.remotes.get(to).map(|r| r.group_pe) {
                self.remotes.set_group_pe(to, on);
            }
        }
        self.settings_commit();
        self.settings.go(c.back.unwrap_or(Page::General));
    }

    /// A remote machine follows the preset `name` ("" = settings of its own): it takes the
    /// settings the machines of the preset have.
    fn join_preset(&mut self, key: &str, name: &str) {
        let Some(old) = self.cfg.remotes.get(key).map(|r| r.preset.clone()) else { return };
        if old == name {
            return;
        }
        let model = self.cfg.remotes.iter().find(|(k, r)| k.as_str() != key && !name.is_empty() && r.preset == name).map(|(k, _)| k.clone());
        if let Some(rc) = self.cfg.remotes.get_mut(key) {
            rc.preset = name.to_string();
        }
        if let Some(m) = model {
            self.sync_preset(&m);
        }
        self.settings_commit();
    }

    /// After the settings window changed the configuration: save it and show the result.
    fn settings_commit(&mut self) {
        let keys = remote_keys(&self.cfg);
        widgets::normalize(&mut self.cfg.widgets, &keys);
        self.cfg.save();
        self.widgets = widgets::build(&self.cfg.widgets);
        self.apply_prefs();
        self.popup.relayout();
        self.render_popup(false);
        self.tick();
    }
}
