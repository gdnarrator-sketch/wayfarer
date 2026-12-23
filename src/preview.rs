//! Draws the interface to files, for looking at it without Windows.
use std::sync::Arc;
use wayfarer::art;
use wayfarer::gfx::*;
use wayfarer::model::*;
use wayfarer::ui::*;
use wayfarer::view::*;

/// A made-up website, so nobody else's design is in the pictures.
fn site(w: u32, h: u32, s: f32, kind: usize, scroll: f32) -> Pixmap {
    let mut c = Canvas::new(w, h, s);
    let (wf, hf) = (w as f32 / s, h as f32 / s);
    let (ink, dim) = (rgb(0x1c1b22), rgb(0x6b6875));
    c.rect(r(0., 0., wf, hf), Col::WHITE);
    let y0 = -scroll;
    match kind % 3 {
        0 => {
            let hero = Arc::new((*art::landscape((wf * s) as u32, (420. * s) as u32, false, false, 3)).clone());
            c.image(&hero, r(0., y0, wf, 420.), 1.);
            c.text(r(48., y0 + 26., 300., 30.), "Slow Trails", F(20., BOLD), rgb(0x17382b), Al::L);
            for (i, t) in ["Walks", "Huts", "Maps", "Journal"].iter().enumerate() {
                c.text(r(wf - 390. + 90. * i as f32, y0 + 26., 80., 30.), t, F(14.5, MED), rgb(0x17382b), Al::L);
            }
            c.text(r(48., y0 + 128., wf, 66.), "The long way round", F(58., BOLD), rgb(0x12301f), Al::L);
            c.text(r(50., y0 + 200., wf, 30.), "Eleven walks for people who are in no hurry.", F(20., REG), rgb(0x22483a), Al::L);
            c.rr(r(50., y0 + 256., 160., 46.), 23., rgb(0x17382b));
            c.text(r(50., y0 + 256., 160., 46.), "Pick a walk", F(15.5, SEMI), Col::WHITE, Al::C);
            let cw = (wf - 96. - 48.) / 3.;
            for (i, (t, d, a)) in [("Harbor to lighthouse", "9 km, half a day. Bring a coat for the last stretch.", 0u8), ("Over the saddle", "14 km, one day. The view comes late and stays long.", 1), ("Three small lakes", "11 km, one day. Swimming is allowed, and cold.", 2), ("The old post road", "22 km, two days. A hut with a stove halfway.", 4), ("Ridge at first light", "8 km. Leave at five, back for breakfast.", 3), ("Down to the ferry", "6 km. All of it downhill, as promised.", 0)].iter().enumerate() {
                let q = r(48. + (cw + 24.) * (i % 3) as f32, y0 + 470. + 330. * (i / 3) as f32, cw, 190.);
                let p = art::landscape((cw * s) as u32, (190. * s) as u32, i == 3, false, *a);
                c.cover(&p, q, 14.);
                c.text(r(q.x, q.bottom() + 14., cw, 26.), t, F(18., SEMI), ink, Al::L);
                c.para(r(q.x, q.bottom() + 44., cw, 50.), d, F(14.5, REG), dim, 22., 2, Al::L);
            }
        }
        1 => {
            c.rect(r(0., y0, wf, 64.), rgb(0xfaf7f2));
            c.text(r(0., y0, wf, 64.), "The Evening Kettle", F(24., BOLD), ink, Al::C);
            let x = wf / 2. - 340.;
            c.text(r(x, y0 + 108., 680., 24.), "RECIPES", F(13., SEMI), rgb(0xc2552d), Al::L);
            c.para(r(x, y0 + 134., 680., 100.), "A soup for the first cold week", F(42., BOLD), ink, 50., 2, Al::L);
            let p = art::landscape((680. * s) as u32, (300. * s) as u32, false, false, 4);
            c.cover(&p, r(x, y0 + 206., 680., 300.), 10.);
            for (i, t) in ["Start with onions and more patience than seems reasonable. They want forty minutes and you should let them have it.", "While they soften, roast the squash whole. It is easier to peel afterwards, and it tastes of something.", "Stock next, then the squash, then a spoon of mustard that nobody will be able to name."].iter().enumerate() {
                c.para(r(x, y0 + 536. + 92. * i as f32, 680., 90.), t, F(18., REG), rgb(0x34313b), 29., 3, Al::L);
            }
        }
        _ => {
            c.rect(r(0., y0, wf, hf + scroll), rgb(0xf4f5f8));
            c.text(r(48., y0 + 40., 500., 44.), "Tide table", F(34., BOLD), ink, Al::L);
            c.rr(r(48., y0 + 110., wf - 96., 330.), 18., Col::WHITE);
            let pts: Vec<(f32, f32)> = (0..=120).map(|i| (80. + (wf - 160.) * i as f32 / 120., y0 + 275. - 95. * (i as f32 / 120. * 12.).sin())).collect();
            c.line(&pts, 4., rgb(0x1673e6));
            for i in 0..7 {
                let cw = (wf - 96. - 72.) / 7.;
                let q = r(48. + (cw + 12.) * i as f32, y0 + 464., cw, 130.);
                c.rr(q, 16., Col::WHITE);
                c.text(r(q.x, q.y + 18., cw, 20.), ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][i], F(14., SEMI), dim, Al::C);
                c.text(r(q.x, q.y + 48., cw, 34.), &format!("{:02}:{:02}", 5 + i, (i * 49) % 60), F(23., BOLD), ink, Al::C);
                c.text(r(q.x, q.y + 88., cw, 20.), "high water", F(12.5, REG), dim, Al::C);
            }
        }
    }
    c.px
}
fn icon(n: usize) -> Arc<Pixmap> {
    let mut c = Canvas::new(128, 128, 1.);
    let q = r(0., 0., 128., 128.);
    let (a, b, s) = [(0x7ccf8a, 0x1f7a4d, "*leaf"), (0xffa96b, 0xd3472c, "*coffee"), (0x67b7ff, 0x1757d6, "*waves"), (0xb79bff, 0x6a3fe0, "music"), (0xffd25e, 0xf08a1c, "*sun"), (0x3c4454, 0x161a24, "square-terminal"), (0xff8fb4, 0xd8336f, "*camera"), (0x8fe3dc, 0x138a93, "map")][n % 8];
    c.rr_grad(q, 0., rgb(a), rgb(b), true);
    c.sym_w(s, 64., 64., 70., Col::WHITE, 2.2);
    Arc::new(c.px)
}
const SITES: [(&str, &str, &str); 8] = [
    ("https://slowtrails.example/", "Slow Trails", "Slow Trails: the long way round"),
    ("https://eveningkettle.example/", "Evening Kettle", "A soup for the first cold week"),
    ("https://tidetable.example/", "Tide Table", "Tide table for this week"),
    ("https://smallhours.example/", "Small Hours", "Small Hours radio"),
    ("https://plainweather.example/", "Plain Weather", "Plain Weather: mostly clear"),
    ("https://devnotes.example/", "Dev Notes", "Dev Notes: borrow checker diary"),
    ("https://filmgrain.example/", "Film Grain", "Film Grain, one roll a week"),
    ("https://papermaps.example/", "Paper Maps", "Paper Maps: folded by hand"),
];
struct Rig {
    app: App,
    i: Input,
    base: Canvas,
    k: f32,
    pages: Vec<Pixmap>,
}
impl Rig {
    fn new(w: f32, h: f32, k: f32, dark: bool, private: bool, style: Style) -> Rig {
        let mut d = Data { faves: SITES.iter().map(|s| Fave::new(s.0, s.1)).collect(), style, asked_shell: true, ..Default::default() };
        for (t, n) in [("doubleclick.net", 412), ("google-analytics.com", 288), ("facebook.net", 131), ("criteo.com", 64), ("hotjar.com", 22)] {
            d.days.entry(today()).or_default().who.insert(t.into(), n);
        }
        d.days.get_mut(&today()).unwrap().sites = (0..37).map(|i| format!("s{i}")).collect();
        let mut hist = History::default();
        let t = now();
        for i in 0..40usize {
            let s = SITES[(i * 5 + i / 7) % 8];
            hist.list.push(Visit { url: format!("{}{}", s.0, if i % 3 == 0 { String::new() } else { format!("page/{i}") }), title: if i % 3 == 0 { s.2.into() } else { format!("{} {}", s.1, ["archive", "about", "this week", "letters"][i % 4]) }, at: t - (40 - i as i64) * 5200, n: 1 })
        }
        let s = Store::new(d, hist);
        for (i, x) in SITES.iter().enumerate() {
            s.icons.borrow_mut().insert(host(x.0), Some(icon(i)));
        }
        let mut app = App::new(s, private);
        (app.w, app.h, app.scale, app.dark) = (w, h, k, dark);
        app.engine = "143.0.3650.80".into();
        let (pw, ph) = ((w * k) as u32, ((h - 52.) * k) as u32);
        let pages = (0..3).map(|n| site(pw, ph, k, n, 0.)).collect();
        Rig { app, i: Input { inside: true, mouse: (-9., -9.), ..Default::default() }, base: Canvas::recording((w * k) as u32, (h * k) as u32, k), k, pages }
    }
    fn tab(&mut self, n: usize) -> u32 {
        let id = self.app.open(SITES[n].0, None, false);
        let t = self.app.tab(id).unwrap();
        (t.title, t.load, t.back) = (SITES[n].2.into(), false, true);
        t.icon = Some(icon(n));
        t.shot = Some(Arc::new(shrink(self.pages[n % 3].clone(), 760)));
        self.app.on_blocked(id, "doubleclick.net");
        self.app.on_blocked(id, "doubleclick.net");
        self.app.on_blocked(id, "google-analytics.com");
        id
    }
    /// One frame: the window, a web page standing in for the engine's, and the popover over both.
    fn step(&mut self, dt: f32) -> Pixmap {
        let o = self.app.over_rect().is_some_and(|q| q.has(self.i.mouse));
        self.i.inside = !o;
        self.app.frame(&mut self.base, &self.i, dt);
        self.base.flush();
        let mut out = Canvas::new(self.base.px.width(), self.base.px.height(), self.k);
        out.px = self.base.px.clone();
        if let Some(q) = self.app.hole() {
            let n = SITES.iter().position(|s| host(s.0) == host(&self.app.now().unwrap().url)).unwrap_or(0) % 3;
            out.push(q, 1.);
            out.px.draw_pixmap(0, 0, self.pages[n].as_ref(), &Default::default(), Default::default(), None);
            out.pop()
        }
        if self.app.over_rect().is_some() {
            if std::mem::take(&mut self.app.stale) {
                // a quarter of the size, as on Windows: glass bends soft shapes, not letters
                self.app.snap = soft(&out.px, self.k)
            }
            let mut c = Canvas::recording(out.px.width(), out.px.height(), self.k);
            self.i.inside = o;
            self.app.over(&mut c, &self.i, dt);
            c.flush();
            out.px.draw_pixmap(0, 0, c.px.as_ref(), &Default::default(), Default::default(), None)
        }
        self.i.end();
        out.px
    }
    fn settle(&mut self) -> Pixmap {
        for _ in 0..70 {
            self.step(0.03);
        }
        self.step(0.03)
    }
}
fn soft(p: &Pixmap, k: f32) -> Arc<Backdrop> {
    let s = Arc::new(halve(&halve(&halve(p))));
    Backdrop::scaled(&s, 0., 0., 22. * k, 8.)
}
fn scene(name: &str, k: f32) -> Pixmap {
    let (mut dark, mut private, mut style, mut w) = (false, false, Style::GoldenGate, 1240.);
    let mut what = "start";
    for p in name.split('-') {
        match p {
            "dark" => dark = true,
            "private" => private = true,
            "tahoe" => style = Style::Tahoe,
            "sequoia" => style = Style::Sequoia,
            "sonoma" => style = Style::Sonoma,
            "ventura" => style = Style::Ventura,
            "small" => w = 640.,
            x => what = x,
        }
    }
    let mut g = Rig::new(w, 800., k, dark, private, style);
    match what {
        "start" => {
            g.app.open("", None, false);
            g.app.mem.focus = 0;
        }
        "settings" | "settings2" | "settings3" => {
            g.app.open(SETTINGS, None, false);
            g.settle();
            if what != "settings" {
                g.i.mouse = (600., 400.);
                g.i.wheel = if what == "settings2" { -620. } else { -2000. }
            }
        }
        "bring" => {
            let b = |name, kind| wayfarer::bring::Source { name, kind, dir: Default::default() };
            g.app.found = vec![(b("Chrome", wayfarer::bring::Kind::Chromium), "214 bookmarks and 3,912 pages of history brought over".into(), false), (b("Firefox", wayfarer::bring::Kind::Firefox), String::new(), false)];
            g.app.open(SETTINGS, None, false);
        }
        "history" => {
            g.app.open(HISTORY, None, false);
        }
        "sug" => {
            g.tab(0);
            g.tab(1);
            g.app.run(Cmd::Field);
            g.settle();
            g.i.text = "pa".into();
        }
        "winbtn" => {
            g.app.s.data.borrow_mut().buttons = Buttons::Right;
            g.tab(0);
        }
        "fail" => {
            let id = g.tab(0);
            g.app.on_fail(id, "The site didn’t answer in time. It may be down, or your connection may have dropped.");
        }
        _ => {
            for n in if what == "page" { vec![0] } else { vec![2, 1, 0] } {
                g.tab(n);
            }
            if what == "overview" {
                for n in [4, 6] {
                    g.tab(n);
                }
            }
            g.settle();
            match what {
                "menu" => {
                    let m = r(1198., 10., 32., 32.);
                    g.i.mouse = (m.cx(), m.cy());
                    g.i.pressed = true;
                    g.i.down = true;
                    g.step(0.03);
                    g.i.down = false;
                    g.i.released = true;
                    g.step(0.03);
                    g.i.mouse = (1100., 230.)
                }
                "report" => g.app.run(Cmd::Report),
                "overview" => g.app.run(Cmd::Overview),
                "side" => g.app.run(Cmd::Side),
                "star" => {
                    let u = g.app.now().unwrap().url.clone();
                    g.app.s.data.borrow_mut().star(&u, "");
                    g.app.run(Cmd::Star)
                }
                "ask" | "shell" => {
                    g.app.pop = Some(Pop::Ask(if what == "ask" { wayfarer::view::Ask::History } else { wayfarer::view::Ask::Shell }));
                    g.app.stale = true
                }
                "downloads" => {
                    let d = |id, name: &str, got, total, state| Dl { id, name: name.into(), path: String::new(), got, total, state, private: false };
                    *g.app.s.dls.borrow_mut() = vec![d(1, "slow-trails-map.pdf", 0, 4_812_000, DlState::Done), d(2, "ridge-at-first-light.jpg", 0, 9_120_000, DlState::Fail("The connection was lost".into())), d(3, "tide-table-2027.zip", 31_000_000, 88_000_000, DlState::Run)];
                    g.app.run(Cmd::Downloads)
                }
                _ => {}
            }
        }
    }
    g.settle()
}
fn main() {
    let mut a = std::env::args().skip(1);
    let out = a.next().unwrap_or("out".into());
    std::fs::create_dir_all(&out).unwrap();
    match a.next().as_deref() {
        Some("film") => {
            let n: usize = a.next().unwrap().parse().unwrap();
            let only: Vec<f32> = a.map(|t| t.parse().unwrap()).collect();
            film(n, &out, &only)
        }
        Some("art") => {
            for n in [16, 24, 32, 48, 64, 128, 256, 512, 1024] {
                art::icon(n).save_png(format!("{out}/icon-{n}.png")).unwrap()
            }
            for s in 0..5 {
                for d in [false, true] {
                    art::landscape(1600, 900, d, false, s).save_png(format!("{out}/land-{s}-{d}.png")).unwrap()
                }
            }
        }
        Some(k) => {
            let k: f32 = k.parse().unwrap();
            for n in a {
                scene(&n, k).save_png(format!("{out}/{n}.png")).unwrap()
            }
        }
        None => {}
    }
}


