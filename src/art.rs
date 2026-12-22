//! Wayfarer's own pictures, drawn in code: the icon and the landscape behind the start page.
//! Both are the same place, a road running over the hills into a low sun.
use crate::gfx::*;
use std::sync::Arc;
use tiny_skia::*;

fn mix(a: Col, b: Col, t: f32) -> Col {
    a.mix(b, t.clamp(0., 1.))
}
/// A ridge line: height between 0 and 1 along x.
fn ridge(x: f32, seed: f32) -> f32 {
    0.5 + 0.30 * (x * 2.1 + seed).sin() + 0.13 * (x * 4.7 + seed * 2.3).sin() + 0.05 * (x * 10.3 + seed * 3.1).sin()
}
fn fill(p: &mut Pixmap, path: Option<Path>, stops: &[(f32, Col)], y0: f32, y1: f32) {
    let Some(path) = path else { return };
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    let s = stops.iter().map(|s| GradientStop::new(s.0, Color::from_rgba8(s.1 .0, s.1 .1, s.1 .2, s.1 .3))).collect();
    if let Some(g) = LinearGradient::new(Point::from_xy(0., y0), Point::from_xy(0., y1), s, SpreadMode::Pad, Transform::identity()) {
        paint.shader = g
    }
    p.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}
fn glow(p: &mut Pixmap, x: f32, y: f32, k: f32, c: Col) {
    let s = [(0., 1.), (0.25, 0.55), (0.55, 0.18), (1., 0.)].iter().map(|s| GradientStop::new(s.0, Color::from_rgba8(c.0, c.1, c.2, (c.3 as f32 * s.1) as u8))).collect();
    let Some(shader) = RadialGradient::new(Point::from_xy(x, y), Point::from_xy(x, y), k, s, SpreadMode::Pad, Transform::identity()) else { return };
    let Some(q) = Rect::from_xywh(x - k, y - k, k * 2., k * 2.) else { return };
    p.fill_rect(q, &Paint { shader, anti_alias: true, ..Default::default() }, Transform::identity(), None);
}
/// The road, from (`x`, `y`) at the horizon down to the bottom edge, widening as it comes.
fn road(x: f32, y: f32, bottom: f32, sway: f32, near: f32) -> Option<Path> {
    let n = 60;
    let at = |t: f32| {
        let yy = y + (bottom - y) * t;
        let e = t * t;
        let c = x + sway * ((t.powf(0.62) * 7.2).sin() * (0.25 + 0.75 * t) * (1. - 0.35 * t));
        (c, yy, near * (0.035 + 0.965 * e * (0.55 + 0.45 * t)) / 2.)
    };
    let mut pb = PathBuilder::new();
    for i in 0..=n {
        let (c, yy, w) = at(i as f32 / n as f32);
        if i == 0 { pb.move_to(c - w, yy) } else { pb.line_to(c - w, yy) }
    }
    for i in (0..=n).rev() {
        let (c, yy, w) = at(i as f32 / n as f32);
        pb.line_to(c + w, yy)
    }
    pb.close();
    pb.finish()
}

