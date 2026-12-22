//! Repaints only what changed. Views draw a whole frame every time; the canvas records the
//! calls, compares them with the previous frame and rasterises just the areas that differ.
use crate::gfx::*;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// A picture a recorded frame can hold on to.
#[derive(Clone)]
pub enum Keep {
    Rc(Rc<Pixmap>),
    Arc(Arc<Pixmap>),
}
impl Keep {
    pub fn px(&self) -> &Pixmap {
        match self {
            Keep::Rc(p) => p,
            Keep::Arc(p) => p,
        }
    }
}
pub trait Pic {
    fn pic(&self) -> &Pixmap;
    fn keep(&self) -> Keep;
}
impl Pic for Rc<Pixmap> {
    fn pic(&self) -> &Pixmap {
        self
    }
    fn keep(&self) -> Keep {
        Keep::Rc(self.clone())
    }
}
impl Pic for Arc<Pixmap> {
    fn pic(&self) -> &Pixmap {
        self
    }
    fn keep(&self) -> Keep {
        Keep::Arc(self.clone())
    }
}
/// Unshared pictures are copied, so this is meant for one-off canvases.
impl Pic for Pixmap {
    fn pic(&self) -> &Pixmap {
        self
    }
    fn keep(&self) -> Keep {
        Keep::Rc(Rc::new(self.clone()))
    }
}

pub enum Op {
    Rect(R, Col),
    Rr(R, f32, Col),
    Rr4(R, [f32; 4], Col),
    Grad(R, f32, Col, Col, bool),
    Stroke(R, f32, f32, Col),
    Line(Vec<(f32, f32)>, f32, Col),
    Poly(Vec<(f32, f32)>, Col),
    Circle(f32, f32, f32, Col),
    Ring(f32, f32, f32, f32, Col),
    Image(Keep, R, f32, f32),
    Cover(Keep, R, f32),
    Sym(String, f32, f32, f32, Col, f32),
    Text(f32, f32, String, F, Col),
    Shadow(R, f32, f32, f32, Col),
    Glass(R, f32, Arc<Backdrop>, Glass),
    Clip(R, f32),
    /// `end` is the index of the matching pop; `crop` when only the visible part is needed
    Push { q: R, alpha: f32, end: usize, crop: bool },
    Pop,
    PopScaled(f32, f32, f32),
}
thread_local! {
    /// Milliseconds per kind of drawing, while a benchmark is listening
    pub static PROF: std::cell::RefCell<Option<HashMap<&'static str, f32>>> = const { std::cell::RefCell::new(None) };
}
fn name(op: &Op) -> &'static str {
    match op {
        Op::Image(..) | Op::Cover(..) => "image",
        Op::Shadow(..) => "shadow",
        Op::Glass(..) => "glass",
        Op::Text(..) => "text",
        Op::Sym(..) => "symbol",
        Op::Push { .. } | Op::Pop | Op::PopScaled(..) | Op::Clip(..) => "layer",
        _ => "shape",
    }
}
/// Device-pixel box: x0, y0, x1, y1.
pub type Bx = [i32; 4];
fn empty(b: &Bx) -> bool {
    b[2] <= b[0] || b[3] <= b[1]
}
fn cut(a: &Bx, b: &Bx) -> Bx {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}
fn join(a: &Bx, b: &Bx) -> Bx {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}
fn area(a: &Bx) -> i64 {
    if empty(a) { 0 } else { (a[2] - a[0]) as i64 * (a[3] - a[1]) as i64 }
}
fn inside(a: &Bx, b: &Bx) -> bool {
    a[0] >= b[0] && a[1] >= b[1] && a[2] <= b[2] && a[3] <= b[3]
}