// ---------------------------------------------------------------- the promo film

const W: u32 = 1920;
const H: u32 = 1080;
const FPS: f32 = 30.;
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn out(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(4)
}
/// What a hand does, and when.
#[derive(Clone)]
enum Do {
    /// Pointer travels here, arriving at this time
    To(f32, f32),
    Click,
    Type(&'static str),
    With(fn(&mut Rig)),
}
struct Take {
    len: f32,
    words: &'static str,
    under: &'static str,
    /// Landscape behind the window, and whether at night
    back: (u8, bool),
    begin: fn() -> Rig,
    acts: Vec<(f32, Do)>,
    /// Camera: time, zoom, and the point of the window kept in the middle
    cam: Vec<(f32, f32, f32, f32)>,
}
fn rig(dark: bool, private: bool, style: Style, tabs: &[usize]) -> Rig {
    let mut g = Rig::new(1200., 740., 1.6, dark, private, style);
    if tabs.is_empty() {
        g.app.open("", None, false);
        g.app.mem.focus = 0
    }
    for n in tabs {
        g.tab(*n);
    }
    g.settle();
    g.i.mouse = (820., 620.);
    g
}
fn style(g: &mut Rig, s: Style, dark: bool) {
    let mut d = g.app.s.data.borrow_mut();
    d.style = s;
    d.look = if dark { Look::Dark } else { Look::Light };
}
fn takes() -> Vec<Take> {
    use Do::*;
    let mid = (600., 370.);
    vec![
        Take {
            len: 7.6,
            words: "Say where you’re going",
            under: "Suggestions come from your own tabs, bookmarks and history. Nothing is sent as you type.",
            back: (1, false),
            begin: || rig(false, false, Style::GoldenGate, &[]),
            acts: vec![(1.5, To(560., 26.)), (1.6, Click), (2.2, Type("slo")), (3.6, To(520., 106.)), (4.1, Click), (4.75, With(|g| { let id = g.app.cur; let t = g.app.tab(id).unwrap(); t.load = false; t.title = SITES[0].2.into(); t.back = true; t.icon = Some(icon(0)) })), (5.6, To(860., 560.))],
            cam: vec![(0., 1., mid.0, mid.1), (1.0, 1., mid.0, mid.1), (2.0, 1.45, 600., 200.), (4.0, 1.45, 600., 200.), (5.2, 1., mid.0, mid.1)],
        },
        Take {
            len: 6.4,
            words: "Every tab at a glance",
            under: "Drag to reorder, mute the loud one, bring back the one you closed by accident.",
            back: (3, false),
            begin: || rig(false, false, Style::Sonoma, &[2, 1, 4, 6, 0]),
            acts: vec![(1.1, To(1126., 26.)), (1.3, Click), (3.4, To(480., 250.)), (3.8, Click), (4.9, To(700., 420.))],
            cam: vec![(0., 1.04, mid.0, mid.1), (6.4, 1., mid.0, mid.1)],
        },
        Take {
            len: 7.4,
            words: "Trackers stay behind",
            under: "Known trackers are stopped before they’re even asked. The report shows who tried.",
            back: (2, false),
            begin: || rig(false, false, Style::Tahoe, &[1]),
            acts: vec![
                (1.2, To(296., 26.)),
                (0.5, With(|g| { let id = g.app.cur; g.app.on_blocked(id, "facebook.net") })),
                (0.9, With(|g| { let id = g.app.cur; g.app.on_blocked(id, "criteo.com") })),
                (1.5, Click),
                (2.6, With(|g| { let id = g.app.cur; g.app.on_blocked(id, "hotjar.com") })),
                (3.0, With(|g| { let id = g.app.cur; g.app.on_blocked(id, "doubleclick.net") })),
                (3.7, To(463., 157.)),
                (4.0, Click),
                (4.9, To(587., 157.)),
                (5.2, Click),
            ],
            cam: vec![(0., 1., mid.0, mid.1), (1.6, 1., mid.0, mid.1), (2.7, 1.45, 470., 245.), (5.8, 1.45, 470., 245.), (7.0, 1.06, 560., 360.)],
        },
        Take {
            len: 8.6,
            words: "Dressed like your desktop",
            under: "Five styles, light or dark. With Simple Shell installed, it matches by itself.",
            back: (4, false),
            begin: || {
                let mut g = rig(false, false, Style::GoldenGate, &[]);
                g.app.go(g.app.cur, SETTINGS);
                g.i.mouse = (600., 400.);
                g.i.wheel = -196.;
                g.settle();
                g
            },
            acts: vec![
                (1.0, To(451., 262.)),
                (1.2, Click),
                (2.3, With(|g| { g.app.go(g.app.cur, ""); g.app.mem.focus = 0 })),
                (3.3, With(|g| style(g, Style::Sequoia, false))),
                (4.2, With(|g| style(g, Style::Sonoma, false))),
                (5.1, With(|g| style(g, Style::Ventura, false))),
                (6.0, With(|g| style(g, Style::Ventura, true))),
                (6.8, With(|g| style(g, Style::Tahoe, true))),
                (7.5, With(|g| style(g, Style::GoldenGate, true))),
            ],
            cam: vec![(0., 1., mid.0, mid.1), (0.8, 1.25, 600., 270.), (1.7, 1.25, 600., 270.), (2.6, 1., mid.0, mid.1), (8.6, 1.05, mid.0, mid.1)],
        },
        Take {
            len: 5.6,
            words: "Leave no footprints",
            under: "A private window forgets history, cookies and site data when the last one closes.",
            back: (0, true),
            begin: || rig(true, true, Style::GoldenGate, &[]),
            acts: vec![(1.4, To(560., 26.)), (1.6, Click), (2.2, Type("a quiet place to read")), (4.6, To(760., 520.))],
            cam: vec![(0., 1.12, 600., 330.), (5.6, 1., mid.0, mid.1)],
        },
    ]
}
fn key_at(k: &[(f32, f32, f32, f32)], t: f32) -> (f32, f32, f32) {
    let i = k.iter().rposition(|k| k.0 <= t).unwrap_or(0);
    let a = k[i];
    let Some(b) = k.get(i + 1) else { return (a.1, a.2, a.3) };
    let u = ease((t - a.0) / (b.0 - a.0));
    (a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u, a.3 + (b.3 - a.3) * u)
}
struct Reel {
    f: Option<std::process::Child>,
    dir: String,
    name: String,
    only: Vec<f32>,
}
impl Reel {
    fn new(dir: &str, name: &str, only: &[f32]) -> Reel {
        let f = only.is_empty().then(|| {
            std::process::Command::new("ffmpeg")
                .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", "1920x1080", "-r", "30", "-i", "-", "-c:v", "libx264", "-preset", "veryfast", "-crf", "17", "-pix_fmt", "yuv420p", "-movflags", "+faststart", &format!("{dir}/{name}.part.mp4")])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        });
        Reel { f, dir: dir.into(), name: name.into(), only: only.to_vec() }
    }
    fn wants(&self, t: f32) -> bool {
        self.f.is_some() || self.only.iter().any(|o| (o - t).abs() < 0.5 / FPS)
    }
    fn put(&mut self, t: f32, p: &Pixmap) {
        use std::io::Write;
        match &mut self.f {
            Some(f) => f.stdin.as_mut().unwrap().write_all(p.data()).unwrap(),
            None => p.save_png(format!("{}/{}-{t:.1}.png", self.dir, self.name)).unwrap(),
        }
    }
    fn end(mut self) {
        if let Some(mut f) = self.f.take() {
            drop(f.stdin.take());
            assert!(f.wait().unwrap().success());
            std::fs::rename(format!("{}/{}.part.mp4", self.dir, self.name), format!("{}/{}.mp4", self.dir, self.name)).unwrap()
        }
    }
}
/// A soft, larger-than-the-frame landscape to drift over.
fn behind(scene: u8, dark: bool) -> Pixmap {
    let mut p = (*art::landscape(2080, 1170, dark, false, scene)).clone();
    let b = Backdrop::new(&Arc::new(p.clone()), 0., 0., 26.);
    for (i, d) in p.data_mut().chunks_exact_mut(4).enumerate() {
        let c = b.sample((i % 2080) as f32, (i / 2080) as f32);
        d[..3].copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8])
    }
    p
}
fn blit(to: &mut Pixmap, p: &Pixmap, k: f32, x: f32, y: f32, op: f32) {
    let paint = tiny_skia::PixmapPaint { opacity: op, quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    to.draw_pixmap(0, 0, p.as_ref(), &paint, tiny_skia::Transform::from_row(k, 0., 0., k, x, y), None)
}
fn pointer(c: &mut Canvas, x: f32, y: f32, k: f32) {
    let p: Vec<(f32, f32)> = [(0., 0.), (0., 17.), (3.9, 13.4), (6.6, 19.6), (9.4, 18.4), (6.8, 12.4), (12., 12.)].iter().map(|p| (x + p.0 * k, y + p.1 * k)).collect();
    let mut o = p.clone();
    o.push(p[0]);
    o.push(p[1]);
    c.shadow(r(x + 1. * k, y + 3. * k, 9. * k, 13. * k), 5., 8. * k, 2., Col::BLACK.a(0.35));
    c.line(&o, 2.6 * k, Col::WHITE);
    c.poly(&p, rgb(0x111114));
}
fn film(n: usize, dir: &str, only: &[f32]) {
    let t = takes();
    match n {
        0 => return title(dir, only),
        n if n > t.len() => return finale(dir, only),
        _ => {}
    }
    let s = &t[n - 1];
    let mut g = (s.begin)();
    let back = behind(s.back.0, s.back.1);
    let mut reel = Reel::new(dir, &format!("take{n}"), only);
    let (ww, wh) = (1200., 740.);
    let mut from = g.i.mouse;
    let mut since = 0.;
    let mut acts = s.acts.clone();
    acts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut next = 0;
    let mut typing: Vec<(f32, char)> = vec![];
    let mut up = false;
    let ink = if s.back.1 { Col::WHITE } else { rgb(0x14161f) };
    let mut window = Pixmap::new(1, 1).unwrap();
    let mut pressed_at = -9f32;
    for i in 0..(s.len * FPS) as usize {
        let t = i as f32 / FPS;
        // travel towards wherever the pointer is wanted next
        if let Some((at, to)) = acts[next..].iter().find_map(|a| if let Do::To(x, y) = a.1 { Some((a.0, (x, y))) } else { None }) {
            let start = (at - 0.75).max(since);
            if t >= start {
                let u = ease((t - start) / (at - start).max(0.01));
                g.i.mouse = (from.0 + (to.0 - from.0) * u, from.1 + (to.1 - from.1) * u - 14. * (u * std::f32::consts::PI).sin())
            }
        }
        if up {
            g.i.down = false;
            g.i.released = true;
            up = false
        }
        while next < acts.len() && acts[next].0 <= t {
            match acts[next].1.clone() {
                Do::To(x, y) => {
                    g.i.mouse = (x, y);
                    from = (x, y);
                    since = t
                }
                Do::Click => {
                    g.i.down = true;
                    g.i.pressed = true;
                    pressed_at = t;
                    up = true
                }
                Do::Type(w) => typing.extend(w.chars().enumerate().map(|(i, c)| (t + 0.13 * i as f32 + 0.03 * (i * 7 % 3) as f32, c))),
                Do::With(f) => f(&mut g),
            }
            next += 1
        }
        while typing.first().is_some_and(|c| c.0 <= t) {
            g.i.text.push(typing.remove(0).1)
        }
        let want = reel.wants(t);
        // two half steps keep quick springs smooth
        let pic = g.step(1. / FPS);
        if !want {
            continue;
        }
        let k = 1.6;
        let mut c = Canvas::new(window.width(), window.height(), k);
        if window.width() != pic.width() {
            c = Canvas::new(pic.width(), pic.height(), k)
        }
        c.px = pic;
        let q = r(0., 0., ww, wh);
        c.stroke(q.inset(0.4), 15., 0.8, if s.back.1 { Col::WHITE.a(0.2) } else { Col::BLACK.a(0.16) });
        c.clip_window(q, 15.);
        window = c.px;
        let mut f = Canvas::new(W, H, 1.);
        let d = t / s.len;
        blit(&mut f.px, &back, 1., -30. - 80. * d, -45., 1.);
        let (z, cx, cy) = key_at(&s.cam, t);
        let arrive = out(t / 0.8);
        let leave = ease((t - s.len + 0.35) / 0.35);
        // the window rests in the lower part, and the camera moves within a frame around it
        let base = 1.16;
        let zoom = base * z;
        let (ox, oy) = (W as f32 / 2. - cx * zoom, 620. - cy * zoom + 170. * (1. - arrive));
        let fade = arrive * (1. - leave);
        let wq = r(ox, oy, ww * zoom, wh * zoom);
        f.shadow(wq, 18. * z, 90., 34., Col::BLACK.a(0.34 * fade));
        f.shadow(wq, 18. * z, 14., 3., Col::BLACK.a(0.20 * fade));
        blit(&mut f.px, &window, zoom / k, ox, oy, fade);
        if g.i.mouse.0 > 0. {
            let press = 1. - 0.16 * (1. - ((t - pressed_at) / 0.22).clamp(0., 1.));
            pointer(&mut f, ox + g.i.mouse.0 * zoom, oy + g.i.mouse.1 * zoom, 1.75 * press * (0.86 + 0.14 * z));
        }
        // words sit on a soft bank of the background, so the zoomed window slides under them
        let m = ((z - 1.) * 3.2).clamp(0., 1.);
        if m > 0. {
            let mut veil = Pixmap::new(W, 250).unwrap();
            blit(&mut veil, &back, 1., -30. - 80. * d, -45., 1.);
            for (y, row) in veil.data_mut().chunks_exact_mut(W as usize * 4).enumerate() {
                let a = m * (1. - ease((y as f32 - 170.) / 80.));
                for v in row.iter_mut() {
                    *v = (*v as f32 * a) as u8
                }
            }
            f.px.draw_pixmap(0, 0, veil.as_ref(), &Default::default(), Default::default(), None)
        }
        words(&mut f, s.words, s.under, ink, t, s.len);
        reel.put(t, &f.px)
    }
    reel.end()
}
/// The caption: one line that arrives word by word, and a quieter one under it.
fn words(f: &mut Canvas, a: &str, b: &str, ink: Col, t: f32, len: f32) {
    let ft = F(60., BOLD);
    let go = 1. - ease((t - len + 0.3) / 0.3);
    let mut x = W as f32 / 2. - measure(a, ft) / 2.;
    for (i, w) in a.split_inclusive(' ').enumerate() {
        let u = out((t - 0.12 - 0.09 * i as f32) / 0.6);
        f.text_at(x, 108. + 26. * (1. - u), w, ft, ink.a(u * go));
        x += measure(w, ft)
    }
    let u = out((t - 0.55) / 0.7);
    f.text(r(0., 128. + 12. * (1. - u), W as f32, 40.), b, F(25., REG), ink.a(0.74 * u * go), Al::C);
}
fn title(dir: &str, only: &[f32]) {
    let len = 4.4;
    let mut reel = Reel::new(dir, "take0", only);
    let land = art::landscape(2080, 1170, false, false, 0);
    let ic = art::icon(720);
    for i in 0..(len * FPS) as usize {
        let t = i as f32 / FPS;
        if !reel.wants(t) {
            continue;
        }
        let mut f = Canvas::new(W, H, 1.);
        let k = 1.10 - 0.09 * out(t / len);
        blit(&mut f.px, &land, k * 0.95, W as f32 * 0.5 - 1040. * k * 0.95, H as f32 * 0.5 - 640. * k * 0.95, 1.);
        let a = out((t - 0.35) / 0.9);
        let s = 330. * (0.72 + 0.28 * a);
        blit(&mut f.px, &ic, s / 720., 960. - s / 2., 190. + 60. * (1. - a) + (330. - s) / 2., ease((t - 0.3) / 0.4));
        let u = out((t - 0.85) / 0.8);
        f.text(r(0., 545. + 30. * (1. - u), W as f32, 130.), "Wayfarer", F(118., BOLD), rgb(0x14161f).a(u), Al::C);
        let u = out((t - 1.25) / 0.8);
        f.text(r(0., 672. + 20. * (1. - u), W as f32, 50.), "A calm, private web browser for Windows", F(34., MED), rgb(0x14161f).a(0.78 * u), Al::C);
        fadeout(&mut f, 1. - ease((t - len + 0.4) / 0.4));
        reel.put(t, &f.px)
    }
    reel.end()
}
fn fadeout(f: &mut Canvas, a: f32) {
    if a < 1. {
        f.rect(r(0., 0., W as f32, H as f32), rgb(0xf4f1ee).a(1. - a))
    }
}
fn finale(dir: &str, only: &[f32]) {
    let len = 7.;
    let mut reel = Reel::new(dir, "take6", only);
    let land = art::landscape(2080, 1170, true, false, 0);
    let ic = art::icon(520);
    for i in 0..(len * FPS) as usize {
        let t = i as f32 / FPS;
        if !reel.wants(t) {
            continue;
        }
        let mut f = Canvas::new(W, H, 1.);
        blit(&mut f.px, &land, 1., -40. - 8. * t, -28. + 4. * t, 1.);
        // three facts, then the name
        let first = 1. - ease((t - 2.7) / 0.35);
        for (i, (a, b)) in [("Rust", "the whole interface, no web page in disguise"), ("One file", "under 6 MB, nothing to install"), ("Zero", "accounts, ads or tracking of its own")].into_iter().enumerate() {
            let u = out((t - 0.2 - 0.28 * i as f32) / 0.7);
            let q = r(160. + 540. * i as f32, 330. + 50. * (1. - u), 520., 260.);
            f.text(r(q.x, q.y, q.w, 100.), a, F(84., BOLD), Col::WHITE.a(u * first), Al::C);
            f.para(r(q.x + 60., q.y + 118., q.w - 120., 90.), b, F(27., REG), Col::WHITE.a(0.8 * u * first), 38., 2, Al::C);
        }
        let v = t - 3.0;
        let a = out(v / 0.8);
        if v > 0. {
            let s = 260. * (0.75 + 0.25 * a);
            blit(&mut f.px, &ic, s / 520., 960. - s / 2., 150. + (260. - s) / 2., ease(v / 0.35));
            f.text(r(0., 430., W as f32, 110.), "Wayfarer", F(98., BOLD), Col::WHITE.a(out((v - 0.25) / 0.7)), Al::C);
            f.text(r(0., 540., W as f32, 50.), "Free and open source", F(32., MED), Col::WHITE.a(0.82 * out((v - 0.45) / 0.7)), Al::C);
            let u = out((v - 0.7) / 0.7);
            let ft = F(28., SEMI);
            let link = "github.com/gdnarrator-sketch/wayfarer";
            let w = measure(link, ft) + 84.;
            let q = R::center(960., 642. + 16. * (1. - u), w, 68.);
            f.rr(q, 34., Col::WHITE.a(0.94 * u));
            f.text(q, link, ft, rgb(0x1a1440).a(u), Al::C);
        }
        let o = ease((t - len + 0.6) / 0.6);
        f.rect(r(0., 0., W as f32, H as f32), Col::BLACK.a(o));
        reel.put(t, &f.px)
    }
    reel.end()
}
