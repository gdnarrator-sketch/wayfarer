//! Software renderer: anti-aliased shapes, continuous corners, text, shadows and glass.
//! All public coordinates are logical points; `Canvas::s` converts to device pixels.
use ab_glyph::{Font as _, FontRef, GlyphId, ScaleFont, VariableFont};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use tiny_skia::*;

pub use crate::record::Pic;
use crate::record::{Op, Rec};
pub use tiny_skia::Pixmap;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Col(pub u8, pub u8, pub u8, pub u8);
pub const fn rgb(v: u32) -> Col {
    Col((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)
}
impl Col {
    pub const CLEAR: Col = Col(0, 0, 0, 0);
    pub const WHITE: Col = rgb(0xffffff);
    pub const BLACK: Col = rgb(0);
    /// Multiply alpha.
    pub fn a(self, a: f32) -> Col {
        Col(self.0, self.1, self.2, (self.3 as f32 * a.clamp(0., 1.)) as u8)
    }
    pub fn mix(self, o: Col, t: f32) -> Col {
        let t = t.clamp(0., 1.);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Col(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2), m(self.3, o.3))
    }
    fn sk(self) -> Color {
        Color::from_rgba8(self.0, self.1, self.2, self.3)
    }
    pub fn luma(self) -> f32 {
        (self.0 as f32 * 0.299 + self.1 as f32 * 0.587 + self.2 as f32 * 0.114) / 255.
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn has(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.1 >= self.y && p.0 < self.x + self.w && p.1 < self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.
    }
    pub fn inset(&self, d: f32) -> R {
        r(self.x + d, self.y + d, (self.w - 2. * d).max(0.), (self.h - 2. * d).max(0.))
    }
    pub fn off(&self, dx: f32, dy: f32) -> R {
        r(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn lerp(&self, o: R, t: f32) -> R {
        let m = |a: f32, b: f32| a + (b - a) * t;
        r(m(self.x, o.x), m(self.y, o.y), m(self.w, o.w), m(self.h, o.h))
    }
    pub fn isect(&self, o: R) -> R {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        r(x, y, (self.right().min(o.right()) - x).max(0.), (self.bottom().min(o.bottom()) - y).max(0.))
    }
    pub fn center(cx: f32, cy: f32, w: f32, h: f32) -> R {
        r(cx - w / 2., cy - h / 2., w, h)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Al {
    L,
    C,
    Rt,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct F(pub f32, pub u16);
pub const LIGHT: u16 = 300;
pub const REG: u16 = 400;
pub const MED: u16 = 500;
pub const SEMI: u16 = 600;
pub const BOLD: u16 = 700;

// ---------------------------------------------------------------- text

struct Face {
    ab: FontRef<'static>,
    hb: rustybuzz::Face<'static>,
}
impl Face {
    fn load(data: &'static [u8], idx: u32, wght: Option<(f32, f32)>) -> Option<Face> {
        let mut ab = FontRef::try_from_slice_and_index(data, idx).ok()?;
        let mut hb = rustybuzz::Face::from_slice(data, idx)?;
        if let Some((w, o)) = wght {
            ab.set_variation(b"wght", w);
            ab.set_variation(b"opsz", o);
            hb.set_variations(&[
                rustybuzz::Variation { tag: rustybuzz::ttf_parser::Tag::from_bytes(b"wght"), value: w },
                rustybuzz::Variation { tag: rustybuzz::ttf_parser::Tag::from_bytes(b"opsz"), value: o },
            ]);
        }
        Some(Face { ab, hb })
    }
}
struct Glyph {
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    cov: Vec<u8>,
}
type Run = Rc<(Vec<(u8, u16, f32, f32)>, f32)>; // (face, glyph, x, y-offset) and advance, in em-relative px
pub struct Fonts {
    main: &'static [u8],
    /// Segoe UI by weight, for the Windows styles
    segoe: bool,
    faces: Vec<Option<Face>>, // 0..8 main weights, 8.. fallbacks
    fallback_paths: Vec<String>,
    keys: HashMap<(u16, bool), u8>,
    runs: HashMap<(String, u32, u16), Run>,
    glyphs: HashMap<(u8, u16, u32, u8), Option<Rc<Glyph>>>,
}
static INTER: &[u8] = include_bytes!("../assets/InterVariable.ttf");
static EPOCH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Changes whenever the same string would come out looking different.
pub(crate) fn text_epoch() -> u32 {
    EPOCH.load(std::sync::atomic::Ordering::Relaxed)
}
/// Switches interface text to Segoe UI (when present) for the Windows styles.
pub fn use_segoe(on: bool) {
    FONTS.with(|f| {
        let mut f = f.borrow_mut();
        if f.segoe != on {
            f.segoe = on;
            EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            f.keys.clear();
            f.runs.clear();
            f.glyphs.clear();
            f.faces.clear();
        }
    })
}

/// A font file in the system's own cache instead of a private copy; the big ones are 10 to 20 MB each.
fn map_font(p: &str) -> Option<&'static [u8]> {
    let f = std::fs::File::open(p).ok()?;
    // SAFETY: fonts in use can't be written to, and the mapping lives as long as the program
    let m = unsafe { memmap2::Mmap::map(&f) }.ok()?;
    Some(&Box::leak(Box::new(m))[..])
}
fn sf_candidates() -> Vec<String> {
    let mut v = vec![];
    for (k, sub) in [("WINDIR", "Fonts"), ("LOCALAPPDATA", "Microsoft\\Windows\\Fonts")] {
        if let Ok(b) = std::env::var(k) {
            for f in ["SF-Pro.ttf", "SFPro.ttf", "SF-Pro-Text.ttf"] {
                v.push(format!("{b}\\{sub}\\{f}"));
            }
        }
    }
    v
}
fn segoe(w: u16, big: bool) -> Option<Face> {
    thread_local! { static D: RefCell<HashMap<&'static str, Option<&'static [u8]>>> = RefCell::new(HashMap::new()); }
    let f = match w {
        700.. => "segoeuib.ttf",
        600..=699 => "seguisb.ttf",
        300..=349 => "segoeuil.ttf",
        _ if big && w < 400 => "segoeuil.ttf",
        _ => "segoeui.ttf",
    };
    let d = D.with(|d| {
        *d.borrow_mut().entry(f).or_insert_with(|| {
            let p = format!("{}\\Fonts\\{f}", std::env::var("WINDIR").ok()?);
            map_font(&p)
        })
    })?;
    Face::load(d, 0, None)
}
impl Fonts {
    fn new() -> Self {
        // A system-installed SF Pro is used when the user has one; otherwise the bundled Inter.
        let mut main = INTER;
        for p in sf_candidates() {
            if let Some(d) = map_font(&p) {
                if rustybuzz::Face::from_slice(d, 0).is_some() {
                    main = d;
                    break;
                }
            }
        }
        let win = std::env::var("WINDIR").unwrap_or_default() + "\\Fonts\\";
        let mut fp: Vec<String> =
            ["segoeui.ttf", "seguisym.ttf", "msyh.ttc", "YuGothM.ttc", "malgun.ttf", "Nirmala.ttc", "seguiemj.ttf"]
                .iter()
                .map(|f| format!("{win}{f}"))
                .collect();
        if cfg!(not(windows)) {
            fp = vec!["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into()];
        }
        Fonts { main, segoe: false, faces: vec![], fallback_paths: fp, keys: HashMap::new(), runs: HashMap::new(), glyphs: HashMap::new() }
    }
    fn face(&mut self, size: f32, w: u16) -> u8 {
        let big = size >= 20.;
        if let Some(k) = self.keys.get(&(w, big)) {
            return *k;
        }
        let f = {
            let seg = if self.segoe { segoe(w, big) } else { None };
            seg.or_else(|| Face::load(self.main, 0, Some((w as f32, if big { 32. } else { 14. }))))
        };
        self.faces.push(f);
        let k = self.faces.len() as u8 - 1;
        self.keys.insert((w, big), k);
        k
    }
    fn fallback(&mut self, ch: char) -> Option<u8> {
        for i in 0..self.fallback_paths.len() {
            let key = (60000 + i as u16, false);
            let k = match self.keys.get(&key) {
                Some(k) => *k,
                None => {
                    let f = map_font(&self.fallback_paths[i]).and_then(|d| Face::load(d, 0, None));
                    self.faces.push(f);
                    let k = self.faces.len() as u8 - 1;
                    self.keys.insert(key, k);
                    k
                }
            };
            if let Some(f) = &self.faces[k as usize] {
                if f.ab.glyph_id(ch).0 != 0 {
                    return Some(k);
                }
            }
        }
        None
    }
    fn shape(&mut self, s: &str, f: F) -> Run {
        let key = (s.to_string(), (f.0 * 64.) as u32, f.1);
        if let Some(run) = self.runs.get(&key) {
            return run.clone();
        }
        if self.runs.len() > 6000 {
            self.runs.clear();
        }
        let main = self.face(f.0, f.1);
        // split into spans by face coverage
        let mut spans: Vec<(u8, String)> = vec![];
        for ch in s.chars() {
            if ch.is_control() || ch == '\u{fe0f}' || ch == '\u{200e}' || ch == '\u{200f}' {
                continue;
            }
            let ok = self.faces[main as usize].as_ref().map_or(false, |x| x.ab.glyph_id(ch).0 != 0);
            let face = if ok || ch == ' ' { main } else { self.fallback(ch).unwrap_or(main) };
            match spans.last_mut() {
                Some((k, t)) if *k == face => t.push(ch),
                _ => spans.push((face, ch.to_string())),
            }
        }
        let mut out = vec![];
        let mut x = 0.;
        for (k, t) in spans {
            let Some(face) = &self.faces[k as usize] else { continue };
            let mut b = rustybuzz::UnicodeBuffer::new();
            b.push_str(&t);
            b.guess_segment_properties();
            let g = rustybuzz::shape(&face.hb, &[], b);
            let sc = f.0 / face.hb.units_per_em() as f32;
            // SF-like tracking: slightly tighter at text sizes
            let track = if k == main { f.0 * if f.0 >= 20. { -0.012 } else { -0.006 } } else { 0. };
            for (i, p) in g.glyph_infos().iter().zip(g.glyph_positions()) {
                out.push((k, i.glyph_id as u16, x + p.x_offset as f32 * sc, -p.y_offset as f32 * sc));
                x += p.x_advance as f32 * sc + track;
            }
        }
        let run: Run = Rc::new((out, x));
        self.runs.insert(key, run.clone());
        run
    }
    fn glyph(&mut self, k: u8, g: u16, px: f32, sub: u8) -> Option<Rc<Glyph>> {
        let key = (k, g, (px * 64.) as u32, sub);
        if let Some(x) = self.glyphs.get(&key) {
            return x.clone();
        }
        if self.glyphs.len() > 8000 {
            self.glyphs.clear();
        }
        let res = (|| {
            let face = self.faces[k as usize].as_ref()?;
            let upem = face.ab.units_per_em()?;
            let scale = px * face.ab.height_unscaled() / upem;
            let sf = face.ab.as_scaled(scale);
            let gl = GlyphId(g).with_scale_and_position(sf.scale(), ab_glyph::point(sub as f32 / 4., 0.));
            let o = face.ab.outline_glyph(gl)?;
            let b = o.px_bounds();
            let (w, h) = (b.width() as usize, b.height() as usize);
            let mut cov = vec![0u8; w * h];
            o.draw(|x, y, c| {
                let i = y as usize * w + x as usize;
                if i < cov.len() {
                    cov[i] = (c.min(1.) * 255.) as u8
                }
            });
            Some(Rc::new(Glyph { x: b.min.x as i32, y: b.min.y as i32, w, h, cov }))
        })();
        self.glyphs.insert(key, res.clone());
        res
    }
}
thread_local! { static FONTS: RefCell<Fonts> = RefCell::new(Fonts::new()); }

pub fn measure(s: &str, f: F) -> f32 {
    FONTS.with(|x| x.borrow_mut().shape(s, f).1)
}
/// Shorten with an ellipsis so the string fits `w`.
pub fn fit(s: &str, f: F, w: f32, middle: bool) -> String {
    if measure(s, f) <= w + 0.5 {
        return s.to_string();
    }
    let ch: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0usize, ch.len());
    let make = |n: usize| -> String {
        if middle {
            let a = n.div_ceil(2);
            let b = n / 2;
            ch[..a].iter().collect::<String>() + "…" + ch[ch.len() - b..].iter().collect::<String>().as_str()
        } else {
            ch[..n].iter().collect::<String>().trim_end().to_string() + "…"
        }
    };
    while lo < hi {
        let m = (lo + hi + 1) / 2;
        if measure(&make(m), f) <= w {
            lo = m
        } else {
            hi = m - 1
        }
    }
    make(lo)
}
pub fn wrap(s: &str, f: F, w: f32, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for para in s.lines() {
        let mut cur = String::new();
        for word in para.split(' ') {
            let t = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if measure(&t, f) <= w || cur.is_empty() {
                cur = t
            } else {
                lines.push(std::mem::replace(&mut cur, word.to_string()));
            }
            // break words that are too long on their own
            while measure(&cur, f) > w && cur.chars().count() > 1 && lines.len() < max {
                let ch: Vec<char> = cur.chars().collect();
                let mut n = ch.len();
                while n > 1 && measure(&ch[..n].iter().collect::<String>(), f) > w {
                    n -= 1
                }
                lines.push(ch[..n].iter().collect());
                cur = ch[n..].iter().collect();
            }
        }
        lines.push(cur);
    }
    if lines.len() > max {
        let rest = lines[max - 1..].join(" ");
        lines.truncate(max - 1);
        lines.push(fit(&rest, f, w, false));
    }
    lines
}

// ---------------------------------------------------------------- symbols

static ICONS: include_dir::Dir = include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/icons");
thread_local! { static SYMS: RefCell<HashMap<(String, u32, u32), Option<Rc<Pixmap>>>> = RefCell::new(HashMap::new()); }

/// Rasterised monochrome symbol. A leading `*` fills the shape.
fn symbol(name: &str, px: u32, sw: f32) -> Option<Rc<Pixmap>> {
    let key = (name.to_string(), px, (sw * 100.) as u32);
    SYMS.with(|m| {
        if let Some(v) = m.borrow().get(&key) {
            return v.clone();
        }
        let v = (|| {
            let (fill, n) = match name.strip_prefix('*') {
                Some(n) => (true, n),
                None => (false, name),
            };
            let src = ICONS.get_file(format!("{n}.svg"))?.contents_utf8()?;
            let mut s = src.replace("currentColor", "#fff").replace("stroke-width=\"2\"", &format!("stroke-width=\"{sw}\""));
            if fill {
                s = s.replacen("fill=\"none\"", "fill=\"#fff\"", 1);
            }
            let t = resvg::usvg::Tree::from_str(&s, &resvg::usvg::Options::default()).ok()?;
            let mut p = Pixmap::new(px, px)?;
            let k = px as f32 / 24.;
            resvg::render(&t, Transform::from_scale(k, k), &mut p.as_mut());
            Some(Rc::new(p))
        })();
        if m.borrow().len() > 1500 {
            m.borrow_mut().clear()
        }
        m.borrow_mut().insert(key, v.clone());
        v
    })
}

// ---------------------------------------------------------------- backdrop

/// What is behind the shell, in screen device pixels: a small blurred copy, and the picture itself.
pub struct Backdrop {
    pub x: f32,
    pub y: f32,
    pub ds: f32,
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 3]>,
    /// The picture and its scale, shared with whoever made it; what clear glass shows and bends
    pub full: Option<(Arc<Pixmap>, f32)>,
    pub id: u64,
}
impl Backdrop {
    pub fn new(src: &Arc<Pixmap>, x: f32, y: f32, blur: f32) -> Arc<Backdrop> {
        Self::scaled(src, x, y, blur, 1.)
    }
    /// As `new`, for a source captured at 1/k of screen resolution.
    pub fn scaled(src: &Arc<Pixmap>, x: f32, y: f32, blur: f32, k: f32) -> Arc<Backdrop> {
        static ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let blur = blur / k;
        let ds = if blur < 5. { 2usize } else { 4 };
        let (sw, sh) = (src.width() as usize, src.height() as usize);
        let (w, h) = ((sw / ds).max(1), (sh / ds).max(1));
        let d = src.data();
        let mut px = vec![[0f32; 3]; w * h];
        let rows = |j0: usize, out: &mut [[f32; 3]]| {
            for (j, row) in out.chunks_exact_mut(w).enumerate() {
                let j = j + j0;
                let v1 = (j * ds + ds).min(sh);
                for (i, o) in row.iter_mut().enumerate() {
                    let u1 = (i * ds + ds).min(sw);
                    let mut a = [0u32; 3];
                    for yy in j * ds..v1 {
                        let l = yy * sw * 4;
                        for c in d[l + i * ds * 4..l + u1 * 4].chunks_exact(4) {
                            a[0] += c[0] as u32;
                            a[1] += c[1] as u32;
                            a[2] += c[2] as u32;
                        }
                    }
                    let n = 1. / ((v1 - j * ds) * (u1 - i * ds)).max(1) as f32;
                    *o = [a[0] as f32 * n, a[1] as f32 * n, a[2] as f32 * n];
                }
            }
        };
        let part = h.div_ceil(if w * h > 60_000 { 4 } else { 1 });
        std::thread::scope(|s| {
            let mut parts = px.chunks_mut(part * w).enumerate();
            let first = parts.next();
            for (n, p) in parts {
                let rows = &rows;
                s.spawn(move || rows(n * part, p));
            }
            if let Some((_, p)) = first {
                rows(0, p)
            }
        });
        let rad = (blur / ds as f32).round() as usize;
        if rad > 0 {
            let mut tmp = px.clone();
            for _ in 0..3 {
                boxblur(&px, &mut tmp, w, h, rad, true);
                boxblur(&tmp, &mut px, w, h, rad, false);
            }
        }
        Arc::new(Backdrop { x, y, ds: ds as f32 * k, w, h, px, full: Some((src.clone(), k)), id: ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) })
    }
    /// The unblurred picture.
    #[inline]
    pub fn clear(&self, sx: f32, sy: f32) -> [f32; 3] {
        let Some((p, k)) = &self.full else { return self.sample(sx, sy) };
        let (w, h) = (p.width() as usize, p.height() as usize);
        let fx = ((sx - self.x) / k - 0.5).clamp(0., w as f32 - 1.001);
        let fy = ((sy - self.y) / k - 0.5).clamp(0., h as f32 - 1.001);
        let (x, y) = (fx as usize, fy as usize);
        let (u, v) = (fx - x as f32, fy - y as f32);
        let (x1, y1) = ((x + 1).min(w - 1), (y + 1).min(h - 1));
        let d = p.data();
        let at = |x: usize, y: usize| {
            let i = (y * w + x) * 4;
            [d[i] as f32, d[i + 1] as f32, d[i + 2] as f32]
        };
        let (a, b, c, e) = (at(x, y), at(x1, y), at(x, y1), at(x1, y1));
        let mut o = [0f32; 3];
        for i in 0..3 {
            let t = a[i] + (b[i] - a[i]) * u;
            let l = c[i] + (e[i] - c[i]) * u;
            o[i] = t + (l - t) * v;
        }
        o
    }
    #[inline]
    pub fn sample(&self, sx: f32, sy: f32) -> [f32; 3] {
        let fx = ((sx - self.x) / self.ds - 0.5).clamp(0., self.w as f32 - 1.001);
        let fy = ((sy - self.y) / self.ds - 0.5).clamp(0., self.h as f32 - 1.001);
        let (x, y) = (fx as usize, fy as usize);
        let (u, v) = (fx - x as f32, fy - y as f32);
        let x1 = (x + 1).min(self.w - 1);
        let y1 = (y + 1).min(self.h - 1);
        let (a, b, c, d) =
            (self.px[y * self.w + x], self.px[y * self.w + x1], self.px[y1 * self.w + x], self.px[y1 * self.w + x1]);
        let mut o = [0f32; 3];
        for i in 0..3 {
            let t = a[i] + (b[i] - a[i]) * u;
            let l = c[i] + (d[i] - c[i]) * u;
            o[i] = t + (l - t) * v;
        }
        o
    }
    /// Mean luminance (0..1) under a screen rectangle; used to pick legible menu bar text.
    pub fn luma(&self, x: f32, y: f32, w: f32, h: f32) -> f32 {
        let mut s = 0.;
        for j in 0..4 {
            for i in 0..12 {
                let c = self.sample(x + w * (i as f32 + 0.5) / 12., y + h * (j as f32 + 0.5) / 4.);
                s += (c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114) / 255.;
            }
        }
        s / 48.
    }
}
fn boxblur(src: &[[f32; 3]], dst: &mut [[f32; 3]], w: usize, h: usize, rad: usize, horiz: bool) {
    let (n, m) = if horiz { (w, h) } else { (h, w) };
    let k = 1. / (2 * rad + 1) as f32;
    let at = |i: usize, l: usize| if horiz { l * w + i } else { i * w + l };
    for l in 0..m {
        let mut a = [0f32; 3];
        for i in 0..=2 * rad {
            let p = src[at(i.saturating_sub(rad).min(n - 1), l)];
            for c in 0..3 {
                a[c] += p[c]
            }
        }
        for i in 0..n {
            let o = at(i, l);
            for c in 0..3 {
                dst[o][c] = a[c] * k
            }
            let p = src[at((i + rad + 1).min(n - 1), l)];
            let q = src[at(i.saturating_sub(rad), l)];
            for c in 0..3 {
                a[c] += p[c] - q[c]
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Glass {
    pub tint: Col,
    /// 0 = flat vibrancy, 1 = full Liquid Glass lensing
    pub lens: f32,
    pub rim: f32,
    pub sat: f32,
    /// 0 = clear, 1 = the middle shows only the blurred copy
    pub frost: f32,
}

/// One piece of glass, measured in device pixels.
///
/// Liquid Glass is a slab with a convex, squircle-profile bevel. Inside the bevel the surface
/// tilts outwards, and Snell's law decides how far a view ray lands from where it entered: the
/// edge gathers in whatever lies around it, split slightly into colors, while the flat middle
/// is nearly clear. Light catches the rim facing it and, weaker, the one opposite.
#[derive(Clone, Copy, Debug)]
pub struct Lens {
    pub cx: f32,
    pub cy: f32,
    pub hw: f32,
    pub hh: f32,
    pub rad: f32,
    pub k: f32,
    pub bevel: f32,
    pub depth: f32,
    /// From canvas to screen
    pub off: (f32, f32),
    pub tint: [f32; 4],
    pub lens: f32,
    pub rim: f32,
    pub sat: f32,
    pub frost: f32,
}
impl Lens {
    fn new(bd: &Backdrop, o: R, rad: f32, k: f32, g: Glass, off: (f32, f32)) -> Lens {
        let (hw, hh) = (o.w / 2., o.h / 2.);
        let small = hw.min(hh);
        // Fine detail behind, such as a page of text, would tangle with what is written on the
        // glass. Then the middle turns frosty by itself, and stays clear over a calm picture.
        let mut busy = 0.;
        if g.lens > 0. && g.frost < 1. && bd.full.is_some() {
            let (nx, ny) = (24, 12);
            for i in 0..nx * ny {
                let x = o.x + off.0 + o.w * ((i % nx) as f32 + 0.5) / nx as f32;
                let y = o.y + off.1 + o.h * ((i / nx) as f32 + 0.5) / ny as f32;
                let (a, b) = (bd.clear(x, y), bd.sample(x, y));
                busy += (0..3).map(|c| (a[c] - b[c]).abs()).sum::<f32>() / 765.;
            }
            busy = ((busy / (nx * ny) as f32 - 0.03) / 0.07).clamp(0., 1.);
        }
        Lens {
            cx: o.x + hw,
            cy: o.y + hh,
            hw,
            hh,
            rad: rad.min(small),
            k,
            bevel: (small * 0.70).min(24. * k).max(1.),
            depth: (small * 1.25).min(58. * k) * g.lens,
            off,
            tint: [g.tint.0 as f32, g.tint.1 as f32, g.tint.2 as f32, { let a = g.tint.3 as f32 / 255.; a + (1. - a) * 0.40 * busy }],
            lens: g.lens,
            rim: g.rim,
            sat: g.sat,
            frost: g.frost + (1. - g.frost) * busy,
        }
    }
    /// The surface at distance `d` inside the edge, where it leans towards `n`.
    fn bend(&self, d: f32, n: (f32, f32)) -> Bend {
        let ta = self.tint[3];
        let k = self.k;
        if d >= self.bevel {
            return Bend { n, q: 0., w: self.frost, tk: ta, add: 0., shade: 0. };
        }
        let t = (d / self.bevel).clamp(0., 1.);
        let u = 1. - t;
        // height (1 - u^4)^(1/4) and its slope
        let h = (1. - u * u * u * u).max(1e-4).powf(0.25);
        let m = (u * u * u / (h * h * h)).min(12.);
        // sine and cosine of the ray's angle in air, then in glass, then the tangent of their difference
        let ci = 1. / (1. + m * m).sqrt();
        let si = m * ci;
        let st = si / 1.5;
        let ct = (1. - st * st).sqrt();
        let q = (h * 0.7 + 0.3) * self.depth * ((si * ct - ci * st) / (ci * ct + si * st)).min(1.6);
        let dl = -(n.0 * 0.5 + n.1 * 0.866);
        let line = (1. - (d - 0.1).max(0.) / (1.3 * k)).clamp(0., 1.);
        let bloom = u * u * u;
        let face = dl.max(0.).powf(1.8);
        let back = (-dl).max(0.).powf(2.6);
        // and a faint occlusion just inside, which gives the slab its thickness
        let s = (d - 2.8 * k) / (2.4 * k);
        Bend {
            n,
            q,
            // the bevel is clearer than the body
            w: self.frost * (0.12 + 0.88 * t * t),
            tk: ta * (0.55 + 0.45 * t),
            add: self.rim * (line * (0.20 + 0.76 * face + 0.56 * back) + bloom * (0.20 * face + 0.13 * back)),
            shade: self.rim * self.lens * (-s * s).exp() * (0.05 + 0.08 * (1. - face - back).max(0.)),
        }
    }
    /// How far from the middle the top and bottom edges are straight, so whole rows bend alike.
    fn straight(&self) -> f32 {
        self.hw - self.rad.max(self.bevel) - 2.
    }
    fn at(&self, x: f32, y: f32) -> Bend {
        let (px, py) = (x - self.cx, y - self.cy);
        let edge = (self.lens > 0. || self.rim > 0.) && (self.hw - px.abs() < self.bevel || self.hh - py.abs() < self.bevel);
        let d = if edge { -sdf(px, py, self.hw, self.hh, self.rad) } else { self.bevel };
        if d >= self.bevel {
            return self.bend(d, (0., 0.));
        }
        if px.abs() < self.straight() {
            return self.bend(d, (0., py.signum()));
        }
        let e = 0.75;
        let f = |x, y| sdf(x, y, self.hw, self.hh, self.rad);
        let (nx, ny) = (f(px + e, py) - f(px - e, py), f(px, py + e) - f(px, py - e));
        let l = (nx * nx + ny * ny).sqrt().max(1e-4);
        self.bend(d, (nx / l, ny / l))
    }
    /// The color at a canvas pixel.
    fn mix(&self, bd: &Backdrop, b: &Bend, x: f32, y: f32) -> [f32; 3] {
        let (sx, sy) = (x + self.off.0, y + self.off.1);
        let (nx, ny) = b.n;
        let q = b.q;
        let mut c = if b.w >= 1. {
            bd.sample(sx - nx * q, sy - ny * q)
        } else if q > 0.4 {
            // red bends least, blue most
            [bd.clear(sx - nx * q * 0.93, sy - ny * q * 0.93)[0], bd.clear(sx - nx * q, sy - ny * q)[1], bd.clear(sx - nx * q * 1.08, sy - ny * q * 1.08)[2]]
        } else {
            bd.clear(sx - nx * q, sy - ny * q)
        };
        if b.w > 0.002 && b.w < 1. {
            let f = bd.sample(sx - nx * q, sy - ny * q);
            for i in 0..3 {
                c[i] += (f[i] - c[i]) * b.w
            }
        }
        let l = c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114;
        let mut tk = b.tk;
        // Keep content legible: glass leans further towards its tint when the backdrop fights it
        if self.rim > 0. {
            let bright = self.tint[0] * 0.299 + self.tint[1] * 0.587 + self.tint[2] * 0.114 > 127.5;
            let clash = if bright { 1. - l / 255. } else { l / 255. };
            tk = (tk + (1. - tk) * 0.42 * (clash - 0.45).max(0.)).min(1.);
        }
        // the rim picks up the color of what is beside it
        let glow = if b.add > 0.003 { bd.sample(sx + nx * 22. * self.k, sy + ny * 22. * self.k).map(|v| 255. + (v - 255.) * 0.28) } else { [255.; 3] };
        for i in 0..3 {
            let v = l + (c[i] - l) * self.sat;
            let v = v + (self.tint[i] - v) * tk;
            let v = v * (1. - b.shade);
            c[i] = (v + (glow[i] - v) * b.add).clamp(0., 255.);
        }
        c
    }
}
/// What the glass does at one distance from its edge.
#[derive(Clone, Copy)]
struct Bend {
    n: (f32, f32),
    q: f32,
    w: f32,
    tk: f32,
    add: f32,
    shade: f32,
}

// ---------------------------------------------------------------- canvas

pub struct Canvas {
    pub px: Pixmap,
    pub s: f32,
    /// Device-pixel position of this surface on the screen (for backdrops).
    pub screen: (f32, f32),
    pub(crate) ox: f32,
    pub(crate) oy: f32,
    pub(crate) rec: Option<Box<Rec>>,
    /// Size of a recording canvas that keeps no picture of its own
    pub(crate) lean: Option<(u32, u32)>,
    stack: Vec<(Pixmap, f32, f32, i32, i32, f32)>,
}

fn sdf(px: f32, py: f32, hw: f32, hh: f32, rad: f32) -> f32 {
    let qx = px.abs() - hw + rad;
    let qy = py.abs() - hh + rad;
    (qx.max(0.).powi(2) + qy.max(0.).powi(2)).sqrt() + qx.max(qy).min(0.) - rad
}

pub fn squircle(x: f32, y: f32, w: f32, h: f32, rad: f32) -> Option<Path> {
    let half = w.min(h) / 2.;
    let rad = rad.min(half).max(0.);
    if w <= 0. || h <= 0. {
        return None;
    }
    let mut pb = PathBuilder::new();
    if rad < 0.3 {
        pb.push_rect(Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    // Continuous corners: circular arc blended into the edges.
    let mut sm = 0.6f32;
    if (1. + sm) * rad > half {
        sm = (half / rad - 1.).max(0.);
    }
    let p = (1. + sm) * rad;
    let arc = (90. * (1. - sm)).to_radians();
    let sec = (arc / 2.).sin() * rad * std::f32::consts::SQRT_2;
    let alpha = (90f32.to_radians() - arc) / 2.;
    let p34 = rad * (alpha / 2.).tan();
    let beta = (45. * sm).to_radians();
    let c = p34 * beta.cos();
    let d = c * beta.tan();
    let b = ((p - sec - c - d) / 3.).max(0.);
    let a = 2. * b;
    let k = 4. / 3. * (arc / 4.).tan() * rad;
    // One corner in local space (towards +x along the top edge, turning down), mapped 4 ways.
    let mut corner = |ox: f32, oy: f32, ux: (f32, f32), uy: (f32, f32), first: bool| {
        let m = |px: f32, py: f32| (ox + ux.0 * px + uy.0 * py, oy + ux.1 * px + uy.1 * py);
        let s = m(-p, 0.);
        if first {
            pb.move_to(s.0, s.1)
        } else {
            pb.line_to(s.0, s.1)
        }
        let (e1, e2, e3) = (m(-p + a, 0.), m(-p + a + b, 0.), m(-p + a + b + c, d));
        pb.cubic_to(e1.0, e1.1, e2.0, e2.1, e3.0, e3.1);
        let (sx, sy) = (-p + a + b + c, d);
        let (tx, ty) = (sx + sec, sy + sec);
        let ang = alpha; // tangent angle at arc start
        let (c1, c2) = (
            m(sx + k * ang.cos(), sy + k * ang.sin()),
            m(tx - k * ang.sin(), ty - k * ang.cos()),
        );
        let e = m(tx, ty);
        pb.cubic_to(c1.0, c1.1, c2.0, c2.1, e.0, e.1);
        let (f1, f2, f3) = (m(tx + d, ty + c), m(tx + d, ty + b + c), m(tx + d, ty + a + b + c));
        pb.cubic_to(f1.0, f1.1, f2.0, f2.1, f3.0, f3.1);
    };
    corner(x + w, y, (1., 0.), (0., 1.), true);
    corner(x + w, y + h, (0., 1.), (-1., 0.), false);
    corner(x, y + h, (-1., 0.), (0., -1.), false);
    corner(x, y, (0., -1.), (1., 0.), false);
    pb.close();
    pb.finish()
}

/// Rounds halves the same way on both sides of zero, so moving the origin can't shift a pixel.
#[inline]
fn rnd(v: f32) -> f32 {
    (v + 0.5).floor()
}
impl Canvas {
    pub fn new(w: u32, h: u32, s: f32) -> Canvas {
        Canvas { px: Pixmap::new(w.max(1), h.max(1)).unwrap(), s, screen: (0., 0.), ox: 0., oy: 0., rec: None, lean: None, stack: vec![] }
    }
    /// Copies the picture out as BGRA.
    pub fn bgra(&self, dst: &mut [u32]) {
        self.bgra_in(dst, &[0, 0, self.px.width() as i32, self.px.height() as i32])
    }
    pub fn bgra_in(&self, dst: &mut [u32], b: &[i32; 4]) {
        let w = self.px.width() as usize;
        for y in b[1] as usize..b[3] as usize {
            let (i, j) = (y * w + b[0] as usize, y * w + b[2] as usize);
            for (d, s) in dst[i..j].iter_mut().zip(self.px.data()[i * 4..j * 4].chunks_exact(4)) {
                *d = u32::from_le_bytes([s[2], s[1], s[0], s[3]]);
            }
        }
    }
    pub fn clear(&mut self) {
        if self.rec.is_some() {
            return self.begin();
        }
        self.px.data_mut().fill(0);
    }
    /// Makes logical (x, y) the top-left corner of the surface.
    pub fn origin(&mut self, x: f32, y: f32) {
        self.ox = (x * self.s).round();
        self.oy = (y * self.s).round();
    }
    pub(crate) fn d(&self, q: R) -> R {
        r((q.x * self.s) - self.ox, (q.y * self.s) - self.oy, q.w * self.s, q.h * self.s)
    }
    fn paint(col: Col) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color(col.sk());
        p.anti_alias = true;
        p
    }
    fn path(&mut self, p: &Path, col: Col) {
        self.px.fill_path(p, &Self::paint(col), FillRule::Winding, Transform::identity(), None);
    }
    pub fn rect(&mut self, q: R, col: Col) {
        if col.3 == 0 {
            return;
        }
        if self.rec.is_some() {
            return self.log(Op::Rect(q, col));
        }
        let q = self.d(q);
        if let Some(rr) = Rect::from_xywh(rnd(q.x), rnd(q.y), q.w.round().max(1.), q.h.round().max(1.)) {
            self.px.fill_rect(rr, &Self::paint(col), Transform::identity(), None);
        }
    }
    pub fn rr(&mut self, q: R, rad: f32, col: Col) {
        if col.3 == 0 {
            return;
        }
        if rad <= 0. {
            return self.rect(q, col);
        }
        if self.rec.is_some() {
            return self.log(Op::Rr(q, rad, col));
        }
        let q = self.d(q);
        if let Some(p) = squircle(q.x, q.y, q.w, q.h, rad * self.s) {
            self.path(&p, col);
        }
    }
    /// Rounded on chosen corners only: tl, tr, br, bl.
    pub fn rr4(&mut self, q: R, c: [f32; 4], col: Col) {
        if self.rec.is_some() {
            return self.log(Op::Rr4(q, c, col));
        }
        let q = self.d(q);
        let mut pb = PathBuilder::new();
        let k = 0.5523;
        let c = c.map(|v| v * self.s);
        let (x, y, x2, y2) = (q.x, q.y, q.right(), q.bottom());
        pb.move_to(x + c[0], y);
        pb.line_to(x2 - c[1], y);
        pb.cubic_to(x2 - c[1] * (1. - k), y, x2, y + c[1] * (1. - k), x2, y + c[1]);
        pb.line_to(x2, y2 - c[2]);
        pb.cubic_to(x2, y2 - c[2] * (1. - k), x2 - c[2] * (1. - k), y2, x2 - c[2], y2);
        pb.line_to(x + c[3], y2);
        pb.cubic_to(x + c[3] * (1. - k), y2, x, y2 - c[3] * (1. - k), x, y2 - c[3]);
        pb.line_to(x, y + c[0]);
        pb.cubic_to(x, y + c[0] * (1. - k), x + c[0] * (1. - k), y, x + c[0], y);
        pb.close();
        if let Some(p) = pb.finish() {
            self.path(&p, col)
        }
    }
    pub fn rr_grad(&mut self, q: R, rad: f32, top: Col, bot: Col, diag: bool) {
        if self.rec.is_some() {
            return self.log(Op::Grad(q, rad, top, bot, diag));
        }
        let q = self.d(q);
        let Some(p) = squircle(q.x, q.y, q.w, q.h, rad * self.s) else { return };
        let end = if diag { Point::from_xy(q.right(), q.bottom()) } else { Point::from_xy(q.x, q.bottom()) };
        let sh = LinearGradient::new(
            Point::from_xy(q.x, q.y),
            end,
            vec![GradientStop::new(0., top.sk()), GradientStop::new(1., bot.sk())],
            SpreadMode::Pad,
            Transform::identity(),
        );
        if let Some(shader) = sh {
            let paint = Paint { shader, anti_alias: true, ..Default::default() };
            self.px.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
    pub fn stroke(&mut self, q: R, rad: f32, wd: f32, col: Col) {
        if self.rec.is_some() {
            return self.log(Op::Stroke(q, rad, wd, col));
        }
        let q = self.d(q);
        let w = (wd * self.s).max(0.75);
        let i = w / 2.;
        if let Some(p) = squircle(q.x + i, q.y + i, q.w - w, q.h - w, (rad * self.s - i).max(0.)) {
            self.px.stroke_path(&p, &Self::paint(col), &Stroke { width: w, ..Default::default() }, Transform::identity(), None);
        }
    }
    pub fn line(&mut self, pts: &[(f32, f32)], wd: f32, col: Col) {
        if self.rec.is_some() {
            return self.log(Op::Line(pts.to_vec(), wd, col));
        }
        let mut pb = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            let (x, y) = (p.0 * self.s - self.ox, p.1 * self.s - self.oy);
            if i == 0 {
                pb.move_to(x, y)
            } else {
                pb.line_to(x, y)
            }
        }
        if let Some(p) = pb.finish() {
            let st = Stroke { width: wd * self.s, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
            self.px.stroke_path(&p, &Self::paint(col), &st, Transform::identity(), None);
        }
    }
    pub fn poly(&mut self, pts: &[(f32, f32)], col: Col) {
        if self.rec.is_some() {
            return self.log(Op::Poly(pts.to_vec(), col));
        }
        let mut pb = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            let (x, y) = (p.0 * self.s - self.ox, p.1 * self.s - self.oy);
            if i == 0 {
                pb.move_to(x, y)
            } else {
                pb.line_to(x, y)
            }
        }
        pb.close();
        if let Some(p) = pb.finish() {
            self.path(&p, col)
        }
    }
    pub fn circle(&mut self, cx: f32, cy: f32, rad: f32, col: Col) {
        if self.rec.is_some() {
            return self.log(Op::Circle(cx, cy, rad, col));
        }
        if let Some(p) = PathBuilder::from_circle(cx * self.s - self.ox, cy * self.s - self.oy, rad * self.s) {
            self.path(&p, col)
        }
    }
    pub fn ring(&mut self, cx: f32, cy: f32, rad: f32, wd: f32, col: Col) {
        if self.rec.is_some() {
            return self.log(Op::Ring(cx, cy, rad, wd, col));
        }
        if let Some(p) = PathBuilder::from_circle(cx * self.s - self.ox, cy * self.s - self.oy, rad * self.s) {
            self.px.stroke_path(&p, &Self::paint(col), &Stroke { width: wd * self.s, ..Default::default() }, Transform::identity(), None);
        }
    }
    /// Arc from a0 to a1 (radians, clockwise from +x).
    pub fn arc(&mut self, cx: f32, cy: f32, rad: f32, a0: f32, a1: f32, wd: f32, col: Col) {
        let n = 24;
        let v: Vec<_> = (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                (cx + rad * a.cos(), cy + rad * a.sin())
            })
            .collect();
        self.line(&v, wd, col)
    }

    pub fn image(&mut self, p: &impl Pic, q: R, op: f32) {
        self.image_rr(p, q, 0., op)
    }
    /// Draws `p` stretched into q, clipped to a continuous-corner rect.
    pub fn image_rr(&mut self, p: &impl Pic, q: R, rad: f32, op: f32) {
        if self.rec.is_some() {
            if op > 0.004 && q.w > 0. && q.h > 0. {
                self.log(Op::Image(p.keep(), q, rad, op))
            }
            return;
        }
        self.image_px(p.pic(), q, rad, op)
    }
    pub(crate) fn image_px(&mut self, p: &Pixmap, q: R, rad: f32, op: f32) {
        if op <= 0.004 || q.w <= 0. || q.h <= 0. {
            return;
        }
        let q = self.d(q);
        let (sx, sy) = (q.w / p.width() as f32, q.h / p.height() as f32);
        // Large reductions alias with bilinear sampling, so halve first.
        if sx < 0.5 && sy < 0.5 && p.width() > 4 && p.height() > 4 {
            let half = halve(p);
            let back = r((q.x + self.ox) / self.s, (q.y + self.oy) / self.s, q.w / self.s, q.h / self.s);
            return self.image_px(&half, back, rad, op);
        }
        let Some(path) = squircle(q.x, q.y, q.w, q.h, rad * self.s) else { return };
        let exact = (sx - 1.).abs() < 1e-3 && (sy - 1.).abs() < 1e-3;
        let (tx, ty) = if exact { (rnd(q.x), rnd(q.y)) } else { (q.x, q.y) };
        let paint = Paint {
            shader: Pattern::new(
                p.as_ref(),
                SpreadMode::Pad,
                if exact { FilterQuality::Nearest } else { FilterQuality::Bilinear },
                op.min(1.),
                Transform::from_row(sx, 0., 0., sy, tx, ty),
            ),
            anti_alias: true,
            ..Default::default()
        };
        self.px.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
    /// Aspect-fill.
    pub fn cover(&mut self, p: &impl Pic, q: R, rad: f32) {
        if self.rec.is_some() {
            return self.log(Op::Cover(p.keep(), q, rad));
        }
        self.cover_px(p.pic(), q, rad)
    }
    pub(crate) fn cover_px(&mut self, p: &Pixmap, q: R, rad: f32) {
        let (pw, ph) = (p.width() as f32, p.height() as f32);
        let k = (q.w / pw).max(q.h / ph) * self.s;
        let d = self.d(q);
        if k < 0.5 {
            return self.cover_px(&halve(p), q, rad);
        }
        let Some(path) = squircle(d.x, d.y, d.w, d.h, rad * self.s) else { return };
        let t = Transform::from_row(k, 0., 0., k, d.x + (d.w - pw * k) / 2., d.y + (d.h - ph * k) / 2.);
        let paint = Paint {
            shader: Pattern::new(p.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1., t),
            anti_alias: true,
            ..Default::default()
        };
        self.px.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
    /// Aspect-fit; returns the drawn rect.
    pub fn contain(&mut self, p: &impl Pic, q: R, rad: f32) -> R {
        let (pw, ph) = (p.pic().width() as f32, p.pic().height() as f32);
        let k = (q.w / pw).min(q.h / ph).min(1.5);
        let o = R::center(q.cx(), q.cy(), pw * k, ph * k);
        self.image_rr(p, o, rad, 1.);
        o
    }

    pub fn sym(&mut self, name: &str, cx: f32, cy: f32, size: f32, col: Col) {
        self.sym_w(name, cx, cy, size, col, 2.)
    }
    pub fn sym_w(&mut self, name: &str, cx: f32, cy: f32, size: f32, col: Col, sw: f32) {
        if self.rec.is_some() {
            return self.log(Op::Sym(name.into(), cx, cy, size, col, sw));
        }
        let px = (size * self.s).round().max(1.) as u32;
        let Some(p) = symbol(name, px, sw) else { return };
        let x = rnd(cx * self.s - self.ox - px as f32 / 2.) as i32;
        let y = rnd(cy * self.s - self.oy - px as f32 / 2.) as i32;
        let d = p.data();
        blend_mask(&mut self.px, x, y, px as usize, px as usize, col, |i| d[i * 4 + 3]);
    }

    pub fn text(&mut self, q: R, s: &str, f: F, col: Col, al: Al) -> f32 {
        let t = fit(s, f, q.w, false);
        let w = measure(&t, f);
        let x = match al {
            Al::L => q.x,
            Al::C => q.x + (q.w - w) / 2.,
            Al::Rt => q.right() - w,
        };
        self.text_at(x, q.cy() + f.0 * 0.364, &t, f, col);
        w
    }
    /// Draws at a baseline without truncation.
    pub fn text_at(&mut self, x: f32, y: f32, s: &str, f: F, col: Col) {
        if col.3 == 0 || s.is_empty() {
            return;
        }
        if self.rec.is_some() {
            return self.log(Op::Text(x, y, s.into(), f, col));
        }
        let k = self.s;
        let by = rnd(y * k - self.oy);
        let bx = x * k - self.ox;
        let ph = self.px.height() as f32;
        if by < -60. * k || by > ph + 60. * k {
            return;
        }
        FONTS.with(|fo| {
            let mut fo = fo.borrow_mut();
            let run = fo.shape(s, f);
            for &(face, g, gx, gy) in &run.0 {
                let px = bx + gx * k;
                let base = px.floor();
                let sub = ((px - base) * 4.) as u8;
                if let Some(gl) = fo.glyph(face, g, f.0 * k, sub.min(3)) {
                    let cov = &gl.cov;
                    blend_mask(&mut self.px, base as i32 + gl.x, (by + gy * k).floor() as i32 + gl.y, gl.w, gl.h, col, |i| cov[i]);
                }
            }
        })
    }
    pub fn para(&mut self, q: R, s: &str, f: F, col: Col, lh: f32, max: usize, al: Al) -> f32 {
        let l = wrap(s, f, q.w, max);
        for (i, t) in l.iter().enumerate() {
            self.text(r(q.x, q.y + i as f32 * lh, q.w, lh), t, f, col, al);
        }
        l.len() as f32 * lh
    }

    /// Soft drop shadow drawn only outside the shape, so translucent shapes stay clean.
    pub fn shadow(&mut self, q: R, rad: f32, blur: f32, dy: f32, col: Col) {
        if self.rec.is_some() {
            return self.log(Op::Shadow(q, rad, blur, dy, col));
        }
        let o = self.d(q);
        let k = self.s;
        let (sg, rad, dy) = (blur * k / 2., rad * k, dy * k);
        let ext = sg * 2.6;
        let (pw, ph) = (self.px.width() as i32, self.px.height() as i32);
        let x0 = ((o.x - ext) as i32).max(0);
        let x1 = ((o.right() + ext) as i32 + 1).min(pw);
        let y0 = ((o.y - ext + dy) as i32).max(0);
        let y1 = ((o.bottom() + ext + dy) as i32 + 1).min(ph);
        let (hw, hh) = (o.w / 2., o.h / 2.);
        let (cx, cy) = (o.x + hw, o.y + hh);
        let lut: Vec<f32> = (0..=256)
            .map(|i| {
                let t = (i as f32 / 256. * 2. - 1.) * 2.6;
                0.5 - 0.5 * erf(t / std::f32::consts::SQRT_2)
            })
            .collect();
        let srad = (rad + sg * 0.7).min(hw.min(hh));
        let safe = rad.max(2.) * 0.35;
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let data = self.px.pixels_mut();
        bands(&mut data[(y0 * pw) as usize..(y1 * pw) as usize], pw as usize, (x1 - x0) as usize / 3, |row, data| {
            let y = y0 + row as i32;
            let py = y as f32 + 0.5 - cy;
            let mut x = x0;
            while x < x1 {
                let px = x as f32 + 0.5 - cx;
                // skip the solid interior quickly
                if py.abs() < hh - rad.max(1.) && px.abs() < hw - 1. {
                    x = ((cx + hw - 1.) as i32).max(x + 1);
                    continue;
                }
                if py.abs() < hh - safe && px.abs() < hw - rad.max(1.) {
                    x = ((cx + hw - rad.max(1.)) as i32).max(x + 1);
                    continue;
                }
                let inside = (-sdf(px, py, hw, hh, rad) + 0.5).clamp(0., 1.);
                if inside < 1. {
                    let ds = sdf(px, py - dy, hw, hh, srad) / sg;
                    let t = ((ds / 2.6 + 1.) * 128.).clamp(0., 256.);
                    let a = lut[t as usize] * (col.3 as f32 / 255.) * (1. - inside);
                    if a > 0.002 {
                        let i = x as usize;
                        data[i] = over(data[i], col, a);
                    }
                }
                x += 1;
            }
        });
    }

    /// Glass / vibrancy panel sampled from the backdrop.
    pub fn glass(&mut self, q: R, rad: f32, bd: &Arc<Backdrop>, g: Glass) {
        if self.rec.is_some() {
            return self.log(Op::Glass(q, rad, bd.clone(), g));
        }
        let o = self.d(q);
        let (pw, ph) = (self.px.width() as i32, self.px.height() as i32);
        let bx0 = (o.x.floor() as i32).max(0);
        let by0 = (o.y.floor() as i32).max(0);
        let bx1 = (o.right().ceil() as i32).min(pw);
        let by1 = (o.bottom().ceil() as i32).min(ph);
        if bx1 <= bx0 || by1 <= by0 {
            return;
        }
        let p = Lens::new(bd, o, rad * self.s, self.s, g, (self.screen.0 + self.ox, self.screen.1 + self.oy));
        // Coverage comes from the real squircle path so the edge matches strokes and fills.
        let (mw, mh) = ((bx1 - bx0) as u32, (by1 - by0) as u32);
        let Some(mut mask) = Mask::new(mw, mh) else { return };
        if let Some(q) = squircle(o.x - bx0 as f32, o.y - by0 as f32, o.w, o.h, p.rad) {
            mask.fill_path(&q, FillRule::Winding, true, Transform::identity());
        }
        let md = mask.data();
        let data = self.px.pixels_mut();
        bands(&mut data[(by0 * pw) as usize..(by1 * pw) as usize], pw as usize, mw as usize, |row, data| {
            let y = (by0 + row as i32) as f32 + 0.5;
            // along the straight part of an edge every pixel of a row bends the same way
            let span = p.straight();
            let same = (span > 0.).then(|| p.at(p.cx, y));
            for i in 0..mw as usize {
                let at = row * mw as usize + i;
                let cov = md[at];
                if cov == 0 {
                    continue;
                }
                let x = bx0 as usize + i;
                let fx = x as f32 + 0.5;
                let b = match &same {
                    Some(b) if (fx - p.cx).abs() < span => *b,
                    _ => p.at(fx, y),
                };
                let c = p.mix(bd, &b, fx, y);
                let c = Col((c[0] + 0.5) as u8, (c[1] + 0.5) as u8, (c[2] + 0.5) as u8, 255);
                data[x] = over(data[x], c, cov as f32 / 255.);
            }
        });
    }

    /// Redirects drawing into an offscreen layer clipped to `q`.
    pub fn push(&mut self, q: R, alpha: f32) {
        if self.rec.is_some() {
            return self.log(Op::Push { q, alpha, end: 0, crop: true });
        }
        self.push_layer(q, alpha, false)
    }
    /// `crop` leaves out whatever falls outside the current target.
    pub(crate) fn push_layer(&mut self, q: R, alpha: f32, crop: bool) {
        let d = self.d(q);
        let (mut x, mut y) = (rnd(d.x) as i32, rnd(d.y) as i32);
        let (mut x1, mut y1) = (rnd(d.right()) as i32, rnd(d.bottom()) as i32);
        if crop {
            x = x.max(0);
            y = y.max(0);
            x1 = x1.min(self.px.width() as i32);
            y1 = y1.min(self.px.height() as i32);
        }
        let np = Pixmap::new((x1 - x).clamp(1, 8192) as u32, (y1 - y).clamp(1, 8192) as u32).unwrap();
        let old = std::mem::replace(&mut self.px, np);
        self.stack.push((old, self.ox, self.oy, x, y, alpha));
        self.ox += x as f32;
        self.oy += y as f32;
    }
    pub fn pop(&mut self) {
        if self.rec.is_some() {
            return self.log(Op::Pop);
        }
        if let Some((old, ox, oy, x, y, a)) = self.stack.pop() {
            let l = std::mem::replace(&mut self.px, old);
            self.ox = ox;
            self.oy = oy;
            let pp = PixmapPaint { opacity: a.clamp(0., 1.), ..Default::default() };
            self.px.draw_pixmap(x, y, l.as_ref(), &pp, Transform::identity(), None);
        }
    }
    /// Pops a layer and composites it scaled about a logical point.
    pub fn pop_scaled(&mut self, k: f32, cx: f32, cy: f32) {
        if self.rec.is_some() {
            return self.log(Op::PopScaled(k, cx, cy));
        }
        if let Some((old, ox, oy, x, y, a)) = self.stack.pop() {
            let l = std::mem::replace(&mut self.px, old);
            self.ox = ox;
            self.oy = oy;
            let (px, py) = (cx * self.s - ox, cy * self.s - oy);
            let t = Transform::from_row(k, 0., 0., k, px - px * k, py - py * k);
            let pp = PixmapPaint { opacity: a.clamp(0., 1.), quality: FilterQuality::Bilinear, ..Default::default() };
            self.px.draw_pixmap(x, y, l.as_ref(), &pp, t, None);
        }
    }
    /// Clears everything outside the rounded rect (used to round whole windows).
    pub fn clip_window(&mut self, q: R, rad: f32) {
        if self.rec.is_some() {
            return self.log(Op::Clip(q, rad));
        }
        let d = self.d(q);
        if let (Some(mut m), Some(p)) = (Mask::new(self.px.width(), self.px.height()), squircle(d.x, d.y, d.w, d.h, rad * self.s)) {
            m.fill_path(&p, FillRule::Winding, true, Transform::identity());
            self.px.apply_mask(&m);
        }
    }
}

/// Runs `f(row, pixels)` for every row, on several cores when there is enough to do.
fn bands(data: &mut [PremultipliedColorU8], stride: usize, w: usize, f: impl Fn(usize, &mut [PremultipliedColorU8]) + Sync) {
    use std::sync::OnceLock;
    static N: OnceLock<usize> = OnceLock::new();
    let rows = data.len() / stride;
    let n = (*N.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get().min(8)))).min(w * rows / 24_000).max(1);
    if n == 1 {
        for (y, r) in data.chunks_exact_mut(stride).enumerate() {
            f(y, r)
        }
        return;
    }
    // small slices handed out in turn, so no core waits on a heavy one
    let step = rows.div_ceil(n * 3).max(1);
    let jobs = std::sync::Mutex::new(data.chunks_mut(step * stride).enumerate());
    let work = || loop {
        let Some((i, part)) = jobs.lock().unwrap().next() else { break };
        for (y, r) in part.chunks_exact_mut(stride).enumerate() {
            f(i * step + y, r)
        }
    };
    std::thread::scope(|s| {
        for _ in 1..n {
            s.spawn(work);
        }
        work()
    });
}
#[inline]
fn over(d: PremultipliedColorU8, c: Col, a: f32) -> PremultipliedColorU8 {
    let ia = 1. - a;
    let m = |s: u8, d: u8| (s as f32 * a + d as f32 * ia + 0.5) as u8;
    let na = (255. * a + d.alpha() as f32 * ia + 0.5).min(255.) as u8;
    PremultipliedColorU8::from_rgba(m(c.0, d.red()).min(na), m(c.1, d.green()).min(na), m(c.2, d.blue()).min(na), na).unwrap_or(d)
}
fn blend_mask(px: &mut Pixmap, x: i32, y: i32, w: usize, h: usize, col: Col, m: impl Fn(usize) -> u8) {
    let (pw, ph) = (px.width() as i32, px.height() as i32);
    let ca = col.3 as u32;
    let (cr, cg, cb) = (col.0 as u32, col.1 as u32, col.2 as u32);
    let data = px.data_mut();
    for j in (-y).max(0)..(h as i32).min(ph - y) {
        let yy = y + j;
        for i in (-x).max(0)..(w as i32).min(pw - x) {
            let xx = x + i;
            let a = m(j as usize * w + i as usize) as u32;
            if a == 0 {
                continue;
            }
            let a = a * ca / 255;
            let ia = 255 - a;
            let o = ((yy * pw + xx) * 4) as usize;
            let p = &mut data[o..o + 4];
            p[0] = ((cr * a + p[0] as u32 * ia + 127) / 255) as u8;
            p[1] = ((cg * a + p[1] as u32 * ia + 127) / 255) as u8;
            p[2] = ((cb * a + p[2] as u32 * ia + 127) / 255) as u8;
            p[3] = ((255 * a + p[3] as u32 * ia + 127) / 255) as u8;
        }
    }
}
pub fn halve(p: &Pixmap) -> Pixmap {
    let (w, h) = ((p.width() / 2).max(1), (p.height() / 2).max(1));
    let mut o = Pixmap::new(w, h).unwrap();
    let sw = p.width() as usize;
    let s = p.data();
    let d = o.data_mut();
    for y in 0..h as usize {
        for x in 0..w as usize {
            let a = (y * 2 * sw + x * 2) * 4;
            let b = a + if x * 2 + 1 < sw { 4 } else { 0 };
            let dn = if (y * 2 + 1) < p.height() as usize { sw * 4 } else { 0 };
            for c in 0..4 {
                d[(y * w as usize + x) * 4 + c] =
                    ((s[a + c] as u32 + s[b + c] as u32 + s[a + dn + c] as u32 + s[b + dn + c] as u32 + 2) / 4) as u8;
            }
        }
    }
    o
}
fn erf(x: f32) -> f32 {
    let t = 1. / (1. + 0.3275911 * x.abs());
    let y = 1. - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * (-x * x).exp();
    if x < 0. {
        -y
    } else {
        y
    }
}
/// Decode common image formats into a premultiplied pixmap, limited to `max` pixels on the long side.
pub fn decode(bytes: &[u8], max: u32) -> Option<Pixmap> {
    let mut rd = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(512 << 20);
    rd.limits(lim);
    let mut im = rd.decode().ok()?;
    if im.width().max(im.height()) > max {
        im = im.thumbnail(max, max);
    }
    let im = im.to_rgba8();
    from_rgba(im.width(), im.height(), im.as_raw())
}
/// Halves until the long side is within `max`.
pub fn shrink(mut p: Pixmap, max: u32) -> Pixmap {
    while p.width().max(p.height()) >= max.saturating_mul(2) {
        p = halve(&p)
    }
    let m = p.width().max(p.height());
    if m > max {
        let k = max as f32 / m as f32;
        let (w, h) = (((p.width() as f32 * k) as u32).max(1), ((p.height() as f32 * k) as u32).max(1));
        let mut c = Canvas::new(w, h, 1.);
        c.image(&p, r(0., 0., w as f32, h as f32), 1.);
        return c.px;
    }
    p
}
pub fn from_rgba(w: u32, h: u32, d: &[u8]) -> Option<Pixmap> {
    let mut p = Pixmap::new(w, h)?;
    for (o, s) in p.data_mut().chunks_exact_mut(4).zip(d.chunks_exact(4)) {
        let a = s[3] as u32;
        for i in 0..3 {
            o[i] = ((s[i] as u32 * a + 127) / 255) as u8
        }
        o[3] = s[3];
    }
    Some(p)
}
