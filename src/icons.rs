//! Small line icons (settings window, menus), drawn from strokes on a 16 x 16 grid: they look
//! the same on every Windows, with or without the Segoe icon fonts.

use crate::canvas::{Canvas, Color};
use crate::widgets::Kind;

/// One stroke of an icon.
enum S {
    /// a line through these points
    P(&'static [(f32, f32)]),
    /// a circle: centre, radius
    C(f32, f32, f32),
    /// an arc: centre, radius, from and to in turns, clockwise from the top
    A(f32, f32, f32, f32, f32),
    /// a rounded rectangle: x, y, w, h, corner radius
    R(f32, f32, f32, f32, f32),
}
use S::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Cpu,
    Gpu,
    Npu,
    Mem,
    Disk,
    Net,
    Battery,
    Gear,
    Remote,
    Look,
    Pulse,
    Info,
    Power,
    Home,
    Strip,
    Down,
    Close,
    Check,
}

/// Width of the strokes on the 16 grid.
const STROKE: f32 = 1.15;

impl Icon {
    pub fn of(kind: Kind) -> Icon {
        match kind {
            Kind::Cpu => Icon::Cpu,
            Kind::Gpu => Icon::Gpu,
            Kind::Npu => Icon::Npu,
            Kind::Mem => Icon::Mem,
            Kind::Disk => Icon::Disk,
            Kind::Net => Icon::Net,
            Kind::Battery => Icon::Battery,
        }
    }

