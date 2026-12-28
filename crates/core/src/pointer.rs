//! The pointer that shows where the assistant is working. It is a picture of its own, so that the user keeps theirs.
use crate::color::Color;

/// Side of the picture, and where the tip is in it, in units of the interface.
pub const SIDE: f32 = 84.0;
pub const TIP: (f32, f32) = (22.0, 22.0);
/// Where the icon hangs when nothing moves, seen from the tip.
const HANGS: (f32, f32) = (23.0, 32.0);
const BADGE: f32 = 11.0;
/// How far it can be left behind.
const TRAIL: f32 = 14.0;

type P = (f32, f32);
const ARROW: [P; 7] = [(0.0, 0.0), (0.0, 20.5), (4.9, 16.2), (8.3, 24.0), (12.2, 22.3), (8.9, 14.7), (15.2, 14.4)];

fn to_line(p: P, a: P, b: P) -> f32 {
    let (d, e) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let t = ((e.0 * d.0 + e.1 * d.1) / (d.0 * d.0 + d.1 * d.1).max(1e-6)).clamp(0.0, 1.0);
    (e.0 - d.0 * t).hypot(e.1 - d.1 * t)
}
/// Distance to the edge of the arrow, negative inside.
fn arrow(p: P) -> f32 {
    let (mut near, mut inside) = (f32::MAX, false);
    for i in 0..ARROW.len() {
        let (a, b) = (ARROW[i], ARROW[(i + 1) % ARROW.len()]);
        near = near.min(to_line(p, a, b));
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
    }
    if inside {
        -near
    } else {
        near
    }
}
/// The three lines of the Wind icon, on its own grid: which colour, and the points they go through.
fn wind() -> [(bool, Vec<P>); 3] {
    let curl = |from: P, c: P, r: f32, start: f32, turn: f32| {
        let arc = (0..=14).map(move |i| {
            let a = start + turn * i as f32 / 14.0;
            (c.0 + a.cos() * r, c.1 + a.sin() * r)
        });
        std::iter::once(from).chain(arc).collect::<Vec<P>>()
    };
    use std::f32::consts::FRAC_PI_2 as Q;
    [(true, curl((50.0, 108.0), (144.0, 84.0), 24.0, Q, -2.0 * Q * 1.35)), (false, curl((50.0, 146.0), (176.0, 171.0), 25.0, -Q, 3.0 * Q)), (true, vec![(50.0, 184.0), (100.0, 184.0)])]
}
/// How much of a pixel something covers whose edge is `d` pixels away.
fn cover(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// A picture of `SIDE` units at `scale`, as premultiplied BGRA. `lag` is how far the icon is behind, `pressed` 0–1, and
/// `alpha` how much of everything there is.
pub fn draw(scale: f32, accent: Color, lag: P, pressed: f32, alpha: f32) -> (usize, Vec<u8>) {
    let n = (SIDE * scale).ceil() as usize;
    let white = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let dark = Color { r: 0.08, g: 0.08, b: 0.11, a: 1.0 };
    let hi = accent.mix(white, 0.6);
    let long = lag.0.hypot(lag.1).max(1e-3);
    let k = (TRAIL / long).min(1.0);
    let at = (TIP.0 + HANGS.0 + lag.0 * k, TIP.1 + HANGS.1 + lag.1 * k);
    let lines = wind();
    let shrink = 1.0 - 0.14 * pressed;
    let mut out = vec![0u8; n * n * 4];
    for (i, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let p = ((i % n) as f32 / scale + 0.5 / scale, (i / n) as f32 / scale + 0.5 / scale);
        let mut c = [0.0f32; 4];
        let mut over = |col: Color, a: f32| {
            let a = a * col.a;
            for (v, s) in c.iter_mut().zip([col.b, col.g, col.r, 1.0]) {
                *v = s * a + *v * (1.0 - a);
            }
        };
        let q = ((p.0 - TIP.0) / shrink, (p.1 - TIP.1) / shrink);
        // A ring runs out from the tip while it presses.
        if pressed > 0.0 {
            let r = 5.0 + 12.0 * pressed;
            over(accent, cover(((q.0.hypot(q.1) - r).abs() - 1.2) * scale) * (1.0 - pressed) * 0.9);
        }
        let b = (p.0 - at.0).hypot(p.1 - at.1) - BADGE;
        let a = arrow(q);
        // Shadow, so that it can be seen on anything.
        let soft = |d: f32| (1.0 - (d / 5.0).max(0.0)).max(0.0).powi(2) * 0.28;
        over(Color { a: 1.0, ..dark }, soft(a - 1.6).max(soft(b)));
        over(accent, cover(b * scale));
        over(dark, cover((b + 1.4) * scale));
        if b < 0.0 {
            // The icon takes the middle of its circle.
            let g = 15.0 / 172.0;
            let w = ((p.0 - at.0) / g + 126.0, (p.1 - at.1) / g + 128.0);
            for (light, line) in &lines {
                let d = line.windows(2).map(|s| to_line(w, s[0], s[1])).fold(f32::MAX, f32::min) - 10.0;
                over(if *light { hi } else { accent }, cover(d * g * scale));
            }
        }
        over(white, cover((a - 1.6) * scale));
        over(accent, cover(a * scale));
        for (o, v) in px.iter_mut().zip(c) {
            *o = (v * alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    (n, out)
}

/// From one place to another: where it is after `t` of 0–1. Quick at first, and gentle at the end.
pub fn on_the_way(from: P, to: P, t: f32) -> P {
    let e = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
    (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::rgb;
    #[test]
    fn the_tip_is_where_it_says() {
        for scale in [1.0, 1.25, 2.0] {
            let (n, v) = draw(scale, rgb(0x7aa2f7), (0.0, 0.0), 0.0, 1.0);
            let at = |x: f32, y: f32| v[((y * scale) as usize * n + (x * scale) as usize) * 4 + 3];
            assert!(at(TIP.0 + 2.0, TIP.1 + 6.0) > 250 && at(2.0, 2.0) == 0);
            // Premultiplied: no colour is stronger than what there is of the pixel.
            assert!(v.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])));
        }
    }
    #[test]
    fn nothing_touches_the_edge() {
        for lag in [(90.0, 0.0), (-90.0, 0.0), (0.0, 90.0), (0.0, -90.0), (70.0, 70.0)] {
            let (n, v) = draw(1.0, rgb(0x7aa2f7), lag, 0.5, 1.0);
            let clear = |x: usize, y: usize| v[(y * n + x) * 4 + 3] < 8;
            assert!((0..n).all(|i| clear(i, 0) && clear(0, i) && clear(n - 1, i) && clear(i, n - 1)), "{lag:?}");
        }
    }
    #[test]
    fn it_arrives() {
        assert_eq!((on_the_way((0.0, 0.0), (10.0, 20.0), 0.0), on_the_way((0.0, 0.0), (10.0, 20.0), 2.0)), ((0.0, 0.0), (10.0, 20.0)));
    }
    /// `DRIFT_PICTURE=file cargo test -p drift-core pointer` writes what it looks like, as raw BGRA of 252×252 each.
    #[test]
    fn to_look_at() {
        let Ok(to) = std::env::var("DRIFT_PICTURE") else { return };
        let mut all = vec![];
        for (c, lag, p) in [(0x7aa2f7, (0.0, 0.0), 0.0), (0x3fb68b, (-12.0, -8.0), 0.0), (0xf08a4b, (0.0, 0.0), 0.45), (0xe5b84c, (12.0, 4.0), 0.0)] {
            all.extend(draw(3.0, rgb(c), lag, p, 1.0).1);
        }
        std::fs::write(to, all).unwrap();
    }
}