#[derive(Clone, Copy)]
struct H(u64);
impl H {
    fn u(mut self, v: u64) -> H {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
        self
    }
    fn f(self, v: f32) -> H {
        self.u(v.to_bits() as u64)
    }
    fn r(self, q: &R) -> H {
        self.f(q.x).f(q.y).f(q.w).f(q.h)
    }
    fn c(self, c: &Col) -> H {
        self.u(u32::from_le_bytes([c.0, c.1, c.2, c.3]) as u64)
    }
    fn s(self, s: &str) -> H {
        let mut h = self.u(s.len() as u64);
        for c in s.as_bytes().chunks(8) {
            let mut b = [0u8; 8];
            b[..c.len()].copy_from_slice(c);
            h = h.u(u64::from_le_bytes(b))
        }
        h
    }
    fn k(self, k: &Keep) -> H {
        self.u(k.px() as *const _ as u64)
    }
}
fn hash(op: &Op) -> H {
    let h = H(0x9E37_79B9_7F4A_7C15);
    match op {
        Op::Rect(q, c) => h.u(1).r(q).c(c),
        Op::Rr(q, k, c) => h.u(2).r(q).f(*k).c(c),
        Op::Rr4(q, k, c) => k.iter().fold(h.u(3).r(q).c(c), |h, k| h.f(*k)),
        Op::Grad(q, k, a, b, d) => h.u(4).r(q).f(*k).c(a).c(b).u(*d as u64),
        Op::Stroke(q, k, w, c) => h.u(5).r(q).f(*k).f(*w).c(c),
        Op::Line(p, w, c) => p.iter().fold(h.u(6).f(*w).c(c), |h, p| h.f(p.0).f(p.1)),
        Op::Poly(p, c) => p.iter().fold(h.u(7).c(c), |h, p| h.f(p.0).f(p.1)),
        Op::Circle(x, y, k, c) => h.u(8).f(*x).f(*y).f(*k).c(c),
        Op::Ring(x, y, k, w, c) => h.u(9).f(*x).f(*y).f(*k).f(*w).c(c),
        Op::Image(p, q, k, o) => h.u(10).k(p).r(q).f(*k).f(*o),
        Op::Cover(p, q, k) => h.u(11).k(p).r(q).f(*k),
        Op::Sym(n, x, y, z, c, w) => h.u(12).s(n).f(*x).f(*y).f(*z).c(c).f(*w),
        Op::Text(x, y, s, f, c) => h.u(13).f(*x).f(*y).s(s).f(f.0).u(f.1 as u64).c(c),
        Op::Shadow(q, k, b, d, c) => h.u(14).r(q).f(*k).f(*b).f(*d).c(c),
        Op::Glass(q, k, b, g) => h.u(15).r(q).f(*k).u(b.id).c(&g.tint).f(g.lens).f(g.rim).f(g.sat).f(g.frost),
        Op::Clip(q, k) => h.u(16).r(q).f(*k),
        Op::Push { q, alpha, .. } => h.u(17).r(q).f(*alpha),
        Op::Pop | Op::PopScaled(..) => h,
    }
}
struct Ent {
    op: Op,
    b: Bx,
    h: u64,
}
#[derive(Default)]
pub struct Rec {
    ops: Vec<Ent>,
    old: Vec<(u64, Bx)>,
    /// Open layers: index of the push, clip box, hash
    open: Vec<(usize, Bx, u64)>,
    clips: u64,
    old_clips: u64,
    key: (u32, u32, u32, u32),
    pub full: bool,
}

