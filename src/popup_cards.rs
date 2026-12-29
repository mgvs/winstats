//! Shared popup components in the battery popup's card language.

use super::{Action, Hit, Ui};
use crate::canvas::{Canvas, Color, FW_NORMAL};
use crate::widgets::Theme;

/// A strip of buttons, the chosen one raised: (label, chosen, action, tooltip). A button without
/// an action shows a state that cannot be chosen here.
pub(super) fn segmented(ui: &mut Ui, items: &[(String, bool, Option<Action>, String)]) {
    let f = ui.font(12.0, FW_NORMAL);
    let edge = ui.t.s(2.0);
    let h = ui.t.s(26.0);
    let texts: Vec<i32> = items.iter().map(|i| ui.c.measure_text(&i.0, f).0).collect();
    let n = items.len().max(1) as i32;
    // roomy, but never wider than the column
    let free = ui.w - edge * (n + 1) - texts.iter().sum::<i32>();
    let pad = (free / (2 * n)).clamp(ui.t.s(3.0), ui.t.s(12.0));
    let total = texts.iter().sum::<i32>() + pad * 2 * n + edge * (n + 1);
    let (top, r) = (ui.y, ui.t.s(3.0) as f32);
    ui.c.fill_round_rect(ui.x0, top, total, h, ui.t.s(4.0) as f32, ui.t.text.alpha(0.07));
    let mut x = ui.x0 + edge;
    for ((label, on, action, tip), tw) in items.iter().zip(texts) {
        let w = tw + pad * 2;
        if *on {
            ui.c.fill_round_rect(x, top + edge, w, h - edge * 2, r, if ui.t.light { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 38) });
            ui.c.stroke_round_rect_r(x, top + edge, w, h - edge * 2, r, ui.t.text.alpha(0.13));
        } else if action.is_some() && ui.over(x, top, w, h) {
            ui.c.fill_round_rect(x, top + edge, w, h - edge * 2, r, ui.t.text.alpha(0.05));
        }
        let th = ui.c.measure_text(label, f).1;
        ui.c.draw_text(label, x + pad, top + (h - th) / 2, f, if *on { ui.t.text } else { ui.t.dim });
        if let Some(a) = action {
            ui.hits.push(Hit { x, y: top, w, h, action: a.clone() });
        }
        if !tip.is_empty() {
            ui.tips.push(super::Tip { ax: None, x, y: top, w, h, font: f, text: tip.clone() });
        }
        x += w + edge;
    }
    ui.y = top + h + ui.t.s(8.0);
}

/// Black or white, whichever reads on `c`.
pub fn on_color(c: Color) -> Color {
    let lum = (0.2126 * c.r as f32 + 0.7152 * c.g as f32 + 0.0722 * c.b as f32) / 255.0;
    if lum > 0.55 { Color::rgb(0, 0, 0) } else { Color::rgb(255, 255, 255) }
}

/// A Windows 11 toggle switch, 40 x 20.
pub fn switch(c: &mut Canvas, t: &Theme, x: i32, y: i32, on: bool, hover: bool) {
    let (w, h) = (t.s(40.0), t.s(20.0));
    let r = h as f32 / 2.0;
    let knob = t.s(if hover { 7.0 } else { 6.0 }) as f32;
    let cy = y as f32 + r;
    if on {
        c.fill_round_rect(x, y, w, h, r, if hover { t.accent.alpha(0.9) } else { t.accent });
        c.fill_circle((x + w) as f32 - r, cy, knob, on_color(t.accent));
    } else {
        c.fill_round_rect(x, y, w, h, r, t.text.alpha(if hover { 0.06 } else { 0.02 }));
        c.stroke_round_rect_r(x, y, w, h, r, t.text.alpha(0.55));
        c.fill_circle(x as f32 + r, cy, knob, t.text.alpha(0.6));
    }
}

