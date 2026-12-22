//! A small immediate-mode toolkit: every frame is described anew and only what changed is painted.
use crate::gfx::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Esc,
    Tab,
    Back,
    Del,
    Home,
    End,
    /// With Ctrl
    Cmd(char),
}
#[derive(Default, Clone)]
pub struct Input {
    pub mouse: (f32, f32),
    pub inside: bool,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub dbl: bool,
    pub right: bool,
    pub middle: bool,
    pub wheel: f32,
    pub keys: Vec<Key>,
    pub text: String,
    pub shift: bool,
    pub ctrl: bool,
}
impl Input {
    pub fn end(&mut self) {
        self.pressed = false;
        self.released = false;
        self.dbl = false;
        self.right = false;
        self.middle = false;
        self.wheel = 0.;
        self.keys.clear();
        self.text.clear();
    }
}
#[derive(Default)]
pub struct Mem {
    pub anim: HashMap<u64, f32>,
    pub scroll: HashMap<u64, (f32, f32)>,
    pub active: u64,
    pub focus: u64,
    pub caret: usize,
    /// Other end of the selection
    pub mark: usize,
    pub press_at: (f32, f32),
    pub animating: bool,
    pub blink: bool,
    pub cursor_text: bool,
}
#[derive(Clone)]
pub struct Theme {
    pub dark: bool,
    pub bar: Col,
    pub page: Col,
    pub text: Col,
    pub dim: Col,
    pub faint: Col,
    pub field: Col,
    pub hover: Col,
    pub press: Col,
    pub line: Col,
    pub strip: Col,
    pub card: Col,
    pub group: Col,
    pub blue: Col,
    pub off: Col,
    pub pop: Glass,
    pub tile: Glass,
    pub skin: Skin,
}
/// What sets one style apart from another.
#[derive(Clone, Copy, PartialEq)]
pub struct Skin {
    /// Corners of the address field and of tabs
    pub field: f32,
    pub tab: f32,
    /// Diameter of the window buttons
    pub lights: f32,
    /// Clear, bending glass rather than frosted
    pub glass: bool,
    /// Panels in one plain color
    pub lite: bool,
    pub scene: u8,
}
impl Skin {
    pub fn new(s: crate::model::Style) -> Skin {
        use crate::model::Style::*;
        match s {
            Match | GoldenGate => Skin { field: 17., tab: 13., lights: 14., glass: true, lite: false, scene: 0 },
            Tahoe => Skin { field: 17., tab: 13., lights: 14., glass: true, lite: false, scene: 1 },
            Sequoia => Skin { field: 9., tab: 8., lights: 12., glass: false, lite: false, scene: 2 },
            Sonoma => Skin { field: 8., tab: 7., lights: 12., glass: false, lite: false, scene: 3 },
            Ventura => Skin { field: 7., tab: 6., lights: 12., glass: false, lite: false, scene: 4 },
        }
    }
}
impl Theme {
    pub fn new(dark: bool, private: bool, skin: Skin) -> Theme {
        let d = |a: u32, b: u32| rgb(if dark { b } else { a });
        let t = if dark { Col::WHITE } else { Col::BLACK };
        Theme {
            dark,
            bar: if private { rgb(0x2a2336) } else { d(0xf6f6f8, 0x2c2c30) },
            page: if private { rgb(0x17131f) } else { d(0xffffff, 0x1c1c1f) },
            text: d(0x1d1d1f, 0xf4f4f6),
            dim: d(0x6e6e73, 0xa6a6ad),
            faint: d(0xa3a3a9, 0x74747b),
            field: if private { rgb(0x3d3350) } else { d(0xe8e8ec, 0x414147) },
            hover: t.a(if dark { 0.09 } else { 0.055 }),
            press: t.a(if dark { 0.16 } else { 0.11 }),
            line: t.a(if dark { 0.12 } else { 0.10 }),
            strip: if private { rgb(0x211b2c) } else { d(0xe9e9ed, 0x232326) },
            card: if private { rgb(0x4d4265) } else { d(0xffffff, 0x4a4a50) },
            group: t.a(if dark { 0.055 } else { 0.035 }),
            blue: if private { rgb(0xa78bfa) } else { d(0x0a7aff, 0x2e8fff) },
            off: d(0xd2d2d4, 0x5a5a5c),
            pop: Glass { tint: d(0xffffff, 0x26262b).a(if dark { 0.74 } else { 0.76 }), lens: if skin.glass { 0.42 } else { 0. }, rim: if skin.glass { 0.9 } else { 0.35 }, sat: 1.35, frost: 1. },
            tile: if skin.glass { Glass { tint: d(0xffffff, 0x26262b).a(if dark { 0.34 } else { 0.36 }), lens: 0.8, rim: 1., sat: 1.3, frost: 1. } } else { Glass { tint: d(0xffffff, 0x26262b).a(if dark { 0.46 } else { 0.52 }), lens: 0., rim: 0.35, sat: 1.4, frost: 1. } },
            skin,
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct Resp {
    pub hover: bool,
    pub held: bool,
    pub clicked: bool,
    pub right: bool,
    pub middle: bool,
    pub down: bool,
    pub dbl: bool,
}
pub fn hid(s: &str, n: usize) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ (n as u64).wrapping_mul(0x9E3779B97F4A7C15);
    for b in s.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3)
    }
    h | 1
}
pub struct Ui<'a> {
    pub c: &'a mut Canvas,
    pub i: &'a Input,
    pub m: &'a mut Mem,
    pub th: Theme,
    pub dt: f32,
    pub bd: Arc<Backdrop>,
    /// Clears what is underneath of the pointer while something floats on top
    pub shut: bool,
    pub calm: bool,
    /// Leaves a press to whoever draws next
    pub hold: bool,
    pub clip: Vec<R>,
    /// Text for the clipboard, and the clipboard's own
    pub copy: Option<String>,
    pub paste: &'a dyn Fn() -> Option<String>,
}
impl<'a> Ui<'a> {
    pub fn new(c: &'a mut Canvas, i: &'a Input, m: &'a mut Mem, th: Theme, dt: f32, bd: Arc<Backdrop>, paste: &'a dyn Fn() -> Option<String>) -> Ui<'a> {
        m.animating = false;
        m.blink = false;
        m.cursor_text = false;
        if i.pressed {
            m.press_at = i.mouse
        }
        Ui { c, i, m, th, dt, bd, shut: false, calm: false, hold: false, clip: vec![], copy: None, paste }
    }
    pub fn finish(self) -> Option<String> {
        if !self.i.down && !self.hold {
            self.m.active = 0
        }
        self.copy
    }
    pub fn over(&self, q: R) -> bool {
        !self.shut && self.i.inside && q.has(self.i.mouse) && self.clip.last().map_or(true, |c| c.has(self.i.mouse))
    }
    pub fn click(&mut self, id: u64, q: R) -> Resp {
        let over = self.over(q);
        let hover = over && (self.m.active == 0 || self.m.active == id);
        let down = hover && self.i.pressed;
        if down {
            self.m.active = id
        }
        Resp { hover, held: self.m.active == id && over && self.i.down, clicked: over && self.i.released && self.m.active == id, right: hover && self.i.right, middle: hover && self.i.middle, down, dbl: hover && self.i.dbl }
    }
    pub fn anim(&mut self, id: u64, to: f32, rate: f32) -> f32 {
        self.anim_from(id, to, to, rate)
    }
    pub fn anim_from(&mut self, id: u64, from: f32, to: f32, rate: f32) -> f32 {
        let v = self.m.anim.entry(id).or_insert(from);
        if self.calm {
            *v = to
        }
        *v += (to - *v) * (1. - (-rate * self.dt).exp());
        if (to - *v).abs() < 0.002 {
            *v = to
        } else {
            self.m.animating = true
        }
        *v
    }
    pub fn clip_push(&mut self, q: R) {
        let q = self.clip.last().map_or(q, |c| c.isect(q));
        self.clip.push(q);
        self.c.push(q, 1.);
    }
    pub fn clip_pop(&mut self) {
        self.clip.pop();
        self.c.pop();
    }
    /// A floating panel: shadow, then glass.
    pub fn panel(&mut self, q: R, rad: f32, g: Glass) {
        let s = Col::BLACK.a(if self.th.dark { 0.50 } else { 0.24 });
        if self.th.skin.lite {
            self.c.shadow(q, rad, 18., 6., s);
            self.c.rr(q, rad, self.th.bar);
            return self.c.stroke(q.inset(0.25), rad, 0.5, self.th.line);
        }
        self.c.shadow(q, rad, 36., 12., s);
        self.c.shadow(q, rad, 3., 0.5, s.a(0.5));
        let bd = self.bd.clone();
        self.c.glass(q, rad, &bd, g);
    }
    /// An icon that acts as a button.
    pub fn icon(&mut self, id: u64, q: R, sym: &str, on: bool, enabled: bool) -> bool {
        let e = if enabled { self.click(id, q) } else { Resp::default() };
        let t = self.anim(id ^ 0x55, e.hover as u8 as f32, 18.);
        if t > 0.01 {
            let c = if e.held { self.th.press } else { self.th.hover };
            self.c.rr(q, q.h / 2., c.a(t))
        }
        let col = if on { self.th.blue } else { self.th.text.a(if enabled { 0.72 } else { 0.24 }) };
        let k = if e.held { 0.92 } else { 1. };
        self.c.sym(sym, q.cx(), q.cy(), 17. * k, col);
        e.clicked
    }
    pub fn button(&mut self, id: u64, q: R, label: &str, main: bool) -> bool {
        let e = self.click(id, q);
        let c = if main { self.th.blue } else { self.th.press };
        self.c.rr(q, q.h / 2., if e.held { c.mix(Col::BLACK, 0.14) } else if e.hover { c.mix(if main { Col::WHITE } else { self.th.text }, 0.10) } else { c });
        self.c.text(q, label, F(12.5, MED), if main { Col::WHITE } else { self.th.text }, Al::C);
        e.clicked
    }
    pub fn toggle(&mut self, id: u64, x: f32, cy: f32, on: bool) -> bool {
        let q = R::center(x - 20., cy, 40., 24.);
        let e = self.click(id, q);
        let t = self.anim(id ^ 0x77, on as u8 as f32, 16.);
        self.c.rr(q, 12., self.th.press.mix(self.th.blue, t).a(1.));
        self.c.rr(q, 12., self.th.off.a(1. - t));
        self.c.rr(q, 12., self.th.blue.a(t));
        let k = R::center(q.x + 12. + 16. * t, cy, 20., 20.);
        self.c.shadow(k, 10., 4., 1., Col::BLACK.a(0.25));
        self.c.rr(k, 10., Col::WHITE);
        e.clicked
    }
    /// A row of choices with a sliding knob. Returns a new choice.
    pub fn seg(&mut self, id: u64, q: R, names: &[&str], at: usize) -> Option<usize> {
        self.c.rr(q, q.h / 2., self.th.hover.a(1.));
        let w = (q.w - 6.) / names.len() as f32;
        let t = self.anim(id, at as f32, 16.);
        let k = r(q.x + 3. + w * t, q.y + 3., w, q.h - 6.);
        self.c.shadow(k, k.h / 2., 5., 1.5, Col::BLACK.a(0.18));
        self.c.rr(k, k.h / 2., self.th.card);
        let mut out = None;
        for (i, n) in names.iter().enumerate() {
            let b = r(q.x + 3. + w * i as f32, q.y, w, q.h);
            if self.click(id ^ (i as u64 + 1) << 8, b).clicked && i != at {
                out = Some(i)
            }
            self.c.text(b, n, F(12.5, if i == at { SEMI } else { REG }), self.th.text, Al::C);
        }
        out
    }
    /// Scrolls `q`, whose content is `tall`. Call before drawing it; returns how far down it is.
    pub fn scroll(&mut self, id: u64, q: R, tall: f32) -> f32 {
        let max = (tall - q.h).max(0.);
        let over = self.over(q);
        let w = self.i.wheel;
        let s = self.m.scroll.entry(id).or_default();
        if over && w != 0. {
            s.1 -= w
        }
        s.1 = s.1.clamp(0., max);
        s.0 += (s.1 - s.0) * (1. - (-22. * self.dt).exp());
        if (s.1 - s.0).abs() < 0.3 {
            s.0 = s.1
        } else {
            self.m.animating = true
        }
        s.0 = s.0.clamp(0., max);
        s.0
    }
    pub fn bar(&mut self, id: u64, q: R, tall: f32) {
        if tall <= q.h + 1. {
            return;
        }
        let at = self.m.scroll.get(&id).map_or(0., |s| s.0);
        let h = (q.h * q.h / tall).max(28.);
        let y = q.y + (q.h - h) * at / (tall - q.h);
        self.c.rr(r(q.right() - 8., y + 2., 5., h - 4.), 2.5, self.th.text.a(0.22));
    }
    /// One line of text you can edit. Returns (changed, Enter).
    pub fn field(&mut self, id: u64, q: R, s: &mut String, hint: &str, f: F) -> (bool, bool) {
        let e = self.click(id, q);
        if e.hover {
            self.m.cursor_text = true
        }
        let mut ch: Vec<char> = s.chars().collect();
        let foc = self.m.focus == id;
        self.m.caret = if foc { self.m.caret.min(ch.len()) } else { self.m.caret };
        self.m.mark = if foc { self.m.mark.min(ch.len()) } else { self.m.mark };
        let wide = |ch: &[char], n: usize| measure(&ch[..n.min(ch.len())].iter().collect::<String>(), f);
        let shift = if foc { (wide(&ch, self.m.caret) - q.w + 6.).max(0.) } else { 0. };
        let at = |x: f32, ch: &[char]| {
            let mut n = 0;
            while n < ch.len() && q.x - shift + (wide(ch, n) + wide(ch, n + 1)) / 2. < x {
                n += 1
            }
            n
        };
        if e.down {
            let n = at(self.i.mouse.0, &ch);
            if e.dbl {
                (self.m.mark, self.m.caret) = (0, ch.len())
            } else {
                self.m.caret = n;
                if !(self.i.shift && foc) {
                    self.m.mark = n
                }
            }
            self.m.focus = id;
        } else if self.m.active == id && self.i.down && foc && (self.i.mouse.0 - self.m.press_at.0).abs() > 3. {
            self.m.caret = at(self.i.mouse.0, &ch)
        }
        let foc = self.m.focus == id;
        let (mut changed, mut enter) = (false, false);
        if foc {
            let cut = |ch: &mut Vec<char>, m: &mut Mem| {
                let (a, b) = (m.caret.min(m.mark), m.caret.max(m.mark));
                ch.drain(a..b);
                m.caret = a;
                m.mark = a;
                a != b
            };
            let word = |ch: &[char], mut n: usize, fwd: bool| {
                let is = |c: char| c.is_alphanumeric();
                if fwd {
                    while n < ch.len() && !is(ch[n]) { n += 1 }
                    while n < ch.len() && is(ch[n]) { n += 1 }
                } else {
                    while n > 0 && !is(ch[n - 1]) { n -= 1 }
                    while n > 0 && is(ch[n - 1]) { n -= 1 }
                }
                n
            };
            for k in &self.i.keys {
                let m = &mut *self.m;
                let (a, b) = (m.caret.min(m.mark), m.caret.max(m.mark));
                let go = |to: usize, m: &mut Mem| {
                    m.caret = to;
                    if !self.i.shift {
                        m.mark = to
                    }
                };
                match k {
                    Key::Back | Key::Del => {
                        if !cut(&mut ch, m) {
                            let n = match (*k == Key::Back, self.i.ctrl) {
                                (true, false) => m.caret.saturating_sub(1),
                                (true, true) => word(&ch, m.caret, false),
                                (false, false) => (m.caret + 1).min(ch.len()),
                                (false, true) => word(&ch, m.caret, true),
                            };
                            m.mark = n;
                            cut(&mut ch, m);
                        }
                        changed = true
                    }
                    Key::Left if a != b && !self.i.shift => go(a, m),
                    Key::Right if a != b && !self.i.shift => go(b, m),
                    Key::Left => go(if self.i.ctrl { word(&ch, m.caret, false) } else { m.caret.saturating_sub(1) }, m),
                    Key::Right => go(if self.i.ctrl { word(&ch, m.caret, true) } else { (m.caret + 1).min(ch.len()) }, m),
                    Key::Home => go(0, m),
                    Key::End => go(ch.len(), m),
                    Key::Cmd('a') => (m.mark, m.caret) = (0, ch.len()),
                    Key::Cmd('c') | Key::Cmd('x') if a != b => {
                        self.copy = Some(ch[a..b].iter().collect());
                        if *k == Key::Cmd('x') {
                            cut(&mut ch, m);
                            changed = true
                        }
                    }
                    Key::Cmd('v') => {
                        if let Some(t) = (self.paste)() {
                            cut(&mut ch, m);
                            // a copied address often drags line breaks along
                            for x in t.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(8000) {
                                ch.insert(m.caret, x);
                                m.caret += 1
                            }
                            m.mark = m.caret;
                            changed = true
                        }
                    }
                    Key::Enter => enter = true,
                    _ => {}
                }
            }
            for x in self.i.text.chars().filter(|c| !c.is_control()) {
                cut(&mut ch, self.m);
                ch.insert(self.m.caret, x);
                self.m.caret += 1;
                self.m.mark = self.m.caret;
                changed = true
            }
            if changed {
                *s = ch.iter().collect()
            }
        }
        if s.is_empty() {
            self.c.text(q, hint, f, self.th.dim, Al::L);
        }
        let shift = if foc { (wide(&ch, self.m.caret) - q.w + 6.).max(0.) } else { 0. };
        self.clip_push(r(q.x - 1., q.y, q.w + 2., q.h));
        if foc && self.m.caret != self.m.mark {
            let (a, b) = (self.m.caret.min(self.m.mark), self.m.caret.max(self.m.mark));
            let (x0, x1) = (wide(&ch, a), wide(&ch, b));
            self.c.rr(r(q.x - shift + x0, q.cy() - f.0 * 0.70, x1 - x0, f.0 * 1.4), 2.5, self.th.blue.a(0.30));
        }
        if foc {
            self.c.text_at(q.x - shift, q.cy() + f.0 * 0.364, s, f, self.th.text)
        } else {
            self.c.text(q, s, f, self.th.text, Al::L);
        }
        if foc && self.m.caret == self.m.mark {
            if chrono::Local::now().timestamp_millis() / 530 % 2 == 0 {
                self.c.rect(r(q.x - shift + wide(&ch, self.m.caret), q.cy() - f.0 * 0.64, 1.5, f.0 * 1.28), self.th.blue);
            }
            self.m.blink = true
        }
        self.clip_pop();
        (changed, enter)
    }
}