    fn strokes(self) -> &'static [S] {
        match self {
            Icon::Cpu => &[R(4.0, 4.0, 8.0, 8.0, 1.0), P(&[(6.0, 1.5), (6.0, 3.5)]), P(&[(10.0, 1.5), (10.0, 3.5)]), P(&[(6.0, 12.5), (6.0, 14.5)]), P(&[(10.0, 12.5), (10.0, 14.5)]), P(&[(1.5, 6.0), (3.5, 6.0)]), P(&[(1.5, 10.0), (3.5, 10.0)]), P(&[(12.5, 6.0), (14.5, 6.0)]), P(&[(12.5, 10.0), (14.5, 10.0)])],
            Icon::Gpu => &[R(1.5, 4.0, 13.0, 7.5, 1.5), C(9.8, 7.75, 2.0), P(&[(4.0, 7.0), (6.0, 7.0)]), P(&[(4.0, 9.0), (6.0, 9.0)]), P(&[(4.0, 11.5), (4.0, 13.5)])],
            Icon::Npu => &[R(3.0, 3.0, 10.0, 10.0, 2.0), P(&[(6.0, 10.0), (6.0, 6.0), (10.0, 10.0), (10.0, 6.0)])],
            Icon::Mem => &[R(1.5, 4.5, 13.0, 6.0, 1.0), P(&[(4.5, 6.5), (4.5, 8.5)]), P(&[(8.0, 6.5), (8.0, 8.5)]), P(&[(11.5, 6.5), (11.5, 8.5)]), P(&[(3.5, 10.5), (3.5, 12.5)]), P(&[(6.5, 10.5), (6.5, 12.5)]), P(&[(9.5, 10.5), (9.5, 12.5)]), P(&[(12.5, 10.5), (12.5, 12.5)])],
            Icon::Disk => &[R(1.5, 4.0, 13.0, 8.0, 1.5), P(&[(1.5, 8.5), (14.5, 8.5)]), P(&[(11.5, 10.3), (12.0, 10.3)])],
            Icon::Net => &[C(8.0, 8.0, 6.0), P(&[(2.0, 8.0), (14.0, 8.0)]), P(&[(8.0, 2.0), (9.7, 3.8), (10.8, 5.8), (11.2, 8.0), (10.8, 10.2), (9.7, 12.2), (8.0, 14.0)]), P(&[(8.0, 2.0), (6.3, 3.8), (5.2, 5.8), (4.8, 8.0), (5.2, 10.2), (6.3, 12.2), (8.0, 14.0)])],
            Icon::Battery => &[R(1.5, 5.0, 11.5, 6.0, 1.5), P(&[(14.7, 7.0), (14.7, 9.0)]), P(&[(4.0, 7.2), (4.0, 8.8)]), P(&[(6.2, 7.2), (6.2, 8.8)])],
            Icon::Gear => &[C(8.0, 8.0, 2.0), P(&[(8.0, 1.8), (8.0, 3.8)]), P(&[(8.0, 12.2), (8.0, 14.2)]), P(&[(1.8, 8.0), (3.8, 8.0)]), P(&[(12.2, 8.0), (14.2, 8.0)]), P(&[(3.6, 3.6), (5.0, 5.0)]), P(&[(11.0, 11.0), (12.4, 12.4)]), P(&[(12.4, 3.6), (11.0, 5.0)]), P(&[(5.0, 11.0), (3.6, 12.4)])],
            Icon::Remote => &[R(1.5, 3.0, 13.0, 8.0, 1.0), P(&[(5.5, 13.5), (10.5, 13.5)]), P(&[(8.0, 11.0), (8.0, 13.5)])],
            Icon::Look => &[A(8.0, 8.0, 6.0, 0.47, 1.25), P(&[(9.1, 13.9), (9.4, 13.2), (9.1, 12.2), (9.3, 11.0), (10.4, 10.4), (12.0, 10.4), (13.4, 9.7), (14.0, 8.0)]), P(&[(5.0, 7.0), (5.1, 7.0)]), P(&[(7.5, 4.8), (7.6, 4.8)]), P(&[(10.5, 6.0), (10.6, 6.0)])],
            Icon::Pulse => &[P(&[(1.5, 9.0), (4.5, 9.0), (6.5, 4.0), (9.5, 12.0), (11.5, 9.0), (14.5, 9.0)])],
            Icon::Info => &[C(8.0, 8.0, 6.0), P(&[(8.0, 7.3), (8.0, 10.8)]), P(&[(8.0, 5.0), (8.1, 5.0)])],
            Icon::Power => &[P(&[(8.0, 1.8), (8.0, 7.3)]), A(8.0, 8.3, 5.5, 0.11, 0.89)],
            Icon::Home => &[P(&[(2.5, 7.5), (8.0, 2.5), (13.5, 7.5)]), P(&[(4.0, 6.5), (4.0, 13.0), (12.0, 13.0), (12.0, 6.5)])],
            Icon::Strip => &[R(2.0, 3.0, 12.0, 10.0, 1.5), P(&[(2.0, 6.0), (14.0, 6.0)])],
            Icon::Down => &[P(&[(8.0, 2.0), (8.0, 10.0)]), P(&[(4.5, 6.8), (8.0, 10.2), (11.5, 6.8)]), P(&[(3.0, 13.5), (13.0, 13.5)])],
            Icon::Close => &[P(&[(3.5, 3.5), (12.5, 12.5)]), P(&[(12.5, 3.5), (3.5, 12.5)])],
            Icon::Check => &[P(&[(3.0, 8.5), (6.2, 11.5), (13.0, 4.8)])],
        }
    }

    /// Distance from a point of the grid to the nearest stroke's middle.
    fn distance(self, x: f32, y: f32) -> f32 {
        let tau = std::f32::consts::PI * 2.0;
        let seg = |a: (f32, f32), b: (f32, f32)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let k = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
            ((x - a.0 - dx * k).powi(2) + (y - a.1 - dy * k).powi(2)).sqrt()
        };
        let mut best = f32::MAX;
        for s in self.strokes() {
            let d = match s {
                P(pts) => pts.windows(2).map(|p| seg(p[0], p[1])).fold(f32::MAX, f32::min),
                C(cx, cy, r) => (((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r).abs(),
                A(cx, cy, r, from, to) => {
                    let turn = ((x - cx).atan2(-(y - cy)) / tau).rem_euclid(1.0);
                    let inside = (turn - from).rem_euclid(1.0) <= to - from;
                    if inside {
                        (((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r).abs()
                    } else {
                        let end = |k: f32| (cx + r * (k * tau).sin(), cy - r * (k * tau).cos());
                        let far = |p: (f32, f32)| ((x - p.0).powi(2) + (y - p.1).powi(2)).sqrt();
                        far(end(*from)).min(far(end(*to)))
                    }
                }
                R(rx, ry, w, h, r) => {
                    let (hw, hh) = (w / 2.0 - r, h / 2.0 - r);
                    let (qx, qy) = ((x - rx - w / 2.0).abs() - hw, (y - ry - h / 2.0).abs() - hh);
                    (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r).abs()
                }
            };
            best = best.min(d);
        }
        best
    }

    /// The icon as `size` x `size` premultiplied pixels of colour `c`.
    pub fn pixels(self, size: i32, c: Color) -> Vec<u32> {
        let k = size as f32 / 16.0;
        let half = (STROKE * k).max(1.0) / 2.0;
        let mut out = vec![0u32; (size * size) as usize];
        for y in 0..size {
            for x in 0..size {
                let d = self.distance((x as f32 + 0.5) / k, (y as f32 + 0.5) / k) * k;
                let a = (half + 0.5 - d).clamp(0.0, 1.0) * c.a as f32 / 255.0;
                if a > 0.0 {
                    let ch = |v: u8| (v as f32 * a).round() as u32;
                    out[(y * size + x) as usize] = ((255.0 * a).round() as u32) << 24 | ch(c.r) << 16 | ch(c.g) << 8 | ch(c.b);
                }
            }
        }
        out
    }

    pub fn draw(self, c: &mut Canvas, x: i32, y: i32, size: i32, color: Color) {
        c.draw_image(&self.pixels(size, color), size, size, x, y, size, size);
    }
}