#[cfg(test)]
mod style_tests {
    /// `cargo test style_previews -- --ignored`: the battery and CPU popups in every style,
    /// composited over a light-grey acrylic like the one the system material shows over a
    /// bright wallpaper, to target/previews/style_*.bmp.
    #[test]
    #[ignore]
    fn style_previews() {
        use super::super::{battery_view, draw_cpu, Ui};
        use crate::canvas::{Canvas, Color};
        use crate::metrics::power::{Cell, MeterChannel, MeterRole, Telemetry};
        use crate::style::{Style, STYLES};
        use crate::widgets::{ColorMode, Theme};
        use std::sync::Arc;
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("previews");
        std::fs::create_dir_all(&out).unwrap();
        crate::i18n::set_language("de");
        let mut m = crate::metrics::Metrics::new("C:", 8, &[], &[]);
        m.begin_details();
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(1100));
            m.update(true);
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        m.data.power_tel = Some(Arc::new(Telemetry {
            at_unix: now,
            level: Some(0.92),
            on_ac: Some(true),
            cells: vec![Cell { name: "Battery".into(), manufacturer: "Example".into(), chemistry: "LIon".into(), capacity_mwh: Some(66_300), full_mwh: Some(71_916), design_mwh: Some(75_076), voltage_mv: Some(17_580), rate_mw: Some(16_640), cycles: Some(16), charging: true, ..Default::default() }],
            meters: vec![MeterChannel { name: "RAPL_Package0_PKG".into(), watts: 14.73, role: MeterRole::CpuPackage }],
            estimate: Some((19.4, Some(1.1))),
            ..Default::default()
        }));
        m.data.battery = Some(crate::metrics::battery::Battery { level: 0.92, charging: true, on_ac: true, remaining_secs: None });
        let mut sheet: Vec<Canvas> = Vec::new();
        for (value, _) in STYLES {
            let style = Style::from_config(value);
            for light in [false, true] {
                if light && style != Style::Windows {
                    continue;
                }
                let (text, dim) = if light { (Color::rgb(0x1B, 0x1B, 0x1B), Color::rgba(0x1B, 0x1B, 0x1B, style.dim_alpha(true))) } else { (Color::rgb(255, 255, 255), Color::rgba(255, 255, 255, style.dim_alpha(false))) };
                let mut modes = [ColorMode::Accent; crate::widgets::MODULE_COUNT];
                if style.mono() {
                    modes = [ColorMode::Mono; crate::widgets::MODULE_COUNT];
                } else if let Some(c) = style.module_colors(light) {
                    for i in 0..crate::widgets::MODULE_COUNT {
                        modes[i] = ColorMode::Fixed(c[i]);
                    }
                }
                let accent = if style.system_accent() { crate::util::system_accent_for(light).unwrap() } else { crate::widgets::named_color("blue").unwrap() };
                let theme = Theme {
                    text, dim, accent, outline: None, light, scale: 1.25, inner_h: 20, labels: true, font_scale: 1.0, split_pe: true, chart_w: 34.0, bar_w: 3.0,
                    modes, label: None, net_rx: true, net_tx: true, net_bits: false, net_upload_first: false, temp_f: false, animate: true, battery_hours: 6, style, battery_view: Default::default(),
                };
                for kind in 0..2 {
                    let w = theme.s(if kind == 0 { 400.0 } else { 360.0 } - 32.0);
                    let mut c = Canvas::new();
                    c.resize(w, theme.s(1000.0));
                    c.clear();
                    let mut icons = crate::procicon::IconCache::default();
                    let (mut locks, mut frozen) = (Vec::new(), None);
                    let expanded = std::collections::HashSet::new();
                    let mut ui = Ui::new(&mut c, &theme, w, &mut icons, &mut locks, &mut frozen, &expanded, Box::leak(Box::default()), &[], Box::leak(Box::default()));
                    ui.gear = true;
                    if kind == 0 {
                        battery_view::draw(&mut ui, &m.data);
                    } else {
                        draw_cpu(&mut ui, &m.data);
                    }
                    let used = ui.y.min(theme.s(560.0));
                    let pad = theme.s(14.0);
                    let mut card = Canvas::new();
                    card.resize(w + pad * 2, used + pad * 2);
                    card.clear();
                    // the system material as in the screenshot, then the style's tint
                    let acrylic = if light { Color::rgb(0xE4, 0xE0, 0xDE) } else { Color::rgb(0x58, 0x56, 0x56) };
                    card.fill_rect(0, 0, w + pad * 2, used + pad * 2, acrylic);
                    if let Some((tint, a)) = style.popup_fill(light) {
                        card.fill_rect(0, 0, w + pad * 2, used + pad * 2, tint.alpha(a));
                    }
                    card.blit_rect(&c, 0, 0, w, used, pad, pad);
                    sheet.push(card);
                }
            }
        }
        // side by side: battery and CPU per style
        let gap = 16;
        let width: i32 = sheet.iter().map(|c| c.w + gap).sum();
        let height = sheet.iter().map(|c| c.h).max().unwrap();
        let mut all = Canvas::new();
        all.resize(width, height);
        all.clear();
        let mut x = 0;
        for c in &sheet {
            all.blit_rect(c, 0, 0, c.w, c.h, x, 0);
            x += c.w + gap;
        }
        all.save_bmp(&out.join("style_sheet.bmp"), Color::rgb(0x6B, 0x14, 0x10)).unwrap();
        crate::i18n::set_language("en");
    }

    /// `cargo test npu_preview -- --ignored`: the NPU popup and widgets with a made-up load, to
    /// target/previews/npu.bmp.
    #[test]
    #[ignore]
    fn npu_preview() {
        use super::super::{draw_npu, Ui};
        use crate::canvas::{Canvas, Color};
        use crate::metrics::npu::{AccelKind, Accelerator};
        use crate::metrics::processes::ProcInfo;
        use crate::widgets::{ColorMode, Theme};
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("previews");
        std::fs::create_dir_all(&out).unwrap();
        crate::i18n::set_language("ru");
        let mut d = crate::metrics::MetricsData::default();
        d.npu_available = true;
        d.top_n = 8;
        d.npus = vec![Accelerator { name: "Intel(R) AI Boost".into(), kind: AccelKind::Npu, vendor_id: 0x8086, device_id: 0xAD1D, luid: 1, driver: "32.0.100.5600".into(), dedicated: 0, shared: 50_641_629_184, load: Some(0.99), dedicated_used: Some(0), shared_used: Some(1_181_116_006) }];
        for i in 0..120 {
            let v = if i < 95 { 0.0 } else { 0.97 + (i % 3) as f32 * 0.01 };
            crate::metrics::push(&mut d.npu_history, v);
            crate::metrics::push(&mut d.npu_mem_history, if i < 95 { 0.0 } else { 0.023 });
        }
        d.npu = Some(0.99);
        d.top_npu = vec![ProcInfo { pid: 4242, name: "python.exe".into(), cpu: 0.0, mem: 0, io: 0.0, gpu: 0.99, vram: 1_181_000_000, system: false }];
        let mut sheet: Vec<Canvas> = Vec::new();
        for light in [false, true] {
            let (text, dim) = if light { (Color::rgb(0x1B, 0x1B, 0x1B), Color::rgba(0x1B, 0x1B, 0x1B, 165)) } else { (Color::rgb(255, 255, 255), Color::rgba(255, 255, 255, 197)) };
            let theme = Theme {
                text, dim, accent: crate::widgets::named_color("blue").unwrap(), outline: None, light, scale: 1.25, inner_h: 30, labels: true, font_scale: 1.0, split_pe: true, chart_w: 48.0, bar_w: 3.0,
                modes: [ColorMode::Accent; crate::widgets::MODULE_COUNT], label: None, net_rx: true, net_tx: true, net_bits: false, net_upload_first: false, temp_f: false, animate: false, battery_hours: 6, style: crate::style::Style::Windows, battery_view: Default::default(),
            };
            let w = theme.s(400.0 - 28.0);
            let mut c = Canvas::new();
            c.resize(w, theme.s(700.0));
            c.clear();
            let mut icons = crate::procicon::IconCache::default();
            let (mut locks, mut frozen) = (Vec::new(), None);
            let mut expanded = std::collections::HashSet::new();
            expanded.insert("more:npu".to_string());
            let mut ui = Ui::new(&mut c, &theme, w, &mut icons, &mut locks, &mut frozen, &expanded, Box::leak(Box::default()), &[], Box::leak(Box::default()));
                    ui.gear = true;
            draw_npu(&mut ui, &d);
            let used = ui.y;
            // the strip's NPU widgets under the popup
            let strip_h = theme.s(48.0);
            let pad = theme.s(14.0);
            let mut card = Canvas::new();
            card.resize(w + pad * 2, used + strip_h + pad * 3);
            card.clear();
            let bg = if light { Color::rgb(0xEE, 0xEE, 0xEE) } else { Color::rgb(0x1C, 0x1C, 0x1C) };
            card.fill_rect(0, 0, w + pad * 2, used + strip_h + pad * 3, bg);
            card.blit_rect(&c, 0, 0, w, used, pad, pad);
            let mut x = pad;
            let y = used + pad * 2 + (strip_h - theme.inner_h) / 2;
            for wd in crate::widgets::build(&["npu".into(), "npu_line".into()]) {
                wd.draw(&mut card, x, y, &theme, &d);
                x += wd.width(&mut card, &theme, &d) + theme.s(8.0);
            }
            sheet.push(card);
        }
        let gap = 16;
        let width: i32 = sheet.iter().map(|c| c.w + gap).sum();
        let height = sheet.iter().map(|c| c.h).max().unwrap();
        let mut all = Canvas::new();
        all.resize(width, height);
        all.clear();
        let mut x = 0;
        for c in &sheet {
            all.blit_rect(c, 0, 0, c.w, c.h, x, 0);
            x += c.w + gap;
        }
        all.save_bmp(&out.join("npu.bmp"), Color::rgb(0x80, 0x80, 0x80)).unwrap();
        crate::i18n::set_language("en");
    }

    /// `cargo test gpu_preview -- --ignored`: the GPU popup with a made-up load, its fold closed
    /// and open, to target/previews/gpu.bmp.
    #[test]
    #[ignore]
    fn gpu_preview() {
        use super::super::{draw_gpu, Ui};
        use crate::canvas::{Canvas, Color};
        use crate::metrics::gpu::{AdapterInfo, Engine};
        use crate::widgets::{ColorMode, Theme};
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("previews");
        std::fs::create_dir_all(&out).unwrap();
        crate::i18n::set_language("ru");
        let mut d = crate::metrics::MetricsData::default();
        d.gpu_available = true;
        d.top_n = 5;
        let card = AdapterInfo { name: "NVIDIA GeForce RTX 4070".into(), vendor_id: 0x10DE, device_id: 0x2786, dedicated: 12 << 30, driver: "32.0.15.6094".into(), luid: 1, enabled: true, load: Some(0.62), perf: Default::default(), dedicated_used: Some(5 << 30), shared_used: Some(300 << 20), d_state: Some(0) };
        d.gpu_primary = Some(card.clone());
        d.gpu_adapters = vec![card];
        for i in 0..120 {
            crate::metrics::push(&mut d.gpu_history, 0.55 + (i % 7) as f32 * 0.01);
            crate::metrics::push(&mut d.vram_history, 0.42);
        }
        d.gpu = Some(0.62);
        d.gpu_engines = vec![(Engine::Graphics, 0.62), (Engine::Compute, 0.08), (Engine::Copy, 0.03), (Engine::Decode, 0.21), (Engine::Encode, 0.34), (Engine::Other, 0.0)];
        d.gpu_perf = crate::metrics::gpuperf::Perf { temp: Some(61.0), core_mhz: Some(2475), mem_mhz: Some(10501), power_w: Some(142.0), power_limit_w: Some(200.0), fan_pct: Some(38), fans: crate::metrics::gpuperf::Fans::new([1480, 1510]), mem_temp: Some(72.0), ..Default::default() };
        let mut sheet: Vec<Canvas> = Vec::new();
        for light in [false, true] {
            let (text, dim) = if light { (Color::rgb(0x1B, 0x1B, 0x1B), Color::rgba(0x1B, 0x1B, 0x1B, 165)) } else { (Color::rgb(255, 255, 255), Color::rgba(255, 255, 255, 197)) };
            let theme = Theme {
                text, dim, accent: crate::widgets::named_color("blue").unwrap(), outline: None, light, scale: 1.25, inner_h: 30, labels: true, font_scale: 1.0, split_pe: true, chart_w: 48.0, bar_w: 3.0,
                modes: [ColorMode::Accent; crate::widgets::MODULE_COUNT], label: None, net_rx: true, net_tx: true, net_bits: false, net_upload_first: false, temp_f: false, animate: false, battery_hours: 6, style: crate::style::Style::Windows, battery_view: Default::default(),
            };
            let w = theme.s(400.0 - 28.0);
            let mut c = Canvas::new();
            c.resize(w, theme.s(900.0));
            c.clear();
            let mut icons = crate::procicon::IconCache::default();
            let (mut locks, mut frozen) = (Vec::new(), None);
            let mut expanded = std::collections::HashSet::new();
            if light {
                expanded.insert("more:gpu".to_string());
            }
            let mut ui = Ui::new(&mut c, &theme, w, &mut icons, &mut locks, &mut frozen, &expanded, Box::leak(Box::default()), &[], Box::leak(Box::default()));
                    ui.gear = true;
            draw_gpu(&mut ui, &d);
            let used = ui.y;
            let pad = theme.s(14.0);
            let mut card = Canvas::new();
            card.resize(w + pad * 2, used + pad * 2);
            card.clear();
            let bg = if light { Color::rgb(0xEE, 0xEE, 0xEE) } else { Color::rgb(0x1C, 0x1C, 0x1C) };
            card.fill_rect(0, 0, w + pad * 2, used + pad * 2, bg);
            card.blit_rect(&c, 0, 0, w, used, pad, pad);
            sheet.push(card);
        }
        let gap = 16;
        let width: i32 = sheet.iter().map(|c| c.w + gap).sum();
        let height = sheet.iter().map(|c| c.h).max().unwrap();
        let mut all = Canvas::new();
        all.resize(width, height);
        all.clear();
        let mut x = 0;
        for c in &sheet {
            all.blit_rect(c, 0, 0, c.w, c.h, x, 0);
            x += c.w + gap;
        }
        all.save_bmp(&out.join("gpu.bmp"), Color::rgb(0x80, 0x80, 0x80)).unwrap();
        crate::i18n::set_language("en");
    }
}