/// A small landscape for the style picker.
pub fn thumb(scene: u8, dark: bool) -> Arc<Pixmap> {
    thread_local! { static T: std::cell::RefCell<std::collections::HashMap<(u8, bool), Arc<Pixmap>>> = Default::default(); }
    T.with(|t| t.borrow_mut().entry((scene, dark)).or_insert_with(|| landscape(240, 150, dark, false, scene)).clone())
}
/// `scene` gives each style its own hour and weather.
pub fn landscape(w: u32, h: u32, dark: bool, private: bool, scene: u8) -> Arc<Pixmap> {
    let mut p = Pixmap::new(w.max(2), h.max(2)).unwrap();
    let (wf, hf) = (w as f32, h as f32);
    let c = |v: u32| rgb(v);
    let sky: [Col; 4] = match (private, dark) {
        (true, _) => [c(0x120d22), c(0x2a1b4a), c(0x4b2d6b), c(0x7a4585)],
        (_, true) => match scene {
            1 => [c(0x04142c), c(0x0a2f55), c(0x14587c), c(0x3b8fa3)],
            2 => [c(0x0d1c2a), c(0x1d3a44), c(0x4a4f5c), c(0xa0705c)],
            3 => [c(0x071d2b), c(0x10404c), c(0x2a6a5c), c(0x86a069)],
            4 => [c(0x1a0a1e), c(0x4a1530), c(0x96303a), c(0xe0703c)],
            _ => [c(0x0c1230), c(0x1f2454), c(0x4a3470), c(0x9a5470)],
        },
        _ => match scene {
            1 => [c(0x5ea9ec), c(0x9ad0f5), c(0xd3effa), c(0xeffaf6)],
            2 => [c(0x86b7d8), c(0xbdd9e2), c(0xf6e6cf), c(0xffd3a2)],
            3 => [c(0x74c0ea), c(0xb4e0ef), c(0xe6f4d9), c(0xfdf0b8)],
            4 => [c(0xf0a56c), c(0xf9bd86), c(0xffd9a8), c(0xffeac0)],
            _ => [c(0x7fb6ef), c(0xb5d3f6), c(0xfbd9c6), c(0xffbe96)],
        },
    };
    let rect = |y0: f32, y1: f32| Rect::from_xywh(0., y0, wf, y1 - y0).map(PathBuilder::from_rect);
    fill(&mut p, rect(0., hf), &[(0., sky[0]), (0.34, sky[1]), (0.58, sky[2]), (0.72, sky[3]), (1., sky[3])], 0., hf);
    let (sx, sy) = (wf * 0.60, hf * 0.665);
    let u = hf.min(wf * 0.62);
    glow(&mut p, sx, sy, u * 0.75, if dark || private { c(0xff9a7a).a(0.42) } else { c(0xfff3d6).a(0.95) });
    if dark || private {
        // a few steady stars, thinning out towards the horizon
        let mut n = 7u32;
        for _ in 0..(wf * hf / 9000.) as usize {
            let mut f = || {
                n = n.wrapping_mul(1664525).wrapping_add(1013904223);
                (n >> 8) as f32 / 16777216.
            };
            let (x, y, b) = (f() * wf, f().powf(1.5) * hf * 0.55, f());
            let mut paint = Paint { anti_alias: true, ..Default::default() };
            paint.set_color_rgba8(255, 255, 255, (30. + 150. * b * b * (1. - y / (hf * 0.6))) as u8);
            if let Some(q) = PathBuilder::from_circle(x, y, (0.5 + 0.9 * b * b) * hf / 900.) {
                p.fill_path(&q, &paint, FillRule::Winding, Transform::identity(), None)
            }
        }
    }
    let sun = if private { c(0xe9c6f5) } else if dark { c(0xffe2b8) } else { c(0xfffaf0) };
    fill(&mut p, PathBuilder::from_circle(sx, sy, u * 0.075), &[(0., sun), (1., sun.mix(c(0xffc68a), 0.35))], sy - u * 0.075, sy + u * 0.075);
    // ridges, far to near
    let (far, near) = match (private, dark) {
        (true, _) => (c(0x6a4384), c(0x140d22)),
        (_, true) => match scene {
            1 => (c(0x2c7690), c(0x05152b)),
            2 => (c(0x6d5d62), c(0x0c1820)),
            3 => (c(0x4d7a5c), c(0x06191c)),
            4 => (c(0xa63f3a), c(0x1c0a1c)),
            _ => (c(0x7a4a78), c(0x0d1026)),
        },
        _ => match scene {
            1 => (c(0x9fd3e6), c(0x1b5f94)),
            2 => (c(0xd9b9a0), c(0x2f5a55)),
            3 => (c(0xb7d9a0), c(0x2d7a52)),
            4 => (c(0xf08a5a), c(0x8c2c4a)),
            _ => (c(0xe9a9a0), c(0x3f3a86)),
        },
    };
    let rows = [(0.68, 0.10, 0.7, 0.), (0.735, 0.10, 2.9, 0.30), (0.79, 0.10, 4.4, 0.56), (0.86, 0.10, 1.7, 0.80)];
    for (i, (base, tall, seed, t)) in rows.iter().enumerate() {
        let mut pb = PathBuilder::new();
        pb.move_to(0., hf);
        let n = 120;
        for k in 0..=n {
            let x = k as f32 / n as f32;
            pb.line_to(x * wf, hf * (base + tall * (0.5 - ridge(x * wf / hf, *seed))))
        }
        pb.line_to(wf, hf);
        pb.close();
        let top = mix(far, near, *t);
        // light spills over the crest nearest the sun
        fill(&mut p, pb.finish(), &[(0., top.mix(sun, if i < 2 { 0.22 } else { 0.08 })), (0.35, top), (1., mix(far, near, t + 0.28))], hf * (base - tall * 0.5), hf);
    }
    let crest = 0.86 + 0.10 * (0.5 - ridge(sx / hf, 1.7));
    let light = if private { c(0xcfa6e8) } else if dark { c(0xffc79a) } else { c(0xfff1dc) };
    fill(&mut p, road(sx, hf * crest - 1., hf + 2., u * 0.10, u * 0.42), &[(0., light), (1., light.a(if dark || private { 0.35 } else { 0.80 }))], hf * crest, hf);
    Arc::new(p)
}

