//! About window: a small centred layered window with the logo, name, version, copyright and links.

use crate::canvas::{Canvas, Color, FW_NORMAL, FW_SEMIBOLD, FontSpec};
use crate::util::{pcwstr, wide};
use crate::widgets::Theme;
use windows::Win32::Foundation::{HINSTANCE, HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

pub const NAME: &str = "winstats";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const AUTHOR: &str = "Oleksandr Zhabotynskyi";
pub const REPO_URL: &str = "https://github.com/mgvs/winstats";
pub const LICENSE_URL: &str = "https://github.com/mgvs/winstats/blob/main/LICENSE";

const W_DIP: f32 = 340.0;
const H_DIP: f32 = 312.0;

const CHECK: &str = "check";

pub struct About {
    pub hwnd: HWND,
    canvas: Canvas,
    pub visible: bool,
    /// clickable areas in window coords: (rect, url); an empty url is the close button, `CHECK`
    /// the button that looks for updates
    links: Vec<(RECT, &'static str)>,
}

impl About {
    pub fn new(hinstance: HINSTANCE, class: &str) -> Option<Self> {
        let cls = wide(class);
        let title = wide("About winstats");
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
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
            .ok()?
        };
        Some(Self { hwnd, canvas: Canvas::new(), visible: false, links: Vec::new() })
    }

    pub fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }

    /// True when (x, y) in window coords is over a link (not the close button).
    pub fn is_link_at(&self, x: i32, y: i32) -> bool {
        self.links.iter().any(|(r, u)| !u.is_empty() && *u != CHECK && x >= r.left && x < r.right && y >= r.top && y < r.bottom)
    }

    /// Click at window coords: open a link or close. True when updates are to be checked.
    pub fn click(&mut self, x: i32, y: i32) -> bool {
        let hit = self.links.iter().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, u)| *u);
        match hit {
            Some("") => self.hide(),
            Some(CHECK) => {
                self.hide();
                return true;
            }
            Some(url) => {
                let verb = wide("open");
                let u = wide(url);
                unsafe {
                    ShellExecuteW(None, pcwstr(&verb), pcwstr(&u), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
            None => {}
        }
        false
    }

    /// Draw the window; returns its size.
    fn draw(&mut self, t: &Theme, light: bool) -> (i32, i32) {
        let w = t.s(W_DIP);
        let h = t.s(H_DIP);
        self.canvas.resize(w, h);
        self.canvas.clear();
        self.links.clear();

        let bg = if light { Color::rgba(0xF6, 0xF8, 0xFB, 252) } else { Color::rgba(0x2A, 0x2C, 0x30, 252) };
        let r = t.s(8.0) as f32;
        self.canvas.fill_round_rect(0, 0, w, h, r, bg);
        self.canvas.stroke_round_rect_r(0, 0, w, h, r, t.dim.alpha(0.35));

        // title and close button
        let cf = FontSpec { px: t.s(12.0), weight: FW_NORMAL };
        let bar = t.s(34.0);
        let th = self.canvas.measure_text("Ag", cf).1;
        self.canvas.draw_text(&crate::i18n::t("menu.about"), t.s(16.0), (bar - th) / 2, cf, t.text);
        let side = t.s(14.0);
        crate::icons::Icon::Close.draw(&mut self.canvas, w - t.s(16.0) - side, (bar - side) / 2, side, t.text);
        self.links.push((RECT { left: w - t.s(46.0), top: 0, right: w, bottom: bar }, ""));

        // logo: rounded square in the brand blue (an accent can be white) with white core bars
        let logo = t.s(64.0);
        let lx = (w - logo) / 2;
        let ly = t.s(44.0);
        self.canvas.fill_round_rect(lx, ly, logo, logo, t.s(14.0) as f32, crate::widgets::BLUE);
        // centred group of bars with chart-like, uneven levels
        let bars = [0.45f32, 0.8, 0.35, 0.95, 0.6, 0.25, 0.7];
        let pad = t.s(12.0);
        let gap = t.s(2.0);
        let n = bars.len() as i32;
        let bw = (logo - pad * 2 - gap * (n - 1)) / n;
        let total = bw * n + gap * (n - 1);
        let x0 = lx + (logo - total) / 2;
        let max_h = (logo - pad * 2) as f32;
        for (i, v) in bars.iter().enumerate() {
            let bx = x0 + i as i32 * (bw + gap);
            self.canvas.fill_rect(bx, ly + pad, bw, max_h as i32, Color::rgba(255, 255, 255, 70));
            self.canvas.fill_bar(bx, ly + logo - pad, bw, v * max_h, Color::rgb(255, 255, 255));
        }

        let mut y = ly + logo + t.s(14.0);
        let centred = |c: &mut Canvas, text: &str, f: FontSpec, col: Color, y: &mut i32| -> RECT {
            let (tw, th) = c.measure_text(text, f);
            let x = (w - tw) / 2;
            c.draw_text(text, x, *y, f, col);
            let rc = RECT { left: x, top: *y, right: x + tw, bottom: *y + th };
            *y += th;
            rc
        };

        let small = FontSpec { px: t.s(12.0), weight: FW_NORMAL };
        let body = FontSpec { px: t.s(14.0), weight: FW_NORMAL };
        centred(&mut self.canvas, NAME, FontSpec { px: t.s(20.0), weight: FW_SEMIBOLD }, t.text, &mut y);
        y += t.s(4.0);
        centred(&mut self.canvas, &crate::i18n::tf("about.version", &[("v", VERSION)]), body, t.text, &mut y);
        y += t.s(6.0);
        let rc = centred(&mut self.canvas, &format!("\u{00A9} {AUTHOR} {} \u{00B7} {}", year(), crate::i18n::t("about.license")), small, t.dim, &mut y);
        self.links.push((pad_rect(rc, t.s(3.0)), LICENSE_URL));
        y += t.s(8.0);
        let rc = centred(&mut self.canvas, "github.com/mgvs/winstats", body, t.accent, &mut y);
        self.links.push((pad_rect(rc, t.s(4.0)), REPO_URL));

        // the button along the bottom
        let (pad, bh) = (t.s(24.0), t.s(32.0));
        let by = h - pad - bh;
        let br = t.s(4.0) as f32;
        self.canvas.fill_round_rect(pad, by, w - pad * 2, bh, br, if light { Color::rgb(0xFF, 0xFF, 0xFF) } else { Color::rgba(255, 255, 255, 20) });
        self.canvas.stroke_round_rect_r(pad, by, w - pad * 2, bh, br, t.text.alpha(0.15));
        let label = crate::i18n::t("menu.check_updates");
        let mut ty = by + (bh - self.canvas.measure_text(&label, body).1) / 2;
        centred(&mut self.canvas, &label, body, t.text, &mut ty);
        self.links.push((RECT { left: pad, top: by, right: w - pad, bottom: by + bh }, CHECK));
        (w, h)
    }

    pub fn show(&mut self, t: &Theme, light: bool) {
        let (w, h) = self.draw(t, light);
        // in the corner by the taskbar of the primary monitor, where the popups open: the work
        // area leaves the taskbar out, so its edge that differs from the monitor's is the taskbar
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mon, work) = unsafe {
            let hm = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTOPRIMARY);
            let _ = GetMonitorInfoW(hm, &mut mi);
            (mi.rcMonitor, mi.rcWork)
        };
        let margin = t.s(8.0);
        let x = if work.left > mon.left { work.left + margin } else { work.right - w - margin };
        let yy = if work.top > mon.top { work.top + margin } else { work.bottom - h - margin };
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, yy, w, h, SWP_SHOWWINDOW);
            if let Err(e) = self.canvas.present_at(self.hwnd, x, yy) {
                crate::log!("about UpdateLayeredWindow failed: {e}");
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.visible = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window as pictures, for a look by eye.
    #[test]
    #[ignore]
    fn about_previews() {
        let _ = std::fs::create_dir_all("target/previews");
        crate::i18n::set_language("ru");
        for light in [true, false] {
            let mut a = About { hwnd: HWND::default(), canvas: Canvas::new(), visible: false, links: Vec::new() };
            a.draw(&crate::popup::preview::test_theme(light, 1.0), light);
            assert_eq!(a.links.len(), 4);
            a.canvas.save_bmp(std::path::Path::new(&format!("target/previews/about_{}.bmp", if light { "light" } else { "dark" })), Color::rgb(0x80, 0x90, 0xA0)).unwrap();
        }
    }
}

fn pad_rect(r: RECT, p: i32) -> RECT {
    RECT { left: r.left - p, top: r.top - p, right: r.right + p, bottom: r.bottom + p }
}

fn year() -> u16 {
    unsafe { GetLocalTime().wYear }
}
