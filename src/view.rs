//! Everything Wayfarer draws around a page, and what happens when you use it. Works on any system;
//! what needs one is left in `acts` for `win` to carry out.
use crate::gfx::*;
use crate::model::*;
use crate::ui::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

pub const BAR: f32 = 52.;
pub const STRIP: f32 = 38.;
pub const SIDE: f32 = 264.;
const FIELD: u64 = 1;
pub const SHELL: &str = "https://github.com/gdnarrator-sketch/simple-shell";
pub const HOME: &str = "https://github.com/gdnarrator-sketch/wayfarer";

/// What all windows share.
pub struct Store {
    pub data: RefCell<Data>,
    pub hist: RefCell<History>,
    pub dls: RefCell<Vec<Dl>>,
    pub icons: RefCell<HashMap<String, Option<Arc<Pixmap>>>>,
    pub dirty: Cell<bool>,
    pub dirty_hist: Cell<bool>,
    last: Cell<u32>,
}
impl Store {
    pub fn new(data: Data, hist: History) -> Rc<Store> {
        Rc::new(Store { data: RefCell::new(data), hist: RefCell::new(hist), dls: Default::default(), icons: Default::default(), dirty: Cell::new(false), dirty_hist: Cell::new(false), last: Cell::new(0) })
    }
    pub fn id(&self) -> u32 {
        self.last.set(self.last.get() + 1);
        self.last.get()
    }
    /// A site's own icon, if it has been there before.
    pub fn icon(&self, host: &str) -> Option<Arc<Pixmap>> {
        if let Some(i) = self.icons.borrow().get(host) {
            return i.clone();
        }
        let p = icon_file(host).and_then(|f| std::fs::read(f).ok()).and_then(|b| decode(&b, 128)).map(Arc::new);
        self.icons.borrow_mut().insert(host.into(), p.clone());
        p
    }
}
/// Icons are kept under the site's name, so only names that are safe as file names count.
pub fn icon_file(host: &str) -> Option<std::path::PathBuf> {
    let ok = !host.is_empty() && host.len() < 100 && !host.starts_with('.') && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    ok.then(|| dir().join("icons").join(format!("{host}.png")))
}
#[derive(Clone, PartialEq, Debug)]
pub enum DlState {
    Run,
    Done,
    Fail(String),
}
#[derive(Clone, Debug)]
pub struct Dl {
    pub id: u32,
    pub name: String,
    pub path: String,
    pub got: i64,
    /// Negative if the site doesn't say
    pub total: i64,
    pub state: DlState,
    pub private: bool,
}
pub struct Tab {
    pub id: u32,
    pub url: String,
    pub title: String,
    pub icon: Option<Arc<Pixmap>>,
    pub load: bool,
    pub back: bool,
    pub fwd: bool,
    pub failed: Option<String>,
    /// Going without encryption was chosen
    pub plain: bool,
    pub hit: BTreeMap<String, u32>,
    pub audio: bool,
    pub muted: bool,
    pub zoom: f32,
    pub shot: Option<Arc<Pixmap>>,
}
impl Tab {
    pub fn web(&self) -> bool {
        self.url.starts_with("http")
    }
    pub fn name(&self) -> String {
        match self.url.as_str() {
            "" => "Start Page".into(),
            SETTINGS => "Settings".into(),
            HISTORY => "History".into(),
            _ if !self.title.is_empty() => self.title.clone(),
            u => host(u),
        }
    }
}
/// What the system side has to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Go(u32, String),
    Back(u32),
    Fwd(u32),
    Reload(u32),
    Stop(u32),
    Drop(u32),
    Mute(u32, bool),
    Zoom(u32, f32),
    Print(u32),
    Find(u32),
    Window { url: String, private: bool },
    Min,
    Max,
    Full,
    Close,
    DlOpen(u32),
    DlShow(u32),
    DlStop(u32),
    /// Cookies, caches and the like
    ClearData,
    Default,
    /// Give the keyboard to the page
    Page,
    /// Take it back
    Take,
    Copy(String),
    /// Privacy settings changed
    Level,
    /// Extensions: choose a folder, remove, turn on or off
    ExtAdd,
    ExtDrop(String),
    ExtOn(String, bool),
    /// Bring things over from another browser
    Bring(usize),
    /// Where the page engine can be had
    Engine,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Ext {
    pub id: String,
    pub name: String,
    pub on: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    NewTab,
    NewWindow,
    NewPrivate,
    CloseTab(u32),
    CloseOthers(u32),
    Dup(u32),
    Reload(u32),
    Mute(u32),
    Pick(u32),
    Nth(usize),
    Next,
    Prev,
    Reopen,
    Back,
    Forward,
    Field,
    Star,
    Side,
    Overview,
    Downloads,
    Report,
    Settings,
    History,
    Find,
    Print,
    ZoomIn,
    ZoomOut,
    ZoomOne,
    Full,
    Go(String),
    Open(String),
    Copy(String),
    Edit(String),
    Unstar(String),
    Forget(String),
    Shell,
    Esc,
}
/// The command behind a key, for both the window and a page that has the keyboard.
pub fn shortcut(ctrl: bool, shift: bool, alt: bool, key: &str) -> Option<Cmd> {
    Some(match (ctrl, shift, alt, key) {
        (true, false, false, "t") => Cmd::NewTab,
        (true, true, false, "t") => Cmd::Reopen,
        (true, false, false, "n") => Cmd::NewWindow,
        (true, true, false, "n") => Cmd::NewPrivate,
        (true, false, false, "w") | (true, false, false, "f4") => Cmd::CloseTab(0),
        (true, false, false, "l") | (false, false, true, "d") | (false, false, false, "f6") => Cmd::Field,
        (true, false, false, "r") | (false, false, false, "f5") | (true, _, false, "f5") => Cmd::Reload(0),
        (true, false, false, "d") => Cmd::Star,
        (true, false, false, "h") => Cmd::History,
        (true, false, false, "j") => Cmd::Downloads,
        (true, true, false, "b") | (true, false, false, "b") => Cmd::Side,
        (true, true, false, "a") | (true, true, false, "\\") => Cmd::Overview,
        (true, false, false, ",") => Cmd::Settings,
        (true, false, false, "f") => Cmd::Find,
        (true, false, false, "p") => Cmd::Print,
        (true, _, false, "=") => Cmd::ZoomIn,
        (true, _, false, "-") => Cmd::ZoomOut,
        (true, false, false, "0") => Cmd::ZoomOne,
        (true, false, false, "tab") | (true, false, false, "pgdn") => Cmd::Next,
        (true, true, false, "tab") | (true, false, false, "pgup") => Cmd::Prev,
        (false, false, true, "left") => Cmd::Back,
        (false, false, true, "right") => Cmd::Forward,
        (false, false, false, "f11") => Cmd::Full,
        (true, false, false, k) if k.len() == 1 && ("1"..="9").contains(&k) => Cmd::Nth(k.parse().unwrap()),
        _ => return None,
    })
}
#[derive(Clone)]
pub enum Item {
    Do(&'static str, String, &'static str, Cmd),
    Off(&'static str, String),
    Line,
    Zoom,
}
fn it(sym: &'static str, name: &str, key: &'static str, c: Cmd) -> Item {
    Item::Do(sym, name.into(), key, c)
}
pub enum Pop {
    Menu(Vec<Item>, (f32, f32)),
    Report,
    Downloads,
    Sug,
    /// A favorite's name and address, and the address it had
    Edit { name: String, url: String, was: String, fresh: bool },
    Ask(Ask),
}
#[derive(Clone, Copy, PartialEq)]
pub enum Ask {
    History,
    Data,
    /// Simple Shell, for those who don't have it
    Shell,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor {
    Arrow,
    Text,
    Hand,
}
pub struct App {
    pub s: Rc<Store>,
    pub private: bool,
    pub tabs: Vec<Tab>,
    pub cur: u32,
    pub acts: Vec<Act>,
    pub pop: Option<Pop>,
    pub overview: bool,
    pub side: bool,
    pub mem: Mem,
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub dark: bool,
    pub active: bool,
    pub maxed: bool,
    pub full: bool,
    /// Blurred copy of what popovers float over; the system side renews it when `stale`
    pub snap: Arc<Backdrop>,
    pub stale: bool,
    pub calm: bool,
    /// The clipboard's text
    pub paste: Rc<dyn Fn() -> Option<String>>,
    pub engine: String,
    /// What came of the last look for a new version
    pub fresh: String,
    pub is_default: bool,
    pub cursor: Cursor,
    pub closed: Vec<(usize, String, String)>,
    pub field: String,
    sugs: Vec<Sug>,
    sel: usize,
    typed: bool,
    field_at: R,
    hot: Vec<R>,
    pub max_at: R,
    pop_t: f32,
    ov_t: f32,
    prog: f32,
    land: Option<(Arc<Pixmap>, Arc<Backdrop>, (bool, u32, u32, u8))>,
    find: String,
    drag: Option<(u32, f32)>,
    drag_fave: Option<(usize, (f32, f32))>,
    pub anim: bool,
    pub toast: Option<(String, f32)>,
    links: Cell<bool>,
    /// Simple Shell's look, where it is installed
    pub shell: Option<String>,
    /// Simple Shell found this computer slow
    pub shell_lite: bool,
    pub exts: Vec<Ext>,
    /// Other browsers here, how bringing their things over went, and whether that is under way
    pub found: Vec<(crate::bring::Source, String, bool)>,
}
fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
fn hue(s: &str) -> (Col, Col) {
    let n = s.bytes().fold(7u32, |n, c| (n * 31 + c as u32) % 360) as f32;
    let f = |l: f32, sat: f32| {
        let c = (1. - (2. * l - 1.).abs()) * sat;
        let x = c * (1. - ((n / 60.) % 2. - 1.).abs());
        let (r, g, b) = match (n / 60.) as u32 {
            0 => (c, x, 0.),
            1 => (x, c, 0.),
            2 => (0., c, x),
            3 => (0., x, c),
            4 => (x, 0., c),
            _ => (c, 0., x),
        };
        let m = l - c / 2.;
        Col(((r + m) * 255.) as u8, ((g + m) * 255.) as u8, ((b + m) * 255.) as u8, 255)
    };
    (f(0.62, 0.68), f(0.47, 0.66))
}
pub fn size(n: i64) -> String {
    match n {
        ..=999 => format!("{} bytes", n.max(0)),
        ..=999_999 => format!("{:.0} KB", n as f64 / 1e3),
        ..=999_999_999 => format!("{:.1} MB", n as f64 / 1e6),
        _ => format!("{:.2} GB", n as f64 / 1e9),
    }
}
fn count(n: u32) -> String {
    let s = n.to_string();
    s.bytes().enumerate().fold(String::new(), |mut o, (i, b)| {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(',')
        }
        o.push(b as char);
        o
    })
}
fn plural(n: usize, s: &str) -> String {
    format!("{} {s}{}", count(n as u32), if n == 1 { "" } else { "s" })
}

impl App {
    pub fn new(s: Rc<Store>, private: bool) -> App {
        let blank = Arc::new(Pixmap::new(8, 8).unwrap());
        App {
            s,
            private,
            tabs: vec![],
            cur: 0,
            acts: vec![],
            pop: None,
            overview: false,
            side: false,
            mem: Mem::default(),
            w: 1200.,
            h: 800.,
            scale: 1.,
            dark: false,
            active: true,
            maxed: false,
            full: false,
            snap: Backdrop::new(&blank, 0., 0., 4.),
            stale: false,
            calm: false,
            paste: Rc::new(|| None),
            engine: String::new(),
            fresh: String::new(),
            is_default: false,
            cursor: Cursor::Arrow,
            closed: vec![],
            field: String::new(),
            sugs: vec![],
            sel: 0,
            typed: false,
            field_at: R::default(),
            hot: vec![],
            max_at: R::default(),
            pop_t: 0.,
            ov_t: 0.,
            prog: 0.,
            land: None,
            find: String::new(),
            drag: None,
            drag_fave: None,
            anim: false,
            toast: None,
            links: Cell::new(false),
            shell: None,
            shell_lite: false,
            exts: vec![],
            found: vec![],
        }
    }
    // ------------------------------------------------------------ tabs
    pub fn tab(&mut self, id: u32) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    pub fn at(&self) -> usize {
        self.tabs.iter().position(|t| t.id == self.cur).unwrap_or(0)
    }
    pub fn now(&self) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == self.cur)
    }
    pub fn open(&mut self, url: &str, after: Option<u32>, quiet: bool) -> u32 {
        let id = self.s.id();
        let i = after.and_then(|a| self.tabs.iter().position(|t| t.id == a)).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(i, Tab { id, url: String::new(), title: String::new(), icon: None, load: false, back: false, fwd: false, failed: None, plain: false, hit: BTreeMap::new(), audio: false, muted: false, zoom: 1., shot: None });
        // a new tab grows out of nothing
        self.mem.anim.insert(hid("tabw", id as usize), if self.tabs.len() > 2 { 0.02 } else { 1. });
        if !quiet {
            self.pick(id)
        }
        if !url.is_empty() {
            self.go(id, url)
        }
        id
    }
    pub fn pick(&mut self, id: u32) {
        self.cur = id;
        self.overview = false;
        self.shut();
        self.mem.focus = 0;
        self.prog = 0.;
        let Some(t) = self.now() else { return };
        if t.web() {
            self.acts.push(Act::Page)
        } else if t.url.is_empty() {
            self.edit()
        } else {
            self.acts.push(Act::Take)
        }
    }
    pub fn go(&mut self, id: u32, url: &str) {
        let Some(t) = self.tab(id) else { return };
        let was = host(&t.url);
        t.url = url.into();
        t.failed = None;
        if was != host(url) {
            t.icon = None;
            t.title.clear()
        }
        t.load = t.web();
        let web = t.web();
        if web {
            self.acts.push(Act::Go(id, url.into()));
        }
        if id == self.cur {
            self.prog = 0.;
            self.mem.focus = 0;
            self.overview = false;
            self.shut();
            self.acts.push(if web { Act::Page } else { Act::Take })
        }
    }
    pub fn close(&mut self, id: u32) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let t = self.tabs.remove(i);
        if t.web() && !self.private {
            self.closed.push((i, t.url, t.title));
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        self.acts.push(Act::Drop(id));
        if self.tabs.is_empty() {
            return self.acts.push(Act::Close);
        }
        if id == self.cur {
            let o = self.overview;
            self.pick(self.tabs[i.min(self.tabs.len() - 1)].id);
            self.overview = o
        }
    }
    /// Puts the keyboard in the address field with everything selected.
    pub fn edit(&mut self) {
        self.shut();
        self.overview = false;
        self.mem.focus = FIELD;
        self.field = self.now().map_or(String::new(), |t| t.url.clone());
        self.mem.mark = 0;
        self.mem.caret = self.field.chars().count();
        self.sugs.clear();
        self.typed = false;
        self.acts.push(Act::Take)
    }
    fn blur(&mut self) {
        self.mem.focus = 0;
        self.typed = false;
        if matches!(self.pop, Some(Pop::Sug)) {
            self.shut()
        }
    }
    pub fn shut(&mut self) {
        self.pop = None;
        self.pop_t = 0.
    }
    fn show(&mut self, p: Pop) {
        if self.pop.is_none() {
            self.stale = true;
            self.pop_t = 0.
        }
        self.pop = Some(p)
    }
    /// The page got a click or the keyboard.
    pub fn page_focus(&mut self) {
        self.blur();
        self.shut()
    }
    pub fn deactivated(&mut self) {
        self.active = false;
        if matches!(self.pop, Some(Pop::Sug | Pop::Menu(..))) {
            self.shut()
        }
    }
    fn touch(&self) {
        self.s.dirty.set(true)
    }

    // ------------------------------------------------------------ news from pages
    pub fn on_url(&mut self, id: u32, url: &str) {
        if let Some(t) = self.tab(id).filter(|_| url.starts_with("http")) {
            if host(&t.url) != host(url) {
                t.icon = None
            }
            t.url = url.into()
        }
    }
    pub fn on_load(&mut self, id: u32, on: bool) {
        let private = self.private;
        let s = self.s.clone();
        let Some(t) = self.tab(id) else { return };
        t.load = on;
        if on {
            t.hit.clear();
            t.failed = None
        } else if t.failed.is_none() && !private && s.data.borrow().keep_history {
            s.hist.borrow_mut().add(&t.url, &t.title);
            s.dirty_hist.set(true)
        }
    }
    pub fn on_title(&mut self, id: u32, title: &str) {
        let (s, private) = (self.s.clone(), self.private);
        let Some(t) = self.tab(id) else { return };
        t.title = title.chars().filter(|c| !c.is_control()).take(300).collect();
        if !private {
            s.hist.borrow_mut().title(&t.url, &t.title)
        }
    }
    pub fn on_blocked(&mut self, id: u32, who: &str) {
        let (s, private) = (self.s.clone(), self.private);
        let Some(t) = self.tab(id) else { return };
        *t.hit.entry(who.into()).or_default() += 1;
        // private windows leave no trace, not even which sites had trackers
        if !private {
            s.data.borrow_mut().blocked(who, &host(&t.url));
            s.dirty.set(true)
        }
    }
    pub fn on_fail(&mut self, id: u32, why: &str) {
        if let Some(t) = self.tab(id) {
            t.failed = Some(why.into());
            t.load = false
        }
    }

    // ------------------------------------------------------------ commands
    pub fn run(&mut self, c: Cmd) {
        let cur = self.cur;
        let me = |id: u32| if id == 0 { cur } else { id };
        if !matches!(c, Cmd::Esc | Cmd::ZoomIn | Cmd::ZoomOut | Cmd::ZoomOne) {
            self.shut()
        }
        match c {
            Cmd::NewTab => {
                self.open("", None, false);
            }
            Cmd::NewWindow => self.acts.push(Act::Window { url: String::new(), private: false }),
            Cmd::NewPrivate => self.acts.push(Act::Window { url: String::new(), private: true }),
            Cmd::CloseTab(id) => self.close(me(id)),
            Cmd::CloseOthers(id) => {
                for t in self.tabs.iter().map(|t| t.id).filter(|t| *t != id).collect::<Vec<_>>() {
                    self.close(t)
                }
                self.pick(id)
            }
            Cmd::Dup(id) => {
                if let Some(u) = self.tab(id).map(|t| t.url.clone()) {
                    self.open(&u, Some(id), false);
                }
            }
            Cmd::Reload(id) => {
                let id = me(id);
                if let Some(t) = self.tab(id).filter(|t| t.web()) {
                    let act = if t.load { Act::Stop(id) } else if t.failed.is_some() { Act::Go(id, t.url.clone()) } else { Act::Reload(id) };
                    t.load = act != Act::Stop(id);
                    t.failed = None;
                    self.acts.push(act)
                }
            }
            Cmd::Mute(id) => {
                if let Some(t) = self.tab(id) {
                    t.muted = !t.muted;
                    let m = t.muted;
                    self.acts.push(Act::Mute(id, m))
                }
            }
            Cmd::Pick(id) => self.pick(id),
            Cmd::Nth(n) => {
                if let Some(t) = if n == 9 { self.tabs.last() } else { self.tabs.get(n - 1) } {
                    self.pick(t.id)
                }
            }
            Cmd::Next | Cmd::Prev => {
                let n = self.tabs.len();
                self.pick(self.tabs[(self.at() + if c == Cmd::Next { 1 } else { n - 1 }) % n].id)
            }
            Cmd::Reopen => {
                if let Some((i, u, title)) = self.closed.pop() {
                    let before = i.checked_sub(1).and_then(|i| self.tabs.get(i.min(self.tabs.len() - 1))).map(|t| t.id);
                    let id = self.open(&u, before, false);
                    self.tab(id).unwrap().title = title
                }
            }
            Cmd::Back if self.now().is_some_and(|t| t.back) => self.acts.push(Act::Back(cur)),
            Cmd::Forward if self.now().is_some_and(|t| t.fwd) => self.acts.push(Act::Fwd(cur)),
            Cmd::Back | Cmd::Forward => {}
            Cmd::Field => self.edit(),
            Cmd::Star => {
                let Some((u, t)) = self.now().filter(|t| t.web()).map(|t| (t.url.clone(), t.title.clone())) else { return };
                let fresh = !self.s.data.borrow().starred(&u);
                if fresh {
                    self.s.data.borrow_mut().star(&u, &t);
                    self.touch()
                }
                self.run(Cmd::Edit(u));
                if let Some(Pop::Edit { fresh: f, .. }) = &mut self.pop {
                    *f = fresh
                }
            }
            Cmd::Edit(u) => {
                let Some(f) = self.s.data.borrow().faves.iter().find(|f| f.url == u).cloned() else { return };
                self.show(Pop::Edit { name: f.name, url: f.url.clone(), was: f.url, fresh: false });
                self.acts.push(Act::Take)
            }
            Cmd::Unstar(u) => {
                self.s.data.borrow_mut().faves.retain(|f| f.url != u);
                self.touch()
            }
            Cmd::Side => self.side = !self.side,
            Cmd::Overview => {
                self.overview = !self.overview;
                self.blur();
                self.acts.push(if self.overview { Act::Take } else { Act::Page })
            }
            Cmd::Downloads => self.show(Pop::Downloads),
            Cmd::Report => self.show(Pop::Report),
            Cmd::Settings | Cmd::History => {
                let u = if c == Cmd::Settings { SETTINGS } else { HISTORY };
                if let Some(t) = self.tabs.iter().find(|t| t.url == u) {
                    self.pick(t.id)
                } else if self.now().is_some_and(|t| t.url.is_empty()) {
                    self.go(cur, u)
                } else {
                    self.open(u, Some(cur), false);
                }
            }
            Cmd::Find => self.acts.push(Act::Find(cur)),
            Cmd::Print => self.acts.push(Act::Print(cur)),
            Cmd::ZoomIn | Cmd::ZoomOut | Cmd::ZoomOne => {
                const Z: [f32; 13] = [0.5, 0.67, 0.75, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3.];
                let Some(t) = self.tab(cur).filter(|t| t.web()) else { return };
                t.zoom = match c {
                    Cmd::ZoomIn => Z.iter().copied().find(|z| *z > t.zoom + 0.01).unwrap_or(3.),
                    Cmd::ZoomOut => Z.iter().rev().copied().find(|z| *z < t.zoom - 0.01).unwrap_or(0.5),
                    _ => 1.,
                };
                let z = t.zoom;
                self.acts.push(Act::Zoom(cur, z))
            }
            Cmd::Full => self.acts.push(Act::Full),
            Cmd::Go(u) => self.go(cur, &u),
            Cmd::Open(u) => {
                self.open(&u, Some(cur), true);
            }
            Cmd::Copy(s) => self.acts.push(Act::Copy(s)),
            Cmd::Forget(u) => {
                self.s.hist.borrow_mut().forget(&u);
                self.s.dirty_hist.set(true)
            }
            // its page to read, and the file on its way
            Cmd::Shell => {
                let id = self.open(SHELL, Some(cur), false);
                self.acts.push(Act::Go(id, format!("{SHELL}/releases/latest/download/simple-shell-windows.zip")));
                self.acts.push(Act::Go(id, SHELL.into()))
            }
            Cmd::Esc => {
                if self.pop.is_some() {
                    self.shut();
                    if self.mem.focus != FIELD {
                        self.mem.focus = 0
                    }
                } else if self.overview {
                    self.overview = false;
                    self.acts.push(Act::Page)
                } else if self.mem.focus == FIELD {
                    self.blur();
                    self.acts.push(Act::Page)
                } else if self.now().is_some_and(|t| t.load) {
                    self.acts.push(Act::Stop(cur))
                } else {
                    self.mem.focus = 0
                }
            }
        }
    }

    // ------------------------------------------------------------ layout
    pub fn top(&self) -> f32 {
        if self.full {
            0.
        } else if self.tabs.len() > 1 {
            BAR + STRIP
        } else {
            BAR
        }
    }
    pub fn page(&self) -> R {
        let x = if self.side && !self.full { SIDE.min(self.w * 0.45) } else { 0. };
        r(x, self.top(), self.w - x, self.h - self.top())
    }
    /// Where the web page goes, unless something else has the space.
    pub fn hole(&self) -> Option<R> {
        let t = self.now()?;
        (t.web() && t.failed.is_none() && !self.overview && self.ov_t < 0.01).then(|| self.page())
    }
    /// Empty toolbar, by which the window is moved.
    pub fn caption(&self, p: (f32, f32)) -> bool {
        p.1 < self.top() && !self.hot.iter().any(|q| q.has(p)) && !self.over_rect().is_some_and(|q| q.has(p))
    }
    fn th(&self) -> Theme {
        let look = self.s.data.borrow().look;
        Theme::new(self.private || look == Look::Dark || look == Look::Auto && self.dark, self.private, self.skin())
    }
    /// Simple Shell's looks that aren't of a Mac get plainer corners and buttons on the right.
    fn skin(&self) -> Skin {
        let s = self.s.data.borrow().style;
        let mut k = self.dress(s);
        k.lite = self.lite();
        k.glass &= !k.lite;
        k
    }
    pub fn lite(&self) -> bool {
        self.shell_lite || self.s.data.borrow().lite
    }
    fn dress(&self, s: Style) -> Skin {
        let (Style::Match, Some(l)) = (s, &self.shell) else { return Skin::new(s) };
        match l.as_str() {
            "Tahoe" => Skin::new(Style::Tahoe),
            "Sequoia" => Skin::new(Style::Sequoia),
            "Sonoma" => Skin::new(Style::Sonoma),
            "Ventura" => Skin::new(Style::Ventura),
            "Win11" | "Default" => Skin { field: 6., tab: 6., ..Skin::new(Style::Sequoia) },
            "Win10" | "Win7" | "Plasma" => Skin { field: 3., tab: 3., ..Skin::new(Style::Sequoia) },
            "Gnome" => Skin { field: 9., tab: 9., ..Skin::new(Style::Sequoia) },
            "Cinnamon" | "Mate" => Skin { field: 5., tab: 5., ..Skin::new(Style::Sequoia) },
            _ => Skin::new(Style::GoldenGate),
        }
    }
    fn left(&self) -> bool {
        let d = self.s.data.borrow();
        match (&self.shell, d.style) {
            (Some(l), Style::Match) => !matches!(l.as_str(), "Win11" | "Win10" | "Win7" | "Plasma" | "Gnome" | "Cinnamon" | "Mate" | "Default"),
            _ => d.buttons == Buttons::Left,
        }
    }
    pub fn is_dark(&self) -> bool {
        self.th().dark
    }
    /// Draws the window. `i.inside` is false while the pointer is over a popover.
    pub fn frame(&mut self, c: &mut Canvas, i: &Input, dt: f32) {
        let th = self.th();
        let (paste, calm) = (self.paste.clone(), self.calm || self.lite());
        let mut mem = std::mem::take(&mut self.mem);
        self.links.set(false);
        // a click beside a popover closes it
        if i.pressed && i.inside && self.pop.is_some() && !(matches!(self.pop, Some(Pop::Sug)) && self.field_at.has(i.mouse)) {
            self.shut()
        }
        if i.pressed && i.inside && mem.focus != 0 {
            mem.focus = 0
        }
        c.clear();
        self.hot.clear();
        let bd = self.snap.clone();
        let mut u = Ui::new(c, i, &mut mem, th.clone(), dt, bd, &*paste);
        u.calm = calm;
        self.ov_t = u.anim(hid("overview", 0), self.overview as u8 as f32, 13.);
        let p = self.page();
        if self.hole().is_some() {
            u.c.rect(p, th.page)
        } else {
            self.content(&mut u, p)
        }
        if !self.full {
            if self.side {
                self.sidebar(&mut u)
            }
            self.bar(&mut u);
        }
        // selecting and typing in the address field
        let foc = u.m.focus == FIELD;
        self.anim = u.m.animating;
        let blink = u.m.blink;
        let text = u.m.cursor_text;
        u.hold = self.pop.is_some();
        let copy = u.finish();
        self.mem = std::mem::take(&mut mem);
        self.mem.animating = self.anim;
        self.mem.blink = blink;
        self.cursor = if text { Cursor::Text } else if self.links.get() { Cursor::Hand } else { Cursor::Arrow };
        if let Some(s) = copy {
            self.acts.push(Act::Copy(s))
        }
        if !foc && matches!(self.pop, Some(Pop::Sug)) {
            self.shut()
        }
        if self.pop.is_some() && self.pop_t < 1. {
            self.pop_t = if calm { 1. } else { (self.pop_t + dt / 0.18).min(1.) };
            self.anim = true
        }
        if let Some((_, t)) = &mut self.toast {
            *t -= dt;
            self.anim = true;
            if *t < 0. {
                self.toast = None
            }
        }
    }

    // ------------------------------------------------------------ toolbar
    fn hot(&mut self, q: R) -> R {
        self.hot.push(q);
        q
    }
    fn bar(&mut self, u: &mut Ui) {
        let th = u.th.clone();
        let w = self.w;
        u.c.rect(r(0., 0., w, self.top()), th.bar);
        let cy = BAR / 2.;
        let dim = if self.active { 1. } else { 0.55 };
        let left = self.left();
        let mut x = 12.;
        let mut end = w - 10.;
        if left {
            self.hot(r(10., 12., 70., 28.));
            let over = u.over(r(10., 12., 70., 28.));
            for (n, (col, sym, act)) in [(0xff5f57, "x", Act::Close), (0xfebc2e, "minus", Act::Min), (0x28c840, "plus", Act::Max)].into_iter().enumerate() {
                let q = R::center(21. + (th.skin.lights + 8.5) * n as f32, cy, 18., 24.);
                if n == 2 {
                    self.max_at = q
                }
                let e = u.click(hid("light", n), q);
                let on = self.active || over;
                u.c.circle(q.cx(), cy, th.skin.lights / 2., if !on { th.off } else if e.held { rgb(col).mix(Col::BLACK, 0.22) } else { rgb(col) });
                u.c.ring(q.cx(), cy, th.skin.lights / 2. - 0.25, 0.5, Col::BLACK.a(if on { 0.16 } else { 0.08 }));
                if over {
                    u.c.sym_w(sym, q.cx(), cy, 8.5, Col::BLACK.a(0.58), 3.4)
                }
                if e.clicked {
                    self.acts.push(act)
                }
            }
            x = 86.
        } else {
            for (n, (sym, act)) in [("x", Act::Close), (if self.maxed { "copy" } else { "square" }, Act::Max), ("minus", Act::Min)].into_iter().enumerate() {
                let q = self.hot(r(w - 46. * (n + 1) as f32, 0., 46., 34.));
                if n == 1 {
                    self.max_at = q
                }
                let e = u.click(hid("winb", n), q);
                if e.hover {
                    u.c.rect(q, if n == 0 { rgb(0xc42b1c) } else { th.press })
                }
                u.c.sym_w(sym, q.cx(), q.cy(), if n == 1 { 11. } else { 15. }, if n == 0 && e.hover { Col::WHITE } else { th.text.a(0.85 * dim) }, 1.5);
                if e.clicked {
                    self.acts.push(act)
                }
            }
            end = w - 46. * 3. - 10.
        }
        let (web, back, fwd, load, url, starred) = match self.now() {
            Some(t) => (t.web(), t.back, t.fwd, t.load, t.url.clone(), self.s.data.borrow().starred(&t.url)),
            None => return,
        };
        let put = |me: &mut App, u: &mut Ui, x: f32, sym: &str, on: bool, en: bool, c: Cmd| {
            let q = me.hot(R::center(x + 16., cy, 32., 32.));
            if u.icon(hid(sym, 9), q, sym, on, en) {
                me.run(c)
            }
        };
        put(self, u, x, "panel-left", self.side, true, Cmd::Side);
        put(self, u, x + 38., "chevron-left", false, back, Cmd::Back);
        put(self, u, x + 70., "chevron-right", false, fwd, Cmd::Forward);
        let lx = x + 108.;
        end -= 32.;
        let menu = self.hot(R::center(end + 16., cy, 32., 32.));
        if u.icon(hid("menu", 0), menu, "ellipsis", matches!(self.pop, Some(Pop::Menu(..))), true) {
            let m = self.main_menu();
            self.show(Pop::Menu(m, (menu.right(), BAR - 4.)))
        }
        end -= 34.;
        put(self, u, end, "layout-grid", self.overview, true, Cmd::Overview);
        end -= 34.;
        put(self, u, end, "plus", false, true, Cmd::NewTab);
        let (n, got, total) = {
            let d = self.s.dls.borrow();
            let run: Vec<&Dl> = d.iter().filter(|d| d.state == DlState::Run && d.private == self.private).collect();
            (d.iter().filter(|d| d.private == self.private).count(), run.iter().map(|d| d.got).sum::<i64>(), run.iter().map(|d| d.total.max(d.got)).sum::<i64>())
        };
        if n > 0 {
            end -= 34.;
            put(self, u, end, "download", matches!(self.pop, Some(Pop::Downloads)), true, Cmd::Downloads);
            if total > 0 {
                let q = r(end + 6., cy + 12., 20., 3.);
                u.c.rr(q, 1.5, th.press);
                u.c.rr(r(q.x, q.y, 20. * (got as f32 / total as f32).clamp(0.08, 1.), 3.), 1.5, th.blue)
            }
        }
        if self.private {
            let f = F(11.5, SEMI);
            let pw = measure("Private", f) + 38.;
            if end - lx > pw + 260. {
                end -= pw + 8.;
                let q = R::center(end + pw / 2., cy, pw, 24.);
                u.c.rr(q, 12., th.blue.a(0.22));
                u.c.sym("eye-off", q.x + 16., cy, 13., th.blue);
                u.c.text(r(q.x + 27., q.y, pw, q.h), "Private", f, th.blue, Al::L);
            }
        }
        // the address field, in the middle of the window as long as it fits
        let fw = (w - 2. * lx.max(w - end) - 24.).clamp(120., 660.).max((end - lx - 20.).min(420.));
        let fx = (w / 2. - fw / 2.).clamp(lx + 6., (end - 10. - fw).max(lx + 6.));
        let q = self.hot(r(fx, cy - 17., fw, 34.));
        self.field_at = q;
        let foc = u.m.focus == FIELD;
        let fr = th.skin.field;
        let t = u.anim(hid("fieldring", 0), foc as u8 as f32, 22.);
        if t > 0. {
            u.c.rr(q.inset(-3. * t), fr + 3. * t, th.blue.a(0.42 * t))
        }
        let lit = u.over(q) && !foc;
        u.c.rr(q, fr, if foc { th.page } else { th.field.mix(th.text, if lit { 0.035 } else { 0. }) });
        if web && !foc {
            let sh = r(q.x + 3., q.y + 3., 34., 28.);
            let n: u32 = self.now().map_or(0, |t| t.hit.values().sum());
            if u.icon(hid("shield", 0), sh, "shield", matches!(self.pop, Some(Pop::Report)), true) {
                self.run(Cmd::Report)
            }
            if n > 0 {
                let s = if n > 99 { "99+".into() } else { n.to_string() };
                u.c.text(r(sh.right() + 1., q.y, 30., q.h), &s, F(11., MED), th.dim, Al::L);
            }
            let rl = r(q.right() - 37., q.y + 3., 34., 28.);
            if u.icon(hid("reload", 0), rl, if load { "x" } else { "rotate-cw" }, false, true) {
                self.run(Cmd::Reload(0))
            }
            if u.icon(hid("star", 0), rl.off(-32., 0.), if starred { "*star" } else { "star" }, starred, true) {
                self.run(Cmd::Star)
            }
            let f = F(13.5, MED);
            let mid = q.inset(0.);
            let mid = r(mid.x + 74., mid.y, mid.w - 148., mid.h);
            let name = host(&url);
            // what never leaves this computer needs no lock
            let secure = url.starts_with("https:") || local(&name);
            let lead = if secure { 18. } else { measure("Not Secure  ", F(13., REG)) };
            let nw = (measure(&name, f)).min(mid.w - lead);
            let x0 = mid.cx() - (nw + lead) / 2.;
            if secure {
                u.c.sym_w("lock", x0 + 6., q.cy(), 12., th.dim, 2.2)
            } else {
                u.c.text(r(x0, q.y, lead, q.h), "Not Secure", F(13., REG), rgb(0xe0533d), Al::L);
            }
            u.c.text(r(x0 + lead, q.y, nw + 1., q.h), &fit(&name, f, nw + 1., false), f, th.text.a(dim.max(0.7)), Al::L);
            if u.click(hid("fieldhit", 0), mid).clicked {
                self.mem_edit(u)
            }
            if u.over(mid) {
                u.m.cursor_text = true
            }
        } else if foc {
            u.c.sym("search", q.x + 19., q.cy(), 14., th.dim);
            let ty = r(q.x + 35., q.y, q.w - 50., q.h);
            for k in &u.i.keys {
                match k {
                    Key::Down if !self.sugs.is_empty() => self.sel = (self.sel + 1) % self.sugs.len(),
                    Key::Up if !self.sugs.is_empty() => self.sel = (self.sel + self.sugs.len() - 1) % self.sugs.len(),
                    _ => {}
                }
            }
            let mut s = std::mem::take(&mut self.field);
            let (ch, enter) = u.field(FIELD, ty, &mut s, "Search or enter an address", F(13.5, REG));
            self.field = s;
            if ch {
                self.typed = true;
                self.sel = 0;
                let tabs: Vec<_> = self.tabs.iter().filter(|t| t.id != self.cur && t.web()).map(|t| (t.id, t.name(), t.url.clone())).collect();
                let none = History::default();
                let h = self.s.hist.borrow();
                self.sugs = suggest(&self.field, &self.s.data.borrow(), if self.private { &none } else { &h }, &tabs);
                drop(h);
                if self.sugs.is_empty() {
                    self.shut()
                } else if !matches!(self.pop, Some(Pop::Sug)) {
                    self.show(Pop::Sug)
                }
            }
            if enter {
                let s = if self.typed { self.sugs.get(self.sel).cloned() } else { None };
                self.take(u, s)
            }
        } else {
            let own = match url.as_str() {
                SETTINGS => "Settings",
                HISTORY => "History",
                _ => "",
            };
            let hint = "Search or enter an address";
            let (s, sym, col) = if own.is_empty() { (hint, "search", th.dim) } else { (own, if url == SETTINGS { "settings" } else { "history" }, th.text) };
            let f = F(13.5, if own.is_empty() { REG } else { MED });
            let tw = measure(s, f).min(q.w - 60.);
            u.c.sym(sym, q.cx() - tw / 2. - 6., q.cy(), 14., th.dim);
            u.c.text(r(q.cx() - tw / 2. + 8., q.y, tw + 2., q.h), s, f, col, Al::L);
            if u.click(hid("fieldhit", 0), q).clicked {
                self.mem_edit(u)
            }
            if u.over(q) {
                u.m.cursor_text = true
            }
        }
        // how far along the page is; the engine doesn't say, so this creeps and then runs out
        let fade = u.anim(hid("prog", 0), (load && web) as u8 as f32, if load { 30. } else { 7. });
        if load && web {
            self.prog += (0.9 - self.prog) * (1. - (-0.9 * u.dt).exp());
            u.m.animating = true
        } else if fade > 0. {
            self.prog += (1. - self.prog) * (1. - (-26. * u.dt).exp())
        }
        if fade > 0. && web {
            u.c.push(q, fade);
            u.c.push(r(q.x, q.bottom() - 2.5, q.w * self.prog, 2.5), 1.);
            u.c.rr(q, fr, th.blue);
            u.c.pop();
            u.c.pop()
        }
        if self.tabs.len() > 1 {
            self.strip(u)
        }
        let y = self.top();
        u.c.rect(r(0., y - 0.5, w, 0.5), th.line);
    }
    /// `edit`, while the toolkit's memory is lent out.
    fn mem_edit(&mut self, u: &mut Ui) {
        self.edit();
        std::mem::swap(&mut self.mem.focus, &mut u.m.focus);
        (u.m.caret, u.m.mark) = (self.mem.caret, self.mem.mark);
        self.mem.focus = 0
    }
    fn take(&mut self, u: &mut Ui, s: Option<Sug>) {
        match s {
            Some(Sug::Tab { id, .. }) => {
                let from = self.cur;
                self.pick(id);
                if self.tab(from).is_some_and(|t| t.url.is_empty()) {
                    self.close(from)
                }
            }
            s => {
                let a = s.map_or_else(|| address(&self.field, &self.s.data.borrow().search), |s| s.url().to_string());
                if !a.is_empty() {
                    self.go(self.cur, &a)
                }
            }
        }
        u.m.focus = self.mem.focus
    }
    fn strip(&mut self, u: &mut Ui) {
        let th = u.th.clone();
        let q = r(10., BAR - 2., self.w - 20., STRIP - 6.);
        u.c.rr(q, th.skin.tab + 3., th.strip);
        let n = self.tabs.len();
        let (pad, id) = (3., hid("strip", 0));
        let tw = ((q.w - pad * 2.) / n as f32).max(84.);
        let tall = tw * n as f32;
        // the wheel, or a tab chosen out of sight, moves the strip
        let max = (tall - q.w + pad * 2.).max(0.);
        let over = u.over(q);
        let s = u.m.scroll.entry(id).or_default();
        if over && u.i.wheel != 0. {
            s.1 -= u.i.wheel
        }
        let at = self.tabs.iter().position(|t| t.id == self.cur).unwrap_or(0) as f32 * tw;
        let key = u.m.anim.insert(hid("strip-at", 0), at);
        if key != Some(at) {
            s.1 = s.1.clamp((at + tw - q.w + pad * 2.).min(at).max(0.), at)
        }
        s.1 = s.1.clamp(0., max);
        s.0 += (s.1 - s.0) * (1. - (-20. * u.dt).exp());
        if (s.0 - s.1).abs() < 0.4 { s.0 = s.1 } else { u.m.animating = true }
        let off = s.0;
        u.clip_push(q.inset(0.));
        let mut x = q.x + pad - off;
        let (mut cmd, mut swap) = (None, None);
        let ids: Vec<u32> = self.tabs.iter().map(|t| t.id).collect();
        // the chosen tab goes on top, so it is drawn last
        for pass in 0..2 {
            x = if pass == 1 { q.x + pad - off } else { x };
            for (i, id) in ids.iter().enumerate() {
                let g = u.anim(hid("tabw", *id as usize), 1., 14.);
                let home = x;
                x += tw * g;
                let on = *id == self.cur;
                if on != (pass == 1) {
                    continue;
                }
                let sx = u.anim_from(hid("tabx", *id as usize), home, home, 20.);
                let mut tq = r(sx + 1., q.y + 3., tw * g - 2., q.h - 6.);
                if let Some((d, grip)) = self.drag.filter(|d| d.0 == *id) {
                    if u.i.down {
                        tq.x = (u.i.mouse.0 - grip).clamp(q.x + pad, q.right() - pad - tq.w);
                        u.m.anim.insert(hid("tabx", d as usize), tq.x - 1.);
                        let to = (((tq.cx() - q.x - pad + off) / tw) as usize).min(n - 1);
                        if to != i {
                            swap = Some((i, to))
                        }
                    } else {
                        self.drag = None
                    }
                }
                let hit = self.hot(tq);
                let t = &self.tabs[i];
                let xq = R::center(tq.x + 15., tq.cy(), 18., 18.);
                let hov = u.over(hit) && u.m.active == 0;
                let close = (hov || on && u.over(hit)) && tw > 60.;
                let shut = close && u.click(hid("tabclose", *id as usize), xq).clicked;
                let e = u.click(hid("tab", *id as usize), hit);
                if on {
                    u.c.shadow(tq, th.skin.tab, 5., 1., Col::BLACK.a(if th.dark { 0.34 } else { 0.13 }));
                    u.c.rr(tq, th.skin.tab, th.card)
                } else if hov {
                    u.c.rr(tq, th.skin.tab, th.hover)
                }
                if shut || e.middle {
                    cmd = Some(Cmd::CloseTab(*id))
                } else if e.down && !on && !(close && xq.has(u.i.mouse)) {
                    cmd = Some(Cmd::Pick(*id))
                }
                if e.held && on && (u.i.mouse.0 - u.m.press_at.0).abs() > 5. && self.drag.is_none() {
                    self.drag = Some((*id, u.m.press_at.0 - tq.x))
                }
                if e.right {
                    let mut m = vec![it("rotate-cw", "Reload", "Ctrl+R", Cmd::Reload(*id)), it("copy", "Duplicate", "", Cmd::Dup(*id))];
                    if t.audio || t.muted {
                        m.push(it(if t.muted { "volume-2" } else { "volume-x" }, if t.muted { "Unmute Tab" } else { "Mute Tab" }, "", Cmd::Mute(*id)))
                    }
                    m.extend([Item::Line, it("x", "Close Tab", "Ctrl+W", Cmd::CloseTab(*id)), it("", "Close Other Tabs", "", Cmd::CloseOthers(*id))]);
                    self.show(Pop::Menu(m, u.i.mouse));
                    continue;
                }
                if close {
                    if u.over(xq) {
                        u.c.rr(xq, 9., th.press)
                    }
                    u.c.sym_w("x", xq.cx(), xq.cy(), 11., th.text.a(0.7), 2.6)
                }
                let sound = t.audio || t.muted;
                if sound {
                    let vq = R::center(tq.right() - 16., tq.cy(), 20., 20.);
                    if u.click(hid("tabmute", *id as usize), vq).clicked {
                        cmd = Some(Cmd::Mute(*id))
                    }
                    u.c.sym(if t.muted { "volume-x" } else { "volume-2" }, vq.cx(), vq.cy(), 13., if t.muted { th.dim } else { th.blue })
                }
                let f = F(12., if on { MED } else { REG });
                let name = t.name();
                let room = r(tq.x + 28., tq.y, (tq.w - 56.).max(0.), tq.h);
                let ic = 20.;
                let nw = measure(&name, f).min((room.w - ic).max(0.));
                let x0 = room.cx() - (nw + ic) / 2.;
                self.site(u, R::center(x0 + 7., tq.cy(), 14., 14.), t);
                u.c.text(r(x0 + ic, tq.y, nw + 1., tq.h), &name, f, if on { th.text } else { th.dim }, Al::L);
            }
        }
        u.clip_pop();
        if let Some((a, b)) = swap {
            let t = self.tabs.remove(a);
            self.tabs.insert(b, t)
        }
        if let Some(c) = cmd {
            self.run(c);
            u.m.focus = self.mem.focus;
            (u.m.caret, u.m.mark) = (self.mem.caret, self.mem.mark)
        }
    }
    /// A tab's small icon.
    fn site(&self, u: &mut Ui, q: R, t: &Tab) {
        let th = &u.th;
        let sym = match t.url.as_str() {
            "" => "star",
            SETTINGS => "settings",
            HISTORY => "history",
            _ => "globe",
        };
        match t.icon.clone().or_else(|| if t.web() && !self.private { self.s.icon(&host(&t.url)) } else { None }) {
            Some(p) if t.web() => u.c.image_rr(&p, q, q.w * 0.2, 1.),
            _ => u.c.sym(sym, q.cx(), q.cy(), q.w * 0.96, th.dim),
        }
    }
    /// A site's tile: its own icon, or its first letter on a color of its own.
    fn tile(&self, u: &mut Ui, q: R, url: &str, name: &str) {
        let h = host(url);
        let rad = q.w * 0.24;
        u.c.shadow(q, rad, q.w * 0.16, q.w * 0.05, Col::BLACK.a(0.20));
        if let Some(p) = self.s.icon(&h) {
            u.c.rr(q, rad, Col::WHITE);
            let k = if p.width() >= 96 { q.w } else { (q.w * 0.56).min(p.width() as f32 / u.c.s * 2.) };
            u.c.image_rr(&p, R::center(q.cx(), q.cy(), k, k), if k == q.w { rad } else { 2. }, 1.)
        } else {
            let (a, b) = hue(&h);
            u.c.rr_grad(q, rad, a, b, false);
            let l = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().to_string();
            u.c.text(q, &l, F(q.w * 0.46, SEMI), Col::WHITE, Al::C);
        }
        u.c.stroke(q.inset(0.25), rad, 0.5, Col::BLACK.a(0.10))
    }
    fn main_menu(&self) -> Vec<Item> {
        let web = self.now().is_some_and(|t| t.web());
        let on = |sym, name: &str, key, c| if web { it(sym, name, key, c) } else { Item::Off(sym, name.into()) };
        vec![
            it("plus", "New Tab", "Ctrl+T", Cmd::NewTab),
            it("app-window", "New Window", "Ctrl+N", Cmd::NewWindow),
            it("eye-off", "New Private Window", "Ctrl+Shift+N", Cmd::NewPrivate),
            Item::Line,
            it("bookmark", "Bookmarks", "Ctrl+B", Cmd::Side),
            it("history", "History", "Ctrl+H", Cmd::History),
            it("download", "Downloads", "Ctrl+J", Cmd::Downloads),
            if self.closed.is_empty() { Item::Off("undo-2", "Reopen Closed Tab".into()) } else { it("undo-2", "Reopen Closed Tab", "Ctrl+Shift+T", Cmd::Reopen) },
            Item::Line,
            Item::Zoom,
            on("search", "Find on Page", "Ctrl+F", Cmd::Find),
            on("printer", "Print…", "Ctrl+P", Cmd::Print),
            on("link", "Copy Address", "", Cmd::Copy(self.now().map_or(String::new(), |t| t.url.clone()))),
            Item::Line,
            it("shield", "Privacy Report", "", Cmd::Report),
            it("settings", "Settings", "Ctrl+,", Cmd::Settings),
        ]
    }

    // ------------------------------------------------------------ sidebar
    fn sidebar(&mut self, u: &mut Ui) {
        let th = u.th.clone();
        let p = self.page();
        let q = r(0., p.y, p.x, p.h);
        u.c.rect(q, th.bar);
        u.c.rect(r(q.right() - 0.5, q.y, 0.5, q.h), th.line);
        let faves = self.s.data.borrow().faves.clone();
        let foot = 88.;
        let list = r(q.x, q.y, q.w, q.h - foot);
        let tall = 22. + 30. + self.tabs.len() as f32 * 34. + 20. + 30. + faves.len().max(1) as f32 * 34. + 12.;
        let id = hid("side", 0);
        let mut y = list.y - u.scroll(id, list, tall) + 10.;
        u.clip_push(list);
        let mut cmd = None;
        let head = |u: &mut Ui, y: f32, s: &str| {
            u.c.text(r(q.x + 18., y, q.w - 36., 26.), s, F(11.5, SEMI), th.dim, Al::L);
        };
        head(u, y, "Open Tabs");
        y += 30.;
        for t in &self.tabs {
            let rq = r(q.x + 10., y, q.w - 20., 32.);
            y += 34.;
            let on = t.id == self.cur;
            let e = u.click(hid("sidetab", t.id as usize), rq);
            if on || e.hover {
                u.c.rr(rq, 9., if on { th.press } else { th.hover })
            }
            self.site(u, R::center(rq.x + 17., rq.cy(), 16., 16.), t);
            u.c.text(r(rq.x + 33., rq.y, rq.w - 60., rq.h), &t.name(), F(13., if on { MED } else { REG }), th.text, Al::L);
            if e.hover {
                let xq = R::center(rq.right() - 16., rq.cy(), 20., 20.);
                u.c.sym_w("x", xq.cx(), xq.cy(), 12., th.dim, 2.4);
                if xq.has(u.i.mouse) && e.clicked {
                    cmd = Some(Cmd::CloseTab(t.id));
                    continue;
                }
            }
            if e.clicked {
                cmd = Some(Cmd::Pick(t.id))
            } else if e.middle {
                cmd = Some(Cmd::CloseTab(t.id))
            }
        }
        y += 16.;
        head(u, y, "Bookmarks");
        y += 30.;
        if faves.is_empty() {
            u.c.text(r(q.x + 18., y, q.w - 36., 28.), "Press the star on a page to keep it.", F(12.5, REG), th.faint, Al::L);
        }
        for (i, f) in faves.iter().enumerate() {
            let rq = r(q.x + 10., y, q.w - 20., 32.);
            y += 34.;
            if y < list.y || rq.y > list.bottom() {
                continue;
            }
            let e = u.click(hid("sidefave", i), rq);
            if e.hover {
                u.c.rr(rq, 9., th.hover)
            }
            self.tile(u, R::center(rq.x + 17., rq.cy(), 18., 18.), &f.url, &f.name);
            u.c.text(r(rq.x + 34., rq.y, rq.w - 42., rq.h), &f.name, F(13., REG), th.text, Al::L);
            if e.clicked {
                cmd = Some(if u.i.ctrl { Cmd::Open(f.url.clone()) } else { Cmd::Go(f.url.clone()) })
            } else if e.middle {
                cmd = Some(Cmd::Open(f.url.clone()))
            } else if e.right {
                self.show(Pop::Menu(fave_menu(&f.url), u.i.mouse))
            }
        }
        u.clip_pop();
        u.bar(id, list, tall);
        u.c.rect(r(q.x, list.bottom(), q.w - 0.5, 0.5), th.line);
        for (i, (sym, s, c)) in [("history", "History", Cmd::History), ("settings", "Settings", Cmd::Settings)].into_iter().enumerate() {
            let rq = r(q.x + 10., list.bottom() + 9. + 35. * i as f32, q.w - 20., 32.);
            let e = u.click(hid("sidefoot", i), rq);
            if e.hover {
                u.c.rr(rq, 9., th.hover)
            }
            u.c.sym(sym, rq.x + 17., rq.cy(), 16., th.dim);
            u.c.text(r(rq.x + 33., rq.y, rq.w, rq.h), s, F(13., REG), th.text, Al::L);
            if e.clicked {
                cmd = Some(c)
            }
        }
        if let Some(c) = cmd {
            self.run(c);
            u.m.focus = self.mem.focus
        }
    }

    // ------------------------------------------------------------ pages of our own
    fn content(&mut self, u: &mut Ui, p: R) {
        let Some(t) = self.now() else { return };
        let (url, failed) = (t.url.clone(), t.failed.clone());
        u.clip_push(p);
        if self.overview || self.ov_t > 0.01 {
            self.over_view(u, p)
        } else if let Some(why) = failed {
            self.fail_page(u, p, &url, &why)
        } else if url == SETTINGS {
            self.settings(u, p)
        } else if url == HISTORY {
            self.history(u, p)
        } else {
            self.start(u, p)
        }
        u.clip_pop();
        if let Some((s, t)) = &self.toast {
            let f = F(13., MED);
            let w = measure(s, f) + 40.;
            let q = R::center(p.cx(), p.bottom() - 40., w, 36.);
            u.c.push(q.inset(-20.), (t * 5.).min(1.));
            u.c.shadow(q, 18., 20., 6., Col::BLACK.a(0.25));
            u.c.rr(q, 18., u.th.text);
            u.c.text(q, s, f, u.th.page, Al::C);
            u.c.pop()
        }
    }
    /// The landscape at the size of the page, remade once the size has settled.
    fn scene(&mut self, u: &mut Ui, p: R) -> (Arc<Pixmap>, Arc<Backdrop>) {
        let k = u.c.s;
        let want = (u.th.dark, (p.w * k).round() as u32, (p.h * k).round() as u32, u.th.skin.scene);
        let ok = self.land.as_ref().is_some_and(|l| l.2 == want);
        if !ok {
            let v = crate::art::landscape(want.1, want.2, want.0, self.private, want.3);
            let bd = Backdrop::new(&v, p.x * k, p.y * k, 26. * k);
            self.land = Some((v, bd, want))
        }
        let l = self.land.as_ref().unwrap();
        (l.0.clone(), l.1.clone())
    }
    /// Lets go of what only the start page needs.
    pub fn rest(&mut self) {
        if self.now().is_some_and(|t| t.web()) {
            self.land = None
        }
        self.s.icons.borrow_mut().retain(|_, v| v.is_some());
    }
    fn start(&mut self, u: &mut Ui, p: R) {
        let th = u.th.clone();
        let (land, bd) = self.scene(u, p);
        u.c.image(&land, p, 1.);
        let cw = (p.w - 64.).min(760.);
        let x = p.cx() - cw / 2.;
        let cols = ((cw / 108.) as usize).max(2);
        let step = cw / cols as f32;
        let (faves, weekly, level) = {
            let mut d = self.s.data.borrow_mut();
            let n = d.front();
            (d.faves[..n].to_vec(), d.week(), d.level)
        };
        let often = if self.private { vec![] } else { self.s.hist.borrow().often(cols, &faves) };
        let rows = faves.len().div_ceil(cols).max(1);
        let tall = 60. + 44. + rows as f32 * 112. + if often.is_empty() { 0. } else { 44. + 112. } + 34. + 92. + 50. + if self.private { 120. } else { 0. };
        let id = hid("start", self.cur as usize);
        let lift = ((p.h - tall) * 0.36).max(0.);
        let mut y = p.y + lift + 48. - u.scroll(id, p, tall);
        let mut cmd = None;
        let head = |u: &mut Ui, y: f32, s: &str| {
            u.c.text(r(x + 6., y, cw, 30.), s, F(20., BOLD), th.text, Al::L);
        };
        if self.private {
            let q = r(x, y, cw, 96.);
            u.c.glass(q, 22., &bd, th.tile);
            u.c.sym("eye-off", q.x + 36., q.cy(), 26., th.blue);
            u.c.text(r(q.x + 68., q.y + 18., cw - 90., 22.), "Private window", F(15., SEMI), th.text, Al::L);
            u.c.para(r(q.x + 68., q.y + 42., cw - 90., 40.), "No history, cookies or site data stay behind once every private window is closed. Your provider and the sites you visit can still see you.", F(12.5, REG), th.text.a(0.78), 18., 2, Al::L);
            y += 120.
        }
        head(u, y, "Favorites");
        y += 44.;
        if faves.is_empty() {
            u.c.text(r(x + 6., y, cw, 24.), "Press the star on any page to keep it here.", F(13.5, REG), th.text.a(0.75), Al::L);
        }
        let grid = |me: &mut App, u: &mut Ui, y: f32, i: usize, url: &str, name: &str, fave: bool| {
            let q = r(x + step * (i % cols) as f32, y + 112. * (i / cols) as f32, step, 104.);
            let salt = if fave { "fave" } else { "often" };
            let key = hid(url, 77 + fave as usize);
            let (mut gx, mut gy) = (u.anim_from(key, q.x, q.x, 18.), u.anim_from(key ^ 2, q.y - y, q.y - y, 18.) + y);
            let e = u.click(hid(salt, i), q);
            let mut lift = 1.;
            if let Some((_, grip)) = me.drag_fave.filter(|d| fave && d.0 == i) {
                (gx, gy) = (u.i.mouse.0 - grip.0, u.i.mouse.1 - grip.1);
                u.m.anim.insert(key, gx);
                u.m.anim.insert(key ^ 2, gy - y);
                lift = 1.08
            }
            let t = u.anim(hid(salt, i) ^ 0x99, e.hover as u8 as f32, 16.);
            let k = 66. * lift * (1. + 0.05 * t) * if e.held { 0.96 } else { 1. };
            me.tile(u, R::center(gx + step / 2., gy + 38., k, k), url, name);
            u.c.text(r(gx + 4., gy + 79., step - 8., 20.), name, F(12.5, MED), th.text, Al::C);
            if e.hover {
                me.links.set(true)
            }
            if fave && e.held && (u.i.mouse.0 - u.m.press_at.0).hypot(u.i.mouse.1 - u.m.press_at.1) > 7. && me.drag_fave.is_none() {
                me.drag_fave = Some((i, (u.m.press_at.0 - q.x, u.m.press_at.1 - q.y)))
            }
            e
        };
        let dragged = self.drag_fave.map(|d| d.0);
        for i in (0..faves.len()).filter(|i| Some(*i) != dragged).chain(dragged.filter(|i| *i < faves.len())) {
            let f = &faves[i];
            let e = grid(self, u, y, i, &f.url, &f.name, true);
            if e.clicked && self.drag_fave.is_none() {
                cmd = Some(if u.i.ctrl { Cmd::Open(f.url.clone()) } else { Cmd::Go(f.url.clone()) })
            } else if e.middle {
                cmd = Some(Cmd::Open(f.url.clone()))
            } else if e.right {
                self.show(Pop::Menu(fave_menu(&f.url), u.i.mouse))
            }
        }
        if let Some((i, grip)) = self.drag_fave {
            u.m.animating = true;
            let (cx, cy) = (u.i.mouse.0 - grip.0 + step / 2., u.i.mouse.1 - grip.1 + 52.);
            let to = (((cy - y) / 112.).max(0.) as usize * cols + (((cx - x) / step).max(0.) as usize).min(cols - 1)).min(faves.len().max(1) - 1);
            if to != i && i < faves.len() {
                let mut d = self.s.data.borrow_mut();
                let f = d.faves.remove(i);
                d.faves.insert(to, f);
                self.drag_fave = Some((to, grip));
                drop(d);
                self.touch();
                u.m.active = hid("fave", to)
            }
            if !u.i.down {
                self.drag_fave = None
            }
        }
        y += rows as f32 * 112.;
        if !often.is_empty() {
            head(u, y, "Often Visited");
            y += 44.;
            for (i, v) in often.iter().enumerate() {
                let e = grid(self, u, y, i, &v.url, if v.title.is_empty() { &v.url } else { &v.title }, false);
                if e.clicked {
                    cmd = Some(if u.i.ctrl { Cmd::Open(v.url.clone()) } else { Cmd::Go(v.url.clone()) })
                } else if e.middle {
                    cmd = Some(Cmd::Open(v.url.clone()))
                } else if e.right {
                    self.show(Pop::Menu(vec![it("plus", "Open in New Tab", "", Cmd::Open(v.url.clone())), it("trash-2", "Remove from History", "", Cmd::Forget(v.url.clone()))], u.i.mouse))
                }
            }
            y += 112.
        }
        y += 14.;
        let q = r(x, y, cw, 76.);
        let e = u.click(hid("reportcard", 0), q);
        let mut g = th.tile;
        if e.hover {
            g.tint = g.tint.a(1.25);
            self.links.set(true)
        }
        u.c.shadow(q, 22., 24., 8., Col::BLACK.a(0.12));
        u.c.glass(q, 22., &bd, g);
        let b = R::center(q.x + 40., q.cy(), 42., 42.);
        u.c.rr_grad(b, 12., rgb(0x62bdff), rgb(0x0a6bf0), false);
        u.c.sym_w("shield", b.cx(), b.cy(), 23., Col::WHITE, 1.9);
        u.c.text(r(q.x + 76., q.y + 17., cw - 120., 20.), "Privacy Report", F(14., SEMI), th.text, Al::L);
        let s = if level == 0 && weekly.total == 0 {
            "Tracker prevention is set to Light, so known trackers aren’t counted.".into()
        } else if weekly.total > 0 {
            format!("{} from {} stopped in the last seven days.", plural(weekly.total as usize, "request"), plural(weekly.list.len(), "company").replace("companys", "companies"))
        } else {
            "Ads and trackers are stopped as you browse. What’s been stopped shows up here.".into()
        };
        u.c.text(r(q.x + 76., q.y + 39., cw - 120., 20.), &s, F(13., REG), th.text.a(0.78), Al::L);
        u.c.sym("chevron-right", q.right() - 26., q.cy(), 17., th.text.a(0.45));
        if e.clicked {
            cmd = Some(Cmd::Report)
        }
        u.bar(id, p, tall);
        if let Some(c) = cmd {
            self.run(c);
            u.m.focus = self.mem.focus
        }
    }
    fn fail_page(&mut self, u: &mut Ui, p: R, url: &str, why: &str) {
        let th = u.th.clone();
        u.c.rect(p, th.page);
        let cy = p.y + p.h * 0.42;
        u.c.sym_w("circle-alert", p.cx(), cy - 74., 44., th.faint, 1.4);
        u.c.text(r(p.x + 30., cy - 34., p.w - 60., 30.), &format!("Wayfarer can’t open {}", host(url)), F(21., SEMI), th.text, Al::C);
        let w = (p.w - 60.).min(460.);
        let ph = u.c.para(r(p.cx() - w / 2., cy + 4., w, 60.), why, F(13.5, REG), th.dim, 20., 4, Al::C);
        let engine = why.contains("isn’t installed");
        let plain = url.starts_with("https:") && !why.contains("certificate") && !why.contains("engine") && !engine;
        let by = cy + 22. + ph;
        let bw = if engine { 150. } else { 174. };
        let bx = if plain || engine { p.cx() - (130. + bw) / 2. } else { p.cx() - 60. };
        if u.button(hid("again", 0), r(bx, by, 120., 34.), "Try Again", !engine) {
            self.run(Cmd::Reload(0))
        }
        if engine && u.button(hid("getwv", 0), r(bx + 130., by, bw, 34.), "Get It From Microsoft", true) {
            self.acts.push(Act::Engine)
        }
        if plain && u.button(hid("plain", 0), r(bx + 130., by, bw, 34.), "Try Without Encryption", false) {
            let a = url.replacen("https:", "http:", 1);
            let cur = self.cur;
            if let Some(t) = self.tab(cur) {
                t.plain = true
            }
            self.go(cur, &a)
        }
    }
    fn group(&self, u: &mut Ui, x: f32, y: f32, w: f32, title: &str, rows: &[f32]) -> f32 {
        u.c.text(r(x + 4., y, w, 24.), title, F(13., SEMI), u.th.dim, Al::L);
        let q = r(x, y + 30., w, rows.iter().sum());
        u.c.rr(q, 14., u.th.group);
        let mut ly = q.y;
        for h in &rows[..rows.len() - 1] {
            ly += h;
            u.c.rect(r(x + 18., ly - 0.25, w - 36., 0.5), u.th.line)
        }
        q.y
    }
    fn settings(&mut self, u: &mut Ui, p: R) {
        let th = u.th.clone();
        u.c.rect(p, th.page);
        let w = (p.w - 56.).min(660.);
        let x = p.cx() - w / 2.;
        let tall = 1438. + 336. - 0. + 142. + 56. + 112. + 56. * self.exts.len() as f32 + if self.found.is_empty() { 0. } else { 60. + 56. * self.found.len() as f32 };
        let id = hid("settings", 0);
        let mut y = p.y + 34. - u.scroll(id, p, tall);
        u.c.text(r(x, y, w, 40.), "Settings", F(28., BOLD), th.text, Al::L);
        y += 62.;
        let d = self.s.data.borrow().clone();
        let mut set: Vec<Box<dyn FnOnce(&mut Data)>> = vec![];
        let lab = |u: &mut Ui, y: f32, h: f32, a: &str, b: &str, room: f32| {
            let tw = w - 36. - room;
            if b.is_empty() {
                u.c.text(r(x + 18., y, tw, h), a, F(13.5, MED), th.text, Al::L);
            } else {
                u.c.text(r(x + 18., y + h / 2. - 20., tw, 20.), a, F(13.5, MED), th.text, Al::L);
                u.c.text(r(x + 18., y + h / 2., tw, 18.), b, F(12., REG), th.dim, Al::L);
            }
        };
        let rx = x + w - 18.;
        // --- general
        let g = self.group(u, x, y, w, "General", &[56., 56., 56.]);
        lab(u, g, 56., "Search engine", "What the address field asks when you type words", 190.);
        let q = r(rx - 170., g + 12., 170., 32.);
        let e = u.click(hid("engine", 0), q);
        u.c.rr(q, 16., if e.hover { th.press } else { th.hover });
        u.c.text(r(q.x + 14., q.y, q.w - 40., q.h), d.engine(), F(13., MED), th.text, Al::L);
        u.c.sym("chevron-right", q.right() - 17., q.cy(), 14., th.dim);
        if e.clicked {
            let m = ENGINES.iter().map(|e| it(if e.1 == d.search { "check" } else { "" }, e.0, "", Cmd::Copy(format!("\0{}", e.1)))).collect();
            self.show(Pop::Menu(m, (q.x, q.bottom() + 4.)))
        }
        lab(u, g + 56., 56., "Reopen last time’s tabs", "When Wayfarer starts", 60.);
        if u.toggle(hid("set", 1), rx - 20., g + 84., d.reopen) {
            set.push(Box::new(|d| d.reopen = !d.reopen))
        }
        let (a, b) = if self.is_default { ("Wayfarer is your default browser", "Links from other apps open here") } else { ("Default browser", "Windows asks you to confirm the change in its own Settings") };
        lab(u, g + 112., 56., a, b, 130.);
        if self.is_default {
            u.c.sym("check", rx - 12., g + 140., 18., th.blue)
        } else if u.button(hid("default", 0), r(rx - 118., g + 124., 118., 32.), "Make Default…", false) {
            self.acts.push(Act::Default)
        }
        y = g + 168. + 30.;
        // --- other browsers
        if !self.found.is_empty() {
            let g = self.group(u, x, y, w, "From Your Other Browsers", &vec![56.; self.found.len()]);
            for (i, (s, said, busy)) in self.found.clone().into_iter().enumerate() {
                let yy = g + 56. * i as f32;
                let b = if said.is_empty() { format!("Bookmarks and history. Passwords stay locked in {}", s.name) } else { said };
                lab(u, yy, 56., s.name, &b, 130.);
                if !busy && u.button(hid("bring", i), r(rx - 118., yy + 12., 118., 32.), "Bring Over", false) {
                    self.acts.push(Act::Bring(i))
                }
            }
            y = g + 56. * self.found.len() as f32 + 30.;
        }
        // --- appearance
        let g = self.group(u, x, y, w, "Appearance", &[128., 56., 56.]);
        u.c.text(r(x + 18., g + 10., w - 36., 20.), "Style", F(13.5, MED), th.text, Al::L);
        let mut st: Vec<(&str, Style)> = STYLES.to_vec();
        if self.shell.is_some() {
            st.insert(0, ("Simple Shell", Style::Match))
        }
        let now = if d.style == Style::Match && self.shell.is_none() { Style::GoldenGate } else { d.style };
        let step = (w - 36.) / st.len() as f32;
        for (i, (n, s)) in st.into_iter().enumerate() {
            let q = r(x + 18. + step * i as f32, g + 38., step - 10., 80.);
            let e = u.click(hid("style", i), q);
            let sk = Skin::new(s);
            let pic = r(q.x, q.y, q.w, 54.);
            if s == now {
                u.c.stroke(pic.inset(-2.5), 11.5, 2.5, th.blue)
            }
            u.c.cover(&crate::art::thumb(if s == Style::Match { 0 } else { sk.scene }, th.dark), pic, 9.);
            u.c.rr4(r(pic.x, pic.y, pic.w, 15.), [9., 9., 0., 0.], th.bar);
            for k in 0..3 {
                u.c.circle(pic.x + 9. + 6. * k as f32, pic.y + 7.5, 2., rgb([0xff5f57, 0xfebc2e, 0x28c840][k]))
            }
            u.c.rr(R::center(pic.cx() + 6., pic.y + 7.5, pic.w * 0.42, 7.), sk.field * 0.21, th.field);
            u.c.stroke(pic.inset(0.25), 9., 0.5, th.line);
            u.c.text(r(q.x - 4., pic.bottom() + 7., q.w + 8., 18.), n, F(12., if s == now { SEMI } else { REG }), th.text, Al::C);
            if e.clicked {
                set.push(Box::new(move |d| d.style = s))
            }
        }
        let g = g + 128.;
        lab(u, g, 56., "Colors", "Also what websites are asked to use", 250.);
        let k = [Look::Auto, Look::Light, Look::Dark];
        if let Some(i) = u.seg(hid("look", 0), r(rx - 230., g + 12., 230., 32.), &["Auto", "Light", "Dark"], k.iter().position(|l| *l == d.look).unwrap()) {
            set.push(Box::new(move |d| d.look = k[i]));
            self.acts.push(Act::Level)
        }
        lab(u, g + 56., 56., "Window buttons", "On the left as on a Mac, or on the right as on Windows", 190.);
        if let Some(i) = u.seg(hid("buttons", 0), r(rx - 170., g + 68., 170., 32.), &["Left", "Right"], (d.buttons == Buttons::Right) as usize) {
            set.push(Box::new(move |d| d.buttons = if i == 0 { Buttons::Left } else { Buttons::Right }))
        }
        y = g + 112. + 30.;
        // --- privacy
        type Bit = (&'static str, &'static str, bool, fn(&mut Data));
        let bits: [Bit; 10] = [
            ("Block ads", "Adverts never load. You can allow them for a site under the shield", d.ads, |d| d.ads = !d.ads),
            ("Always try the encrypted page first", "And ask before opening one without encryption", d.https, |d| d.https = !d.https),
            ("Clean links", "Removes the tails like utm_source and fbclid that follow you from site to site", d.strip, |d| d.strip = !d.strip),
            ("Ask websites not to sell or share your data", "Sends the Global Privacy Control signal", d.gpc, |d| d.gpc = !d.gpc),
            ("Turn down notification requests", "Sites don’t get to ask", d.no_notify, |d| d.no_notify = !d.no_notify),
            ("Hide your network address in calls", "From the next start. Turn off if a video call won’t connect", d.webrtc, |d| d.webrtc = !d.webrtc),
            ("Keep crash reports to yourself", "From the next start. The page engine’s reports would go to Microsoft", d.no_crash, |d| d.no_crash = !d.no_crash),
            ("Warn about dangerous sites and files", "Microsoft SmartScreen checks addresses for this", d.smart, |d| d.smart = !d.smart),
            ("Remember history", "Kept only on this computer; also used for suggestions", d.keep_history, |d| d.keep_history = !d.keep_history),
            ("Offer to save passwords", "Kept by the page engine, locked to your Windows account", d.passwords, |d| d.passwords = !d.passwords),
        ];
        let g = self.group(u, x, y, w, "Privacy", &[84., 56., 56., 56., 56., 56., 56., 56., 56., 56., 56., 56., 56.]);
        lab(u, g + 4., 44., "Tracker prevention", "", 290.);
        if let Some(i) = u.seg(hid("level", 1), r(rx - 270., g + 12., 270., 32.), &["Light", "Moderate", "Strict"], d.level.min(2) as usize) {
            set.push(Box::new(move |d| d.level = i as u8));
            self.acts.push(Act::Level)
        }
        u.c.text(r(x + 18., g + 53., w - 36., 18.), MODES[d.level.min(2) as usize].1, F(12., REG), th.dim, Al::L);
        let mut rows = |me: &mut App, u: &mut Ui, g: f32, bits: &[Bit], salt: usize| {
            for (i, (a, b, on, f)) in bits.iter().enumerate() {
                let yy = g + 56. * i as f32;
                lab(u, yy, 56., a, b, 60.);
                if u.toggle(hid("bit", salt + i), rx - 20., yy + 28., *on) {
                    let f = *f;
                    set.push(Box::new(move |d| f(d)));
                    me.acts.push(Act::Level)
                }
            }
        };
        rows(self, u, g + 84., &bits, 0);
        for (i, (a, b, ask)) in [("History", "Every page in the list, and the suggestions made from it", Ask::History), ("Website data", "Cookies, sign-ins and stored files of every site", Ask::Data)].into_iter().enumerate() {
            let yy = g + 84. + 56. * (10 + i) as f32;
            lab(u, yy, 56., a, b, 110.);
            if u.button(hid("clear", i), r(rx - 88., yy + 12., 88., 32.), "Clear…", false) {
                self.show(Pop::Ask(ask))
            }
        }
        y = g + 84. + 56. * 12. + 30.;
        // --- drastic ones, never on by themselves
        let g = self.group(u, x, y, w, "Drastic Measures", &[56., 56.]);
        rows(self, u, g, &[
            ("Forget everything when closing", "Signs you out of every site and empties the history each time", d.wipe, |d| d.wipe = !d.wipe),
            ("Block all JavaScript", "Very private and very quiet. Most sites stop working properly", d.no_js, |d| d.no_js = !d.no_js),
        ], 20);
        y = g + 112. + 30.;
        // --- extensions
        let rows: Vec<f32> = self.exts.iter().map(|_| 56.).chain([56.]).collect();
        let g = self.group(u, x, y, w, "Extensions", &rows);
        for (i, e) in self.exts.clone().into_iter().enumerate() {
            let yy = g + 56. * i as f32;
            lab(u, yy, 56., &e.name, "", 170.);
            if u.button(hid("extrm", i), r(rx - 138., yy + 12., 84., 32.), "Remove", false) {
                self.acts.push(Act::ExtDrop(e.id.clone()))
            }
            if u.toggle(hid("exton", i), rx - 20., yy + 28., e.on) {
                self.acts.push(Act::ExtOn(e.id.clone(), !e.on))
            }
        }
        lab(u, g + 56. * self.exts.len() as f32, 56., "Chrome extensions", "Unpacked ones, from a folder. Toolbar pop-ups can’t be shown yet", 130.);
        if u.button(hid("extadd", 0), r(rx - 118., g + 56. * self.exts.len() as f32 + 12., 118., 32.), "Add Folder…", false) {
            self.acts.push(Act::ExtAdd)
        }
        y = g + 56. * rows.len() as f32 + 30.;
        // --- speed
        let g = self.group(u, x, y, w, "Performance", &[56., 56.]);
        lab(u, g + 56., 56., "Lite mode", if self.shell_lite { "Turned on by Simple Shell, for an easy time on this computer" } else { "No animations and plain panels, for older computers" }, 60.);
        if u.toggle(hid("set", 6), rx - 20., g + 84., d.lite || self.shell_lite) && !self.shell_lite {
            set.push(Box::new(|d| d.lite = !d.lite))
        }
        lab(u, g, 56., "Rest tabs in the background", "Tabs you haven’t used for five minutes give back memory and processor time", 60.);
        if u.toggle(hid("set", 5), rx - 20., g + 28., d.sleep) {
            set.push(Box::new(|d| d.sleep = !d.sleep))
        }
        y = g + 112. + 30.;
        // --- about
        let g = self.group(u, x, y, w, "About", &[92., 56.]);
        lab(u, g + 92., 56., "Keep Wayfarer up to date", if self.fresh.is_empty() { "New versions come from GitHub and start the next time you open it" } else { &self.fresh }, 60.);
        if u.toggle(hid("set", 7), rx - 20., g + 120., d.update) {
            set.push(Box::new(|d| d.update = !d.update))
        }
        let ic = r(x + 18., g + 16., 60., 60.);
        thread_local! { static ICON: RefCell<Option<(u32, Arc<Pixmap>)>> = const { RefCell::new(None) }; }
        let px = (60. * u.c.s) as u32;
        let im = ICON.with(|i| {
            let mut i = i.borrow_mut();
            if i.as_ref().is_none_or(|i| i.0 != px) {
                *i = Some((px, Arc::new(crate::art::icon(px))))
            }
            i.as_ref().unwrap().1.clone()
        });
        u.c.image(&im, ic, 1.);
        u.c.text(r(x + 92., g + 24., 300., 22.), &format!("Wayfarer {}", env!("CARGO_PKG_VERSION")), F(15., SEMI), th.text, Al::L);
        u.c.text(r(x + 92., g + 47., w - 240., 18.), &if self.engine.is_empty() { "Written in Rust".to_string() } else { format!("Written in Rust. Pages by WebView2 {}", self.engine) }, F(12., REG), th.dim, Al::L);
        if u.button(hid("home", 0), r(rx - 118., g + 30., 118., 32.), "Open GitHub", false) {
            self.open(HOME, Some(self.cur), false);
        }
        u.bar(id, p, tall);
        if !set.is_empty() {
            let mut d = self.s.data.borrow_mut();
            for f in set {
                f(&mut d)
            }
            drop(d);
            self.touch()
        }
    }
    fn history(&mut self, u: &mut Ui, p: R) {
        let th = u.th.clone();
        u.c.rect(p, th.page);
        let w = (p.w - 56.).min(760.);
        let x = p.cx() - w / 2.;
        let head = 92.;
        u.c.text(r(x, p.y + 30., w, 40.), "History", F(28., BOLD), th.text, Al::L);
        let q = r(x + w - 330., p.y + 34., 230., 34.);
        u.c.rr(q, 17., th.group.a(1.4));
        u.c.sym("search", q.x + 18., q.cy(), 14., th.dim);
        let mut f = std::mem::take(&mut self.find);
        u.field(hid("histfind", 0), r(q.x + 34., q.y, q.w - 46., q.h), &mut f, "Search history", F(13., REG));
        self.find = f;
        if u.button(hid("histclear", 0), r(x + w - 90., p.y + 34., 90., 34.), "Clear…", false) {
            self.show(Pop::Ask(Ask::History))
        }
        let words: Vec<String> = self.find.to_lowercase().split_whitespace().map(|s| s.into()).collect();
        // rows: a day's name, or a page
        enum Row {
            Day(String),
            Page(Visit),
        }
        let mut rows = vec![];
        let mut last = String::new();
        for v in self.s.hist.borrow().list.iter().rev() {
            let hay = format!("{} {}", v.title, v.url).to_lowercase();
            if !words.iter().all(|w| hay.contains(w.as_str())) {
                continue;
            }
            let day = day_name(v.at);
            if day != last {
                rows.push(Row::Day(day.clone()));
                last = day
            }
            rows.push(Row::Page(v.clone()));
            if rows.len() > 1200 {
                break;
            }
        }
        let list = r(p.x, p.y + head, p.w, p.h - head);
        let hh = |r: &Row| if matches!(r, Row::Day(_)) { 50. } else { 44. };
        let tall: f32 = rows.iter().map(hh).sum::<f32>() + 30.;
        let id = hid("history", 0);
        let mut y = list.y - u.scroll(id, list, tall);
        u.clip_push(list);
        if rows.is_empty() {
            let s = if words.is_empty() { "Pages you visit show up here." } else { "Nothing in your history matches." };
            u.c.text(r(x, list.y + 80., w, 24.), s, F(14., REG), th.dim, Al::C);
        }
        let mut cmd = None;
        for (i, row) in rows.iter().enumerate() {
            let h = hh(row);
            let rq = r(x, y, w, h);
            y += h;
            if rq.bottom() < list.y || rq.y > list.bottom() {
                continue;
            }
            match row {
                Row::Day(s) => {
                    u.c.text(r(x + 12., rq.y + 18., w, 24.), s, F(13., SEMI), th.dim, Al::L);
                }
                Row::Page(v) => {
                    let e = u.click(hid("hist", i), rq);
                    if e.hover {
                        u.c.rr(rq.inset(1.), 11., th.hover);
                    }
                    self.tile(u, R::center(x + 28., rq.cy(), 24., 24.), &v.url, &host(&v.url));
                    let t = chrono::DateTime::from_timestamp(v.at, 0).map(|t| t.with_timezone(&chrono::Local).format("%-I:%M %p").to_string()).unwrap_or_default();
                    u.c.text(r(x + w - 110., rq.y, 66., h), &t, F(12., REG), th.dim, Al::Rt);
                    let hw = (w * 0.26).min(190.);
                    u.c.text(r(x + w - 120. - hw, rq.y, hw, h), &host(&v.url), F(12.5, REG), th.dim, Al::Rt);
                    u.c.text(r(x + 52., rq.y, w - 190. - hw, h), if v.title.is_empty() { &v.url } else { &v.title }, F(13.5, REG), th.text, Al::L);
                    if e.hover {
                        self.links.set(true);
                        let xq = R::center(x + w - 22., rq.cy(), 26., 26.);
                        if u.over(xq) {
                            u.c.rr(xq, 13., th.press)
                        }
                        u.c.sym_w("x", xq.cx(), xq.cy(), 13., th.dim, 2.4);
                        if e.clicked && xq.has(u.i.mouse) {
                            cmd = Some(Cmd::Forget(v.url.clone()));
                            continue;
                        }
                    }
                    if e.clicked {
                        cmd = Some(if u.i.ctrl { Cmd::Open(v.url.clone()) } else { Cmd::Go(v.url.clone()) })
                    } else if e.middle {
                        cmd = Some(Cmd::Open(v.url.clone()))
                    }
                }
            }
        }
        u.clip_pop();
        u.bar(id, list, tall);
        if let Some(c) = cmd {
            self.run(c)
        }
    }
    fn over_view(&mut self, u: &mut Ui, p: R) {
        let th = u.th.clone();
        let t = ease(self.ov_t);
        u.c.rect(p, th.strip);
        let n = self.tabs.len() + 1;
        let cols = ((p.w / 300.).round() as usize).clamp(1, n.max(2)).min(5);
        let gap = 26.;
        let cw = ((p.w - 56. - gap * (cols - 1) as f32) / cols as f32).min(420.);
        let ch = cw * (p.h / p.w).clamp(0.5, 0.8);
        let rows = n.div_ceil(cols);
        let tall = 40. + rows as f32 * (ch + 46. + 14.) + 20.;
        let id = hid("grid", 0);
        let oy = u.scroll(id, p, tall);
        let gw = cols as f32 * cw + gap * (cols - 1) as f32;
        let at = |i: usize| r(p.cx() - gw / 2. + (cw + gap) * (i % cols) as f32, p.y + 34. + (ch + 60.) * (i / cols) as f32 - oy, cw, ch);
        let mut cmd = None;
        // the page you came from shrinks into its place
        let mut order: Vec<usize> = (0..self.tabs.len()).collect();
        order.sort_by_key(|i| self.tabs[*i].id == self.cur);
        for i in order {
            let tb = &self.tabs[i];
            let on = tb.id == self.cur;
            let home = at(i);
            let q = if on { p.lerp(home, t) } else { home };
            if !on && t < 1. {
                u.c.push(q.inset(-40.), t)
            }
            let e = u.click(hid("card", tb.id as usize), home);
            let rad = 14. * t;
            let h = u.anim(hid("cardh", tb.id as usize), e.hover as u8 as f32, 16.);
            u.c.shadow(q, rad, 26. + 8. * h, 8. + 3. * h, Col::BLACK.a(if th.dark { 0.5 } else { 0.20 }));
            u.c.rr(q, rad, th.page);
            match &tb.shot {
                Some(s) => u.c.cover(s, q, rad),
                None => {
                    let im = R::center(q.cx(), q.cy(), 54., 54.);
                    if tb.web() { self.tile(u, im, &tb.url, &tb.name()) } else { self.site(u, R::center(q.cx(), q.cy(), 40., 40.), tb) }
                }
            }
            u.c.stroke(q.inset(-0.25), rad, 0.5, th.line);
            if (on || h > 0.) && t > 0.2 {
                u.c.stroke(q.inset(-3.), rad + 3., 2.5, th.blue.a(if on { t } else { h * 0.35 }))
            }
            if !on && t < 1. {
                u.c.pop()
            }
            let f = F(13., if on { SEMI } else { MED });
            let nm = tb.name();
            let tw = measure(&nm, f).min(cw - 60.);
            let ny = home.bottom() + 10.;
            u.c.push(r(home.x, ny, cw, 26.), t);
            self.site(u, R::center(home.cx() - tw / 2. - 4., ny + 13., 16., 16.), tb);
            u.c.text(r(home.cx() - tw / 2. + 10., ny, tw + 2., 26.), &nm, f, th.text, Al::L);
            u.c.pop();
            if e.hover {
                self.links.set(true);
                let xq = R::center(home.x + 18., home.y + 18., 26., 26.);
                u.c.shadow(xq, 13., 6., 2., Col::BLACK.a(0.3));
                u.c.rr(xq, 13., th.card);
                u.c.sym_w("x", xq.cx(), xq.cy(), 13., th.text, 2.4);
                if e.clicked && xq.has(u.i.mouse) || e.middle {
                    cmd = Some(Cmd::CloseTab(tb.id));
                    continue;
                }
            }
            if e.clicked {
                cmd = Some(Cmd::Pick(tb.id))
            }
        }
        let q = at(self.tabs.len());
        let e = u.click(hid("cardnew", 0), q);
        u.c.push(q.inset(-2.), t);
        u.c.rr(q, 14., if e.hover { th.press } else { th.hover });
        u.c.sym_w("plus", q.cx(), q.cy(), 30., th.dim, 1.6);
        u.c.pop();
        if e.clicked {
            cmd = Some(Cmd::NewTab)
        }
        u.bar(id, p, tall);
        if let Some(c) = cmd {
            let keep = matches!(c, Cmd::CloseTab(_));
            self.run(c);
            self.overview = keep && !self.tabs.is_empty();
            u.m.focus = if keep { 0 } else { self.mem.focus };
            (u.m.caret, u.m.mark) = (self.mem.caret, self.mem.mark)
        }
    }

    // ------------------------------------------------------------ popovers
    fn dls(&self) -> Vec<Dl> {
        self.s.dls.borrow().iter().rev().filter(|d| d.private == self.private).cloned().collect()
    }
    /// The popover's panel.
    fn pop_box(&self) -> Option<R> {
        let clamp = |x: f32, y: f32, w: f32, h: f32| {
            let h = h.min(self.h - 16.);
            r(x.clamp(8., (self.w - w - 8.).max(8.)), y.clamp(8., (self.h - h - 8.).max(8.)), w, h)
        };
        Some(match self.pop.as_ref()? {
            Pop::Sug => r(self.field_at.x, self.field_at.bottom() + 8., self.field_at.w, 12. + 40. * self.sugs.len() as f32),
            Pop::Menu(m, at) => {
                let h: f32 = 12. + m.iter().map(item_h).sum::<f32>();
                let w = if m.iter().any(|i| matches!(i, Item::Zoom)) { 272. } else { 216. };
                // the main menu hangs by its right corner
                let x = if at.0 > self.w - w { at.0 - w } else { at.0 };
                clamp(x, at.1, w, h)
            }
            Pop::Report => {
                let w = 400f32.min(self.w - 16.);
                let x = if self.now().is_some_and(|t| t.web()) { self.field_at.x - 6. } else { self.w / 2. - w / 2. };
                clamp(x, self.top() + 8., w, self.report_h().min(self.h - self.top() - 20.))
            }
            Pop::Downloads => {
                let n = self.dls().len();
                clamp(self.w - 370. - if !self.left() { 100. } else { 40. }, BAR - 2., 350., if n == 0 { 110. } else { 58. + 60. * n.min(6) as f32 })
            }
            Pop::Edit { .. } => clamp(self.field_at.right() - 330., self.field_at.bottom() + 8., 330., 206.),
            Pop::Ask(Ask::Shell) => R::center(self.w / 2., self.h * 0.42, 400., 288.),
            Pop::Ask(_) => R::center(self.w / 2., self.h * 0.42, 340., 196.),
        })
    }
    fn report_rows(&self) -> usize {
        self.s.data.borrow_mut().week().list.len().min(5)
    }
    fn report_h(&self) -> f32 {
        let (web, n) = self.now().map_or((false, 0), |t| (t.web(), t.hit.len()));
        let m = self.report_rows();
        308. + if web && self.s.data.borrow().ads { 50. } else { 0. } + if !web { 0. } else if n > 0 { 40. + 32. * n.min(5) as f32 } else { 34. } + if m > 0 { 40. + 32. * m as f32 } else { 0. }
    }
    /// The part of the window a popover and its shadow take up.
    pub fn over_rect(&self) -> Option<R> {
        self.pop_box().map(|q| {
            let q = q.inset(-44.);
            let (x, y) = (q.x.floor(), q.y.floor());
            r(x, y, (q.right() - x).ceil(), (q.bottom() - y).ceil())
        })
    }
    /// Draws the popover. Its canvas' origin is up to the caller.
    pub fn over(&mut self, c: &mut Canvas, i: &Input, dt: f32) {
        c.clear();
        let Some(q) = self.pop_box() else { return };
        let Some(mut pop) = self.pop.take() else { return };
        let th = self.th();
        let paste = self.paste.clone();
        let mut mem = std::mem::take(&mut self.mem);
        let bd = self.snap.clone();
        let moving = mem.animating;
        let blink = mem.blink;
        let mut u = Ui::new(c, i, &mut mem, th.clone(), dt, bd, &*paste);
        u.calm = self.calm || self.lite();
        let t = ease(self.pop_t);
        u.c.push(q.inset(-44.), t);
        u.panel(q, if matches!(pop, Pop::Menu(..)) { 14. } else { 20. }, th.pop);
        let mut cmd = None;
        // stays open unless something was chosen
        let mut keep = !(i.pressed && i.inside && !q.has(i.mouse));
        match &mut pop {
            Pop::Sug => {
                for (i, s) in self.sugs.clone().iter().enumerate() {
                    let rq = r(q.x + 6., q.y + 6. + 40. * i as f32, q.w - 12., 40.);
                    let e = u.click(hid("sug", i), rq);
                    if e.hover && (u.i.mouse != u.m.press_at || e.down) && u.i.wheel == 0. && self.sel != i && u.m.anim.insert(hid("sugm", 0), u.i.mouse.0 * 7919. + u.i.mouse.1).is_some_and(|m| m != u.i.mouse.0 * 7919. + u.i.mouse.1) {
                        self.sel = i
                    }
                    let on = self.sel == i;
                    if on {
                        u.c.rr(rq, 14., th.blue)
                    }
                    let (a, b) = if on { (Col::WHITE, Col::WHITE.a(0.82)) } else { (th.text, th.dim) };
                    let ic = R::center(rq.x + 22., rq.cy(), 18., 18.);
                    let (title, note) = match s {
                        Sug::Go { text, search: true, .. } => (text.clone(), format!("Search {}", self.s.data.borrow().engine())),
                        Sug::Go { text, .. } => (text.clone(), "Open address".into()),
                        Sug::Tab { title, .. } => (title.clone(), "Switch to tab".into()),
                        Sug::Fave { title, url } => (title.clone(), host(url)),
                        Sug::Past { title, url } => (if title.is_empty() { url.clone() } else { title.clone() }, host(url)),
                    };
                    match s {
                        Sug::Go { search, .. } => u.c.sym(if *search { "search" } else { "globe" }, ic.cx(), ic.cy(), 16., b),
                        Sug::Tab { .. } => u.c.sym("app-window", ic.cx(), ic.cy(), 16., b),
                        _ => self.tile(&mut u, ic, s.url(), &title),
                    }
                    let nw = measure(&note, F(12.5, REG)).min(rq.w * 0.4);
                    u.c.text(r(rq.x + 42., rq.y, rq.w - 70. - nw, rq.h), &title, F(13.5, MED), a, Al::L);
                    u.c.text(r(rq.right() - 14. - nw, rq.y, nw + 1., rq.h), &note, F(12.5, REG), b, Al::Rt);
                    if e.clicked {
                        keep = false;
                        let s = s.clone();
                        u.m.focus = 0;
                        self.take(&mut u, Some(s))
                    }
                }
            }
            Pop::Menu(items, _) => {
                let mut y = q.y + 6.;
                for (n, item) in items.iter().enumerate() {
                    let h = item_h(item);
                    let rq = r(q.x + 6., y, q.w - 12., h);
                    y += h;
                    match item {
                        Item::Line => u.c.rect(r(rq.x + 10., rq.cy(), rq.w - 20., 0.5), th.line.a(1.4)),
                        Item::Off(sym, s) => {
                            u.c.sym(sym, rq.x + 18., rq.cy(), 15., th.faint.a(0.8));
                            u.c.text(r(rq.x + 36., rq.y, rq.w - 40., h), s, F(13., REG), th.faint, Al::L);
                        }
                        Item::Do(sym, s, key, c) => {
                            let e = u.click(hid("item", n), rq);
                            let col = if e.hover {
                                u.c.rr(rq, 9., th.blue);
                                Col::WHITE
                            } else {
                                th.text
                            };
                            if !sym.is_empty() {
                                u.c.sym(sym, rq.x + 18., rq.cy(), 15., col.a(0.85))
                            }
                            u.c.text(r(rq.x + 36., rq.y, rq.w - 44., h), s, F(13., REG), col, Al::L);
                            u.c.text(r(rq.x + 36., rq.y, rq.w - 46., h), key, F(11.5, REG), if e.hover { col.a(0.8) } else { th.dim }, Al::Rt);
                            if e.clicked {
                                keep = false;
                                match c {
                                    // choosing a search engine
                                    Cmd::Copy(s) if s.starts_with('\0') => {
                                        self.s.data.borrow_mut().search = s[1..].into();
                                        self.touch()
                                    }
                                    c => cmd = Some(c.clone()),
                                }
                            }
                        }
                        Item::Zoom => {
                            let z = self.now().filter(|t| t.web()).map(|t| t.zoom);
                            u.c.sym("zoom-in", rq.x + 18., rq.cy(), 15., th.text.a(if z.is_some() { 0.85 } else { 0.3 }));
                            u.c.text(r(rq.x + 36., rq.y, 80., h), "Zoom", F(13., REG), if z.is_some() { th.text } else { th.faint }, Al::L);
                            for (k, (s, x, w, c)) in [("minus", 110., 28., Cmd::ZoomOut), ("", 81., 48., Cmd::ZoomOne), ("plus", 32., 28., Cmd::ZoomIn)].into_iter().enumerate() {
                                let b = r(rq.right() - x - 4., rq.y + 2., w, h - 4.);
                                let e = if z.is_some() { u.click(hid("zoom", k), b) } else { Resp::default() };
                                if e.hover {
                                    u.c.rr(b, 8., th.press)
                                }
                                if s.is_empty() {
                                    u.c.text(b, &format!("{:.0}%", z.unwrap_or(1.) * 100.), F(12.5, MED), if z.is_some() { th.text } else { th.faint }, Al::C);
                                } else {
                                    u.c.sym(s, b.cx(), b.cy(), 14., if z.is_some() { th.text } else { th.faint })
                                }
                                if e.clicked {
                                    self.run(c)
                                }
                            }
                        }
                    }
                }
            }
            Pop::Report => self.report(&mut u, q),
            Pop::Downloads => {
                let list = self.dls();
                u.c.text(r(q.x + 20., q.y + 12., 200., 30.), "Downloads", F(15., SEMI), th.text, Al::L);
                if list.is_empty() {
                    u.c.text(r(q.x + 20., q.y + 52., q.w - 40., 24.), "Files you download show up here.", F(13., REG), th.dim, Al::L);
                } else if list.iter().any(|d| d.state != DlState::Run) {
                    let b = r(q.right() - 76., q.y + 14., 60., 26.);
                    let e = u.click(hid("dlclear", 0), b);
                    u.c.text(b, "Clear", F(13., MED), if e.held { th.blue.a(0.6) } else { th.blue }, Al::C);
                    if e.clicked {
                        self.s.dls.borrow_mut().retain(|d| d.state == DlState::Run || d.private != self.private)
                    }
                }
                let area = r(q.x, q.y + 48., q.w, q.h - 54.);
                let tall = list.len() as f32 * 60.;
                let id = hid("dls", 0);
                let mut y = area.y - u.scroll(id, area, tall);
                u.clip_push(area);
                for d in &list {
                    let rq = r(q.x + 8., y, q.w - 16., 58.);
                    y += 60.;
                    let e = u.click(hid("dl", d.id as usize), rq);
                    if e.hover {
                        u.c.rr(rq, 13., th.hover)
                    }
                    u.c.sym_w("file", rq.x + 26., rq.cy(), 28., if matches!(d.state, DlState::Fail(_)) { th.faint } else { th.blue }, 1.4);
                    let ext = d.name.rsplit_once('.').map_or("", |x| x.1);
                    if ext.len() < 5 {
                        u.c.text(r(rq.x + 12., rq.cy() + 1., 28., 10.), &ext.to_uppercase(), F(6.5, BOLD), th.blue, Al::C);
                    }
                    let run = d.state == DlState::Run;
                    u.c.text(r(rq.x + 50., rq.y + 9., rq.w - 96., 20.), &fit(&d.name, F(13., MED), rq.w - 96., true), F(13., MED), th.text, Al::L);
                    let note = match &d.state {
                        DlState::Run if d.total > 0 => format!("{} of {}", size(d.got), size(d.total)),
                        DlState::Run => size(d.got),
                        DlState::Done => size(d.total.max(d.got)),
                        DlState::Fail(s) => s.clone(),
                    };
                    u.c.text(r(rq.x + 50., rq.y + if run { 26. } else { 29. }, rq.w - 96., 18.), &note, F(11.5, REG), th.dim, Al::L);
                    if run {
                        let b = r(rq.x + 50., rq.bottom() - 11., rq.w - 100., 4.);
                        u.c.rr(b, 2., th.press);
                        let k = if d.total > 0 { d.got as f32 / d.total as f32 } else { 0.1 };
                        u.c.rr(r(b.x, b.y, (b.w * k.clamp(0., 1.)).max(4.), 4.), 2., th.blue)
                    }
                    let bq = R::center(rq.right() - 24., rq.cy(), 30., 30.);
                    if u.over(bq) {
                        u.c.rr(bq, 15., th.press)
                    }
                    let fail = matches!(d.state, DlState::Fail(_));
                    if !fail {
                        u.c.sym(if run { "x" } else { "folder" }, bq.cx(), bq.cy(), 16., th.text.a(0.7))
                    }
                    if e.clicked && !fail {
                        self.acts.push(match (bq.has(u.i.mouse), run) {
                            (true, true) => Act::DlStop(d.id),
                            (true, false) => Act::DlShow(d.id),
                            (false, false) => Act::DlOpen(d.id),
                            _ => continue,
                        })
                    }
                }
                u.clip_pop();
                u.bar(id, area, tall)
            }
            Pop::Edit { name, url, was, fresh } => {
                u.c.text(r(q.x + 20., q.y + 14., q.w - 40., 24.), if *fresh { "Added to Bookmarks" } else { "Edit Bookmark" }, F(15., SEMI), th.text, Al::L);
                let mut enter = false;
                for (i, (hint, s)) in [("Name", &mut *name), ("Address", &mut *url)].into_iter().enumerate() {
                    let b = r(q.x + 18., q.y + 48. + 46. * i as f32, q.w - 36., 36.);
                    let id = hid("edit", i);
                    if u.m.focus == id {
                        u.c.rr(b.inset(-2.5), 14., th.blue.a(0.45))
                    }
                    u.c.rr(b, 12., th.field);
                    let e = u.field(id, r(b.x + 12., b.y, b.w - 24., b.h), s, hint, F(13., REG));
                    enter |= e.1
                }
                if u.i.keys.contains(&Key::Tab) {
                    u.m.focus = if u.m.focus == hid("edit", 0) { hid("edit", 1) } else { hid("edit", 0) };
                    (u.m.mark, u.m.caret) = (0, 9999)
                }
                if u.button(hid("editrm", 0), r(q.x + 18., q.bottom() - 52., 100., 34.), "Remove", false) {
                    let w = was.clone();
                    self.s.data.borrow_mut().faves.retain(|f| f.url != w);
                    self.touch();
                    keep = false
                }
                if u.button(hid("editok", 0), r(q.right() - 118., q.bottom() - 52., 100., 34.), "Done", true) || enter {
                    let a = address(url, "\0");
                    let mut d = self.s.data.borrow_mut();
                    if let Some(f) = d.faves.iter_mut().find(|f| f.url == *was) {
                        if a.starts_with("http") {
                            f.url = a
                        }
                        f.name = if name.trim().is_empty() { host(&f.url) } else { name.trim().into() }
                    }
                    drop(d);
                    self.touch();
                    keep = false
                }
            }
            Pop::Ask(Ask::Shell) => {
                // the desktop in small: menu bar, window and Dock
                let b = R::center(q.cx(), q.y + 78., 150., 94.);
                u.c.shadow(b, 12., 18., 6., Col::BLACK.a(0.28));
                u.c.cover(&crate::art::thumb(th.skin.scene, th.dark), b, 12.);
                u.c.rr4(r(b.x, b.y, b.w, 9.), [12., 12., 0., 0.], Col::WHITE.a(0.5));
                u.c.rr(r(b.x + 34., b.y + 20., 82., 48.), 6., Col::WHITE.a(0.92));
                for k in 0..3 {
                    u.c.circle(b.x + 41. + 6. * k as f32, b.y + 27., 1.9, rgb([0xff5f57, 0xfebc2e, 0x28c840][k]))
                }
                u.c.rr(R::center(b.cx(), b.bottom() - 11., 84., 14.), 5., Col::WHITE.a(0.55));
                for k in 0..6 {
                    u.c.rr(R::center(b.cx() - 32.5 + 13. * k as f32, b.bottom() - 11., 9., 9.), 2.6, rgb([0x3b8cff, 0xff8f5a, 0x58c77a, 0xa77bff, 0xffc94d, 0x5a6172][k]))
                }
                u.c.text(r(q.x, q.y + 142., q.w, 26.), "This browser works best on Simple Shell", F(16., SEMI), th.text, Al::C);
                u.c.para(r(q.x + 36., q.y + 172., q.w - 72., 40.), "Would you like to install it? It’s a free desktop for Windows, and Wayfarer takes on its look.", F(13., REG), th.dim, 19., 2, Al::C);
                let w = (q.w - 50.) / 2.;
                if u.button(hid("shellno", 0), r(q.x + 20., q.bottom() - 56., w, 36.), "Not Now", false) {
                    keep = false
                }
                if u.button(hid("shellyes", 0), r(q.x + 30. + w, q.bottom() - 56., w, 36.), "Install Simple Shell", true) {
                    keep = false;
                    cmd = Some(Cmd::Shell)
                }
            }
            Pop::Ask(a) => {
                let (t, s) = match a {
                    Ask::Shell => ("", ""),
                    Ask::History => ("Clear your history?", "Every page Wayfarer remembers is forgotten. This can’t be undone."),
                    Ask::Data => ("Clear website data?", "You’ll be signed out of websites, and pages load a little slower the first time."),
                };
                u.c.text(r(q.x, q.y + 28., q.w, 26.), t, F(16., SEMI), th.text, Al::C);
                u.c.para(r(q.x + 28., q.y + 62., q.w - 56., 60.), s, F(13., REG), th.dim, 19., 3, Al::C);
                let w = (q.w - 50.) / 2.;
                if u.button(hid("askno", 0), r(q.x + 20., q.bottom() - 56., w, 36.), "Cancel", false) {
                    keep = false
                }
                if u.button(hid("askyes", 0), r(q.x + 30. + w, q.bottom() - 56., w, 36.), "Clear", true) || u.i.keys.contains(&Key::Enter) {
                    keep = false;
                    match a {
                        Ask::Shell => {}
                        Ask::History => {
                            self.s.hist.borrow_mut().list.clear();
                            self.s.dirty_hist.set(true);
                            self.toast = Some(("History cleared".into(), 2.2))
                        }
                        Ask::Data => {
                            self.acts.push(Act::ClearData);
                            self.toast = Some(("Website data cleared".into(), 2.2))
                        }
                    }
                }
            }
        }
        u.c.pop_scaled(0.94 + 0.06 * t, q.cx(), q.y);
        let text = u.m.cursor_text;
        if let Some(s) = u.finish() {
            self.acts.push(Act::Copy(s))
        }
        mem.animating |= moving;
        mem.blink |= blink;
        self.anim |= mem.animating;
        if i.inside {
            self.cursor = if text { Cursor::Text } else { Cursor::Arrow }
        }
        // a choice in the popover may have moved the keyboard focus itself
        let foc = (self.mem.focus, self.mem.caret, self.mem.mark);
        self.mem = mem;
        if foc.0 != 0 {
            (self.mem.focus, self.mem.caret, self.mem.mark) = foc
        }
        if keep && self.pop.is_none() && self.pop_t > 0. {
            self.pop = Some(pop)
        } else if self.pop.is_none() {
            self.shut()
        }
        if let Some(c) = cmd {
            self.run(c)
        }
    }
    fn report(&mut self, u: &mut Ui, q: R) {
        let th = u.th.clone();
        let weekly = self.s.data.borrow_mut().week();
        let level = self.s.data.borrow().level.min(2) as usize;
        let here: Vec<(String, u32)> = {
            let mut v: Vec<_> = self.now().map_or(vec![], |t| t.hit.iter().map(|(a, b)| (a.clone(), *b)).collect());
            v.sort_by(|a, b| b.1.cmp(&a.1));
            v
        };
        let tall = self.report_h();
        let id = hid("report", 0);
        let mut y = q.y - u.scroll(id, q, tall);
        u.clip_push(q.inset(4.));
        let b = R::center(q.cx(), y + 48., 50., 50.);
        u.c.shadow(b, 14., 14., 5., rgb(0x0a6bf0).a(0.35));
        u.c.rr_grad(b, 14., rgb(0x62bdff), rgb(0x0a6bf0), false);
        u.c.sym_w("shield", b.cx(), b.cy(), 28., Col::WHITE, 1.7);
        y += 84.;
        u.c.text(r(q.x, y, q.w, 24.), "Ads and Trackers", F(16., SEMI), th.text, Al::C);
        y += 34.;
        if let Some(i) = u.seg(hid("level", 0), r(q.x + 22., y, q.w - 44., 32.), &["Light", "Moderate", "Strict"], level) {
            self.s.data.borrow_mut().level = i as u8;
            self.touch();
            self.acts.push(Act::Level)
        }
        y += 42.;
        u.c.para(r(q.x + 34., y, q.w - 68., 40.), MODES[level].1, F(12.5, REG), th.dim, 18., 2, Al::C);
        y += 50.;
        let x = q.x + 22.;
        let w = q.w - 44.;
        for (i, (n, s)) in [(weekly.total, "stopped in seven days"), (weekly.sites as u32, if weekly.sites == 1 { "website tried" } else { "websites tried" })].into_iter().enumerate() {
            let c = r(x + (w / 2. + 5.) * i as f32, y, w / 2. - 5., 74.);
            u.c.rr(c, 14., th.hover);
            u.c.text(r(c.x + 16., c.y + 11., c.w - 24., 32.), &count(n), F(25., BOLD), th.text, Al::L);
            u.c.text(r(c.x + 16., c.y + 45., c.w - 24., 16.), s, F(12., REG), th.dim, Al::L);
        }
        y += 90.;
        let here_host = self.now().filter(|t| t.web()).map(|t| host(&t.url));
        if let Some(h) = here_host.filter(|_| self.s.data.borrow().ads) {
            let on = !self.s.data.borrow().ads_ok.contains(&h);
            u.c.text(r(x + 2., y - 6., w - 60., 20.), &fit(&format!("Block ads on {h}"), F(13., SEMI), w - 60., true), F(13., SEMI), th.text, Al::L);
            u.c.text(r(x + 2., y + 13., w - 60., 18.), "Turn off for sites you want to support", F(12., REG), th.dim, Al::L);
            if u.toggle(hid("adsite", 0), x + w - 2., y + 12., on) {
                let mut d = self.s.data.borrow_mut();
                if on { d.ads_ok.push(h) } else { d.ads_ok.retain(|x| *x != h) }
                drop(d);
                self.touch();
                self.acts.push(Act::Level);
                self.acts.push(Act::Reload(self.cur))
            }
            y += 50.
        }
        let rows = |u: &mut Ui, y: &mut f32, title: &str, l: &[(String, u32)]| {
            u.c.text(r(x + 2., *y, w, 22.), title, F(13., SEMI), th.text, Al::L);
            *y += 30.;
            for (i, (a, n)) in l.iter().enumerate() {
                if i > 0 {
                    u.c.rect(r(x + 2., *y, w - 4., 0.5), th.line)
                }
                u.c.text(r(x + 2., *y, w - 60., 32.), a, F(12.5, REG), th.text, Al::L);
                u.c.text(r(x, *y, w - 2., 32.), &count(*n), F(12.5, MED), th.dim, Al::Rt);
                *y += 32.
            }
            *y += 10.
        };
        match self.now().filter(|t| t.web()).map(|t| host(&t.url)) {
            Some(h) if here.is_empty() => {
                u.c.text(r(x + 2., y, w, 22.), &format!("Nothing to stop on {h}."), F(12.5, REG), th.dim, Al::L);
                y += 34.
            }
            Some(h) => rows(u, &mut y, &format!("On {h}"), &here[..here.len().min(5)]),
            None => {}
        }
        if !weekly.list.is_empty() {
            rows(u, &mut y, "Most seen this week", &weekly.list[..weekly.list.len().min(5)])
        }
        u.clip_pop();
        u.bar(id, q, tall)
    }
}
fn item_h(i: &Item) -> f32 {
    match i {
        Item::Line => 11.,
        Item::Zoom => 32.,
        _ => 30.,
    }
}
fn fave_menu(url: &str) -> Vec<Item> {
    let u = || url.to_string();
    vec![it("plus", "Open in New Tab", "", Cmd::Open(u())), it("link", "Copy Address", "", Cmd::Copy(u())), Item::Line, it("sliders-horizontal", "Edit…", "", Cmd::Edit(u())), it("trash-2", "Remove", "", Cmd::Unstar(u()))]
}
fn day_name(at: i64) -> String {
    use chrono::{Datelike, Local};
    let Some(d) = chrono::DateTime::from_timestamp(at, 0).map(|t| t.with_timezone(&Local).date_naive()) else { return String::new() };
    let n = Local::now().date_naive();
    match (n - d).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => d.format("%A").to_string(),
        _ if d.year() == n.year() => d.format("%A, %B %-d").to_string(),
        _ => d.format("%B %-d, %Y").to_string(),
    }
}