/// The app icon, `n` pixels square.
pub fn icon(n: u32) -> Pixmap {
    let k = n as f32;
    let mut c = Canvas::new(n, n, 1.);
    let q = r(k * 0.055, k * 0.045, k * 0.89, k * 0.89);
    let rad = q.w * 0.235;
    if n >= 48 {
        c.shadow(q, rad, k * 0.05, k * 0.022, Col::BLACK.a(0.34));
    }
    let mut p = Pixmap::new(n, n).unwrap();
    let at = |x: f32, y: f32| (q.x + q.w * x, q.y + q.h * y);
    let full = || Rect::from_xywh(0., 0., k, k).map(PathBuilder::from_rect);
    fill(&mut p, full(), &[(0., rgb(0x3b6cf5)), (0.30, rgb(0x8f7bf2)), (0.52, rgb(0xff8f86)), (0.68, rgb(0xffc27a)), (1., rgb(0xffc27a))], q.y, q.bottom());
    let (sx, sy) = at(0.5, 0.475);
    glow(&mut p, sx, sy, q.w * 0.52, rgb(0xfff0cf).a(0.85));
    fill(&mut p, PathBuilder::from_circle(sx, sy, q.w * 0.165), &[(0., Col::WHITE), (1., rgb(0xffe3b0))], sy - q.w * 0.165, sy + q.w * 0.165);
    let hill = |a: &dyn Fn(f32) -> f32| {
        let mut pb = PathBuilder::new();
        pb.move_to(0., k);
        for i in 0..=80 {
            let x = i as f32 / 80.;
            pb.line_to(x * k, at(0., a(x)).1)
        }
        pb.line_to(k, k);
        pb.close();
        pb.finish()
    };
    fill(&mut p, hill(&|x| 0.560 - 0.055 * (x * 5.2 + 2.4).sin()), &[(0., rgb(0xe0688f)), (1., rgb(0x7a3f9e))], at(0., 0.5).1, at(0., 0.86).1);
    let front = |x: f32| 0.655 + 0.050 * (x * 4.4 - 0.25).sin();
    fill(&mut p, hill(&front), &[(0., rgb(0x5a37b4)), (1., rgb(0x24195f))], at(0., 0.62).1, q.bottom());
    // the road widens as it nears, with the sun lying on its far end
    let (_, y) = at(0., front(0.5));
    fill(&mut p, road(sx, y - 1., q.bottom() + 1., q.w * 0.105, q.w * 0.50), &[(0., rgb(0xfff6df)), (0.5, rgb(0xffd79c)), (1., rgb(0xff9f7d))], y, q.bottom());
    let mut t = Canvas::new(n, n, 1.);
    std::mem::swap(&mut t.px, &mut p);
    t.clip_window(q, rad);
    c.px.draw_pixmap(0, 0, t.px.as_ref(), &Default::default(), Default::default(), None);
    if n >= 96 {
        // a lit edge, brightest where it faces the light
        for i in 0..40 {
            let y = q.y + q.h * i as f32 / 40.;
            let a = 0.5 * (1. - i as f32 / 22.).max(0.) + 0.16 * ((i as f32 - 24.) / 16.).max(0.);
            c.push(r(q.x, y, q.w, q.h / 40. + 0.02), 1.);
            c.stroke(q, rad, (k * 0.011).max(1.), Col::WHITE.a(a));
            c.pop();
        }
    }
    c.px
}