impl Canvas {
    /// A canvas that keeps the last frame and repaints differences on `flush`.
    pub fn recording(w: u32, h: u32, s: f32) -> Canvas {
        let mut c = Canvas::new(w, h, s);
        c.rec = Some(Box::new(Rec { full: true, ..Default::default() }));
        c
    }
    /// A recording canvas without a picture: what it paints goes straight to `flush_to`.
    pub fn lean(w: u32, h: u32, s: f32) -> Canvas {
        let mut c = Canvas::recording(1, 1, s);
        c.lean = Some((w.max(1), h.max(1)));
        c
    }
    pub fn size(&self) -> (u32, u32) {
        self.lean.unwrap_or((self.px.width(), self.px.height()))
    }
    pub(crate) fn all(&self) -> Bx {
        let (w, h) = self.size();
        [0, 0, w as i32, h as i32]
    }
    pub fn records(&self) -> bool {
        self.rec.is_some()
    }
    pub(crate) fn begin(&mut self) {
        if let Some(r) = &mut self.rec {
            r.ops.clear();
            r.open.clear();
            r.clips = 0;
        }
    }
    /// Device box of a logical rectangle, grown by `p` device pixels.
    fn bx(&self, q: R, p: f32) -> Bx {
        let d = self.d(q);
        [(d.x - p).floor() as i32 - 1, (d.y - p).floor() as i32 - 1, (d.right() + p).ceil() as i32 + 1, (d.bottom() + p).ceil() as i32 + 1]
    }
    pub(crate) fn log(&mut self, op: Op) {
        let s = self.s;
        let pts = |p: &[(f32, f32)], w: f32| {
            let (mut a, mut b) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
            for v in p {
                a = (a.0.min(v.0), a.1.min(v.1));
                b = (b.0.max(v.0), b.1.max(v.1));
            }
            self.bx(r(a.0, a.1, b.0 - a.0, b.1 - a.1), w * s)
        };
        let all = self.all();
        let b = match &op {
            Op::Rect(q, _) | Op::Rr(q, ..) | Op::Rr4(q, ..) | Op::Grad(q, ..) | Op::Stroke(q, ..) | Op::Image(_, q, ..) | Op::Cover(_, q, _) | Op::Glass(q, ..) => self.bx(*q, 1.),
            Op::Line(p, w, _) => pts(p, *w),
            Op::Poly(p, _) => pts(p, 1.),
            Op::Circle(x, y, k, _) => self.bx(R::center(*x, *y, k * 2., k * 2.), 1.),
            Op::Ring(x, y, k, w, _) => self.bx(R::center(*x, *y, (k + w) * 2., (k + w) * 2.), 1.),
            Op::Sym(_, x, y, z, ..) => self.bx(R::center(*x, *y, *z, *z), 1.),
            Op::Text(x, y, t, f, _) => self.bx(r(*x, y - f.0 * 1.15, measure(t, *f), f.0 * 1.6), f.0 * s * 0.35),
            Op::Shadow(q, _, bl, dy, _) => {
                let e = bl * s * 1.3 + 1.;
                join(&self.bx(*q, e), &self.bx(q.off(0., *dy), e))
            }
            Op::Clip(..) => all,
            Op::Push { q, .. } => self.bx(*q, 0.),
            Op::Pop | Op::PopScaled(..) => all,
        };
        let mut h = hash(&op);
        if let Op::Glass(..) = op {
            h = h.f(self.screen.0).f(self.screen.1)
        }
        let rec = self.rec.as_mut().unwrap();
        let (clip, lh) = rec.open.last().map_or((all, 0), |o| (o.1, o.2));
        let b = cut(&b, &clip);
        match op {
            Op::Push { q, alpha, .. } => {
                let n = rec.ops.len();
                rec.open.push((n, b, h.u(lh).0));
                rec.ops.push(Ent { op: Op::Push { q, alpha, end: n, crop: true }, b, h: 0 });
            }
            Op::Pop | Op::PopScaled(..) => {
                let Some((n, lb, _)) = rec.open.pop() else { return };
                let at = rec.ops.len();
                let mut b = lb;
                if let Op::PopScaled(k, cx, cy) = op {
                    // the layer lands somewhere else, so everything in it does too
                    let (px, py) = (cx * s - self.ox, cy * s - self.oy);
                    let m = |v: i32, p: f32| p + (v as f32 - p) * k;
                    let t = [m(lb[0], px).floor() as i32 - 2, m(lb[1], py).floor() as i32 - 2, m(lb[2], px).ceil() as i32 + 2, m(lb[3], py).ceil() as i32 + 2];
                    b = cut(&t, &rec.open.last().map_or(all, |o| o.1));
                    for e in &mut rec.ops[n..] {
                        if !matches!(e.op, Op::Push { .. } | Op::Pop | Op::PopScaled(..)) {
                            e.h = H(e.h).f(k).f(cx).f(cy).0
                        }
                        e.b = b
                    }
                }
                if let Op::Push { end, crop, .. } = &mut rec.ops[n].op {
                    *end = at;
                    *crop = matches!(op, Op::Pop);
                }
                rec.ops[n].b = b;
                rec.ops.push(Ent { op, b, h: 0 });
            }
            _ => {
                if empty(&b) {
                    return;
                }
                if let Op::Clip(..) = op {
                    rec.clips = H(rec.clips).u(h.0).0;
                    rec.ops.push(Ent { op, b, h: 0 });
                    return;
                }
                let h = h.u(lh).u(b[0] as u64 ^ ((b[1] as u64) << 20) ^ ((b[2] as u64) << 40)).0 | 1;
                rec.ops.push(Ent { op, b, h })
            }
        }
    }
    /// Paints what changed since the last flush and returns the repainted boxes.
    pub fn flush(&mut self) -> Vec<Bx> {
        let mut own = std::mem::replace(&mut self.px, Pixmap::new(1, 1).unwrap());
        let pw = own.width() as usize;
        if self.lean.is_none() {
            self.lean = Some((own.width(), own.height()));
        }
        let areas = self.flush_to(&mut |a, p| {
            let w = p.width() as usize * 4;
            for (y, row) in p.data().chunks_exact(w).enumerate() {
                let o = ((a[1] as usize + y) * pw + a[0] as usize) * 4;
                own.data_mut()[o..o + w].copy_from_slice(row)
            }
        });
        self.px = own;
        self.lean = None;
        areas
    }
    /// Paints what changed and hands over each piece with its place.
    pub fn flush_to(&mut self, to: &mut dyn FnMut(&Bx, &Pixmap)) -> Vec<Bx> {
        let Some(mut rec) = self.rec.take() else {
            to(&self.all(), &self.px);
            return vec![self.all()];
        };
        let all = self.all();
        let key = (self.ox.to_bits(), self.oy.to_bits(), self.s.to_bits(), text_epoch());
        let full = std::mem::take(&mut rec.full) || key != rec.key || rec.clips != rec.old_clips;
        rec.key = key;
        rec.old_clips = rec.clips;
        let new: Vec<(u64, Bx)> = rec.ops.iter().filter(|e| e.h != 0).map(|e| (e.h, e.b)).collect();
        let areas = if full {
            vec![all]
        } else if new.len() == rec.old.len() && new.iter().zip(&rec.old).all(|(a, b)| a.0 == b.0) {
            vec![]
        } else {
            changes(&rec.old, &new, all)
        };
        self.pieces(&rec, &areas, to);
        rec.old = new;
        self.rec = Some(rec);
        areas
    }
    /// Paints the last frame again, whole.
    pub fn again(&mut self, to: &mut dyn FnMut(&Bx, &Pixmap)) {
        if let Some(rec) = self.rec.take() {
            self.pieces(&rec, &[self.all()], to);
            self.rec = Some(rec)
        }
    }
    fn pieces(&self, rec: &Rec, areas: &[Bx], to: &mut dyn FnMut(&Bx, &Pixmap)) {
        for a in areas {
            // a whole large screen goes in bands, so it never exists twice
            let (w, h) = (a[2] - a[0], a[3] - a[1]);
            let step = if w as i64 * h as i64 > 2_500_000 { (1_200_000 / w).max(64) } else { h };
            let mut y = a[1];
            while y < a[3] {
                let b = [a[0], y, a[2], (y + step).min(a[3])];
                to(&b, &self.replay(&rec.ops, &b));
                y = b[3];
            }
        }
    }
    fn replay(&self, ops: &[Ent], a: &Bx) -> Pixmap {
        let (w, h) = ((a[2] - a[0]) as u32, (a[3] - a[1]) as u32);
        let mut c = Canvas::new(w, h, self.s);
        c.ox = self.ox + a[0] as f32;
        c.oy = self.oy + a[1] as f32;
        c.screen = self.screen;
        let mut i = self.first(ops, a);
        // end of the innermost layer that must be drawn whole
        let mut whole = 0;
        while i < ops.len() {
            let e = &ops[i];
            if i >= whole && empty(&cut(&e.b, a)) {
                i = if let Op::Push { end, .. } = e.op { end + 1 } else { i + 1 };
                continue;
            }
            let t0 = PROF.with(|p| p.borrow().is_some()).then(std::time::Instant::now);
            match &e.op {
                Op::Rect(q, k) => c.rect(*q, *k),
                Op::Rr(q, d, k) => c.rr(*q, *d, *k),
                Op::Rr4(q, d, k) => c.rr4(*q, *d, *k),
                Op::Grad(q, d, t, b, g) => c.rr_grad(*q, *d, *t, *b, *g),
                Op::Stroke(q, d, w, k) => c.stroke(*q, *d, *w, *k),
                Op::Line(p, w, k) => c.line(p, *w, *k),
                Op::Poly(p, k) => c.poly(p, *k),
                Op::Circle(x, y, d, k) => c.circle(*x, *y, *d, *k),
                Op::Ring(x, y, d, w, k) => c.ring(*x, *y, *d, *w, *k),
                Op::Image(p, q, d, o) => c.image_px(p.px(), *q, *d, *o),
                Op::Cover(p, q, d) => c.cover_px(p.px(), *q, *d),
                Op::Sym(n, x, y, z, k, w) => c.sym_w(n, *x, *y, *z, *k, *w),
                Op::Text(x, y, s, f, k) => c.text_at(*x, *y, s, *f, *k),
                Op::Shadow(q, d, b, y, k) => c.shadow(*q, *d, *b, *y, *k),
                Op::Glass(q, d, b, g) => c.glass(*q, *d, b, *g),
                Op::Clip(q, d) => c.clip_window(*q, *d),
                Op::Push { q, alpha, end, crop } => {
                    c.push_layer(*q, *alpha, *crop && i >= whole);
                    if !*crop {
                        whole = whole.max(*end)
                    }
                }
                Op::Pop => c.pop(),
                Op::PopScaled(k, x, y) => c.pop_scaled(*k, *x, *y),
            }
            if let Some(t) = t0 {
                PROF.with(|p| *p.borrow_mut().as_mut().unwrap().entry(name(&e.op)).or_default() += t.elapsed().as_secs_f32() * 1000.)
            }
            i += 1;
        }
        c.px
    }
    /// Index to start from: anything under the last opaque cover can't be seen.
    fn first(&self, ops: &[Ent], a: &Bx) -> usize {
        let solid = |op: &Op| {
            let (q, k) = match op {
                Op::Rect(q, c) if c.3 == 255 => (q, 0.),
                Op::Rr(q, k, c) if c.3 == 255 => (q, *k),
                _ => return false,
            };
            let q = self.d(*q);
            let k = k * self.s * 1.6 + 1.;
            let b = |ix: f32, iy: f32| [(q.x + ix).ceil() as i32, (q.y + iy).ceil() as i32, (q.right() - ix).floor() as i32, (q.bottom() - iy).floor() as i32];
            inside(a, &b(1., k)) || inside(a, &b(k, 1.))
        };
        let (mut best, mut i) = (0, 0);
        // stack of plain layers that cover the area
        let mut lay: Vec<(usize, usize)> = vec![];
        while i < ops.len() {
            while lay.last().map_or(false, |l| i >= l.1) {
                lay.pop();
            }
            match &ops[i].op {
                Op::Push { alpha, end, crop, q } => {
                    if *crop && *alpha >= 1. && inside(a, &ops[i].b) && inside(a, &self.bx(*q, -2.)) {
                        lay.push((i, *end))
                    } else {
                        i = end + 1;
                        continue;
                    }
                }
                op if solid(op) => best = lay.first().map_or(i, |l| l.0),
                _ => {}
            }
            i += 1;
        }
        best
    }
}
/// Boxes covering everything that was added, removed or restyled.
fn changes(old: &[(u64, Bx)], new: &[(u64, Bx)], all: Bx) -> Vec<Bx> {
    let mut n: HashMap<u64, i32> = HashMap::with_capacity(old.len());
    for o in old {
        *n.entry(o.0).or_default() += 1
    }
    let mut v: Vec<Bx> = vec![];
    let mut keep_new = vec![];
    for e in new {
        match n.get_mut(&e.0) {
            Some(k) if *k > 0 => {
                *k -= 1;
                keep_new.push(e.0)
            }
            _ => v.push(e.1),
        }
    }
    let mut keep_old = vec![];
    // leftovers are gone; walk backwards so duplicates pair up the same way
    for o in old.iter().rev() {
        match n.get_mut(&o.0) {
            Some(k) if *k > 0 => {
                *k -= 1;
                v.push(o.1)
            }
            _ => keep_old.push(o.0),
        }
    }
    keep_old.reverse();
    if keep_old != keep_new {
        return vec![all]; // same pieces, stacked differently
    }
    let mut out: Vec<Bx> = vec![];
    for b in v {
        let mut b = b;
        // fold into anything it touches, or nearly
        while let Some(i) = out.iter().position(|o| area(&join(o, &b)) <= (area(o) + area(&b)) * 5 / 4 + 4096) {
            b = join(&out.swap_remove(i), &b)
        }
        out.push(b);
    }
    while out.len() > 8 {
        let b = out.pop().unwrap();
        let i = (0..out.len()).min_by_key(|i| area(&join(&out[*i], &b)) - area(&out[*i])).unwrap();
        out[i] = join(&out[i], &b)
    }
    if out.iter().map(area).sum::<i64>() * 10 > area(&all) * 9 {
        return vec![all];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene(c: &mut Canvas, bd: &Arc<Backdrop>, pic: &Rc<Pixmap>, n: usize) {
        let k = n as f32;
        c.clear();
        c.shadow(r(10., 10., 280., 180.), 12., 20., 6., Col::BLACK.a(0.5));
        c.glass(r(10., 10., 280., 180.), 12., bd, Glass { tint: Col::WHITE.a(0.3), lens: 1., rim: 1., sat: 1.4, frost: 1. });
        c.rr(r(90., 20., 190., 160.), 8., Col::WHITE);
        c.push(r(90., 20., 190., 160.), 1.);
        for i in 0..8 {
            let q = r(96., 24. + i as f32 * 26. - (k * 3.) % 40., 170., 22.);
            if i == n % 8 {
                c.rr(q, 5., rgb(0x3377ee))
            }
            c.text(q, &format!("Row {i}"), F(13., REG), Col::BLACK, Al::L);
            c.image(pic, r(q.right() - 20., q.y, 18., 18.), 1.);
        }
        c.pop();
        c.push(r(14., 60., 70., 70.), 0.7);
        c.circle(48., 90., 20. + (n % 3) as f32, rgb(0xee5533));
        c.sym("wifi", 48., 90., 16., Col::WHITE);
        if n % 2 == 0 { c.pop() } else { c.pop_scaled(0.8, 48., 90.) }
        c.clip_window(r(10., 10., 280., 180.), 12.);
        c.line(&[(12., 150.), (40. + k, 170.), (80., 155.)], 2., rgb(0x22aa66));
    }
    #[test]
    fn partial_repaint_equals_a_full_one() {
        let mut w = Pixmap::new(450, 300).unwrap();
        for (i, p) in w.data_mut().chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[(i % 251) as u8, (i / 450 % 256) as u8, (i % 97) as u8, 255])
        }
        let bd = Backdrop::new(&Arc::new(w), 0., 0., 12.);
        let mut pc = Pixmap::new(36, 36).unwrap();
        pc.fill(tiny_skia::Color::from_rgba8(200, 80, 10, 255));
        let pic = Rc::new(pc);
        let mut a = Canvas::recording(450, 300, 1.5);
        let mut partial = 0;
        for n in [0, 1, 1, 2, 5, 9, 9, 10, 3, 0, 14, 7] {
            scene(&mut a, &bd, &pic, n);
            let d = a.flush();
            partial += (d.len() > 0 && area(&d[0]) < 450 * 300) as usize;
            let mut b = Canvas::recording(450, 300, 1.5);
            scene(&mut b, &bd, &pic, n);
            b.flush();
            let mut c = Canvas::new(450, 300, 1.5);
            scene(&mut c, &bd, &pic, n);
            for (name, o) in [("recorded", &b), ("immediate", &c)] {
                // curves cut by the repaint edge may anti-alias a corner pixel slightly differently
                let bad: Vec<u8> = a.px.data().iter().zip(o.px.data()).map(|(x, y)| x.abs_diff(*y)).filter(|d| *d > 3).collect();
                assert!(bad.len() < 160 && bad.iter().all(|d| *d < 48), "frame {n} differs from {name}: {} {:?}", bad.len(), bad.iter().max());
            }
        }
        assert!(partial > 5, "only {partial} partial repaints");
        scene(&mut a, &bd, &pic, 7);
        assert!(a.flush().is_empty(), "an unchanged frame must not repaint");
    }
}
