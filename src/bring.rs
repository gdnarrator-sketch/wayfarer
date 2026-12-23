//! Brings bookmarks and history over from another browser on this computer.
//!
//! Only copies of its files are opened, so it can stay running and nothing of its own changes. Passwords are left
//! alone: they are locked to the browser that saved them, and picking that lock is what malware does.
use crate::model::{host, Data, Fave, History, Visit};
use serde_json::Value;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Chromium,
    Firefox,
}
/// A browser found on this computer, and the profile used last.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub name: &'static str,
    pub kind: Kind,
    pub dir: PathBuf,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Haul {
    /// In their order; true for the ones on the bookmarks bar
    pub faves: Vec<(Fave, bool)>,
    pub visits: Vec<Visit>,
}

/// `local` and `roaming` are Windows' two folders for app data.
pub fn find(local: &Path, roaming: &Path) -> Vec<Source> {
    let mut l = vec![];
    for (name, p) in [("Chrome", "Google/Chrome/User Data"), ("Edge", "Microsoft/Edge/User Data"), ("Brave", "BraveSoftware/Brave-Browser/User Data"), ("Chromium", "Chromium/User Data")] {
        let root = local.join(p);
        let used = json(&root.join("Local State")).and_then(|v| v["profile"]["last_used"].as_str().map(|s| s.to_string()));
        let has = |n: &str| Some(root.join(n)).filter(|d| !n.contains(['/', '\\', ':']) && n != ".." && (d.join("Bookmarks").exists() || d.join("History").exists()));
        if let Some(dir) = used.as_deref().and_then(has).or_else(|| has("Default")) {
            l.push(Source { name, kind: Kind::Chromium, dir })
        }
    }
    let store = local.join("Packages/Mozilla.Firefox_n80bbvh6b1yt2/LocalCache/Roaming/Mozilla/Firefox");
    let newest = [roaming.join("Mozilla/Firefox"), store].iter().flat_map(|r| profiles(r)).filter_map(|d| Some((std::fs::metadata(d.join("places.sqlite")).ok()?.modified().ok()?, d))).max();
    if let Some((_, dir)) = newest {
        l.push(Source { name: "Firefox", kind: Kind::Firefox, dir })
    }
    l
}
fn json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}
/// The folders named in Firefox's `profiles.ini`.
fn profiles(root: &Path) -> Vec<PathBuf> {
    let t = std::fs::read_to_string(root.join("profiles.ini")).unwrap_or_default();
    t.split("\n[")
        .filter(|s| s.trim_start_matches('[').starts_with("Profile"))
        .filter_map(|s| {
            let get = |k: &str| s.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('='));
            let p = get("Path")?;
            Some(if get("IsRelative") == Some("0") { p.into() } else { root.join(p) })
        })
        .collect()
}

pub fn read(s: &Source) -> Result<Haul, String> {
    let busy = |_| format!("{} is holding on to its files. Close it and try again", s.name);
    let mut h = Haul::default();
    match s.kind {
        Kind::Chromium => {
            if let Some(v) = json(&s.dir.join("Bookmarks")) {
                for k in ["bookmark_bar", "other", "synced"] {
                    tree(&v["roots"][k], k == "bookmark_bar", 0, &mut h.faves)
                }
            }
            if s.dir.join("History").exists() {
                with_copy(&s.dir, "History", |db| {
                    db.rows("SELECT url, title, visit_count, last_visit_time / 1000000 - 11644473600 FROM urls WHERE hidden = 0 AND visit_count > 0 ORDER BY last_visit_time DESC LIMIT 5000", |r| h.visits.push(visit(r)))
                })
                .map_err(busy)?
            }
        }
        Kind::Firefox => with_copy(&s.dir, "places.sqlite", |db| {
            db.rows(
                "SELECT p.url, coalesce(b.title, p.title, ''), f.guid = 'toolbar_____' FROM moz_bookmarks b JOIN moz_places p ON p.id = b.fk JOIN moz_bookmarks f ON f.id = b.parent
                 LEFT JOIN moz_bookmarks g ON g.id = f.parent WHERE b.type = 1 AND coalesce(g.guid, '') <> 'tags________' ORDER BY f.guid <> 'toolbar_____', b.parent, b.position",
                |r| h.faves.push((Fave::new(&r.text(0), &r.text(1)), r.int(2) == 1)),
            )?;
            db.rows("SELECT url, coalesce(title, ''), visit_count, last_visit_date / 1000000 FROM moz_places WHERE hidden = 0 AND visit_count > 0 AND last_visit_date IS NOT NULL ORDER BY last_visit_date DESC LIMIT 5000", |r| h.visits.push(visit(r)))
        })
        .map_err(busy)?,
    }
    let web = |u: &str| (u.starts_with("https://") || u.starts_with("http://")) && u.len() < 4000;
    h.faves.retain(|f| web(&f.0.url));
    h.visits.retain(|v| web(&v.url));
    h.faves.truncate(3000);
    Ok(h)
}
fn visit(r: &Row) -> Visit {
    Visit { url: r.text(0), title: r.text(1), n: r.int(2).clamp(1, 1 << 20) as u32, at: r.int(3) }
}
/// Bookmarks in Chrome's file. Only those straight on the bar count as being on it.
fn tree(v: &Value, bar: bool, deep: usize, out: &mut Vec<(Fave, bool)>) {
    for c in v["children"].as_array().into_iter().flatten() {
        match (c["type"].as_str(), c["url"].as_str()) {
            (Some("url"), Some(u)) => out.push((Fave::new(u, c["name"].as_str().unwrap_or("")), bar)),
            _ if deep < 30 => tree(c, false, deep + 1, out),
            _ => {}
        }
    }
}

/// "12 bookmarks and 3,400 pages of history brought over"
pub fn told(a: usize, b: usize) -> String {
    let n = |n: usize, one: &str, many: &str| {
        let t = n.to_string();
        let t = if n > 999 { format!("{},{}", &t[..t.len() - 3], &t[t.len() - 3..]) } else { t };
        format!("{t} {}", if n == 1 { one } else { many })
    };
    match (a, b) {
        (0, 0) => "Everything is here already".into(),
        (a, 0) => format!("{} brought over", n(a, "bookmark", "bookmarks")),
        (0, b) => format!("{} of history brought over", n(b, "page", "pages")),
        (a, b) => format!("{} and {} of history brought over", n(a, "bookmark", "bookmarks"), n(b, "page", "pages")),
    }
}

/// Adds what was found, never twice and never in place of what is there. Says how many of each were new.
pub fn merge(h: Haul, d: &mut Data, hist: &mut History) -> (usize, usize) {
    use std::collections::{HashMap, HashSet};
    let mut have: HashSet<String> = d.faves.iter().map(|f| f.url.clone()).collect();
    let (mut front, mut a) = (d.front(), 0);
    let (bar, rest): (Vec<_>, Vec<_>) = h.faves.into_iter().partition(|f| f.1);
    for (mut f, bar) in bar.into_iter().chain(rest) {
        if !have.insert(f.url.clone()) {
            continue;
        }
        a += 1;
        // the start page has room for the ones kept closest at hand
        if bar && front < 16 {
            d.faves.insert(front, f);
            front += 1
        } else {
            f.more = true;
            d.faves.push(f)
        }
    }
    let mut b = 0;
    if d.keep_history {
        let mut at: HashMap<String, usize> = hist.list.iter().enumerate().map(|(i, v)| (v.url.clone(), i)).collect();
        for v in h.visits {
            match at.get(&v.url) {
                Some(&i) => {
                    // bringing the same browser over again must not count its visits again
                    let o = &mut hist.list[i];
                    (o.at, o.n) = (o.at.max(v.at), o.n.max(v.n))
                }
                None => {
                    at.insert(v.url.clone(), hist.list.len());
                    hist.list.push(v);
                    b += 1
                }
            }
        }
        hist.list.sort_by_key(|v| v.at);
        let n = hist.list.len().saturating_sub(5000);
        hist.list.drain(..n);
    }
    (a, b)
}

// ------------------------------------------------------------------ SQLite, the copy Windows itself carries

type Fp = *const c_void;
struct Lite {
    open: unsafe extern "C" fn(*const c_char, *mut Fp, c_int, *const c_char) -> c_int,
    close: unsafe extern "C" fn(Fp) -> c_int,
    prepare: unsafe extern "C" fn(Fp, *const c_char, c_int, *mut Fp, *mut *const c_char) -> c_int,
    step: unsafe extern "C" fn(Fp) -> c_int,
    end: unsafe extern "C" fn(Fp) -> c_int,
    text: unsafe extern "C" fn(Fp, c_int) -> *const c_char,
    int: unsafe extern "C" fn(Fp, c_int) -> i64,
}
#[cfg(windows)]
unsafe fn symbol(n: &CStr) -> Option<Fp> {
    use windows::core::{w, PCSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    let l = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
    GetProcAddress(l, PCSTR(n.as_ptr() as *const u8)).map(|f| f as Fp)
}
#[cfg(not(windows))]
unsafe fn symbol(n: &CStr) -> Option<Fp> {
    extern "C" {
        fn dlopen(n: *const c_char, f: c_int) -> *mut c_void;
        fn dlsym(h: *mut c_void, n: *const c_char) -> *mut c_void;
    }
    let l = dlopen(c"libsqlite3.so.0".as_ptr(), 2);
    Some(dlsym(l, n.as_ptr()) as Fp).filter(|p| !l.is_null() && !p.is_null())
}
impl Lite {
    fn load() -> Option<Lite> {
        // the shapes are SQLite's documented C interface, fixed since version 3
        unsafe {
            use std::mem::transmute as t;
            Some(Lite {
                open: t(symbol(c"sqlite3_open_v2")?),
                close: t(symbol(c"sqlite3_close")?),
                prepare: t(symbol(c"sqlite3_prepare_v2")?),
                step: t(symbol(c"sqlite3_step")?),
                end: t(symbol(c"sqlite3_finalize")?),
                text: t(symbol(c"sqlite3_column_text")?),
                int: t(symbol(c"sqlite3_column_int64")?),
            })
        }
    }
}
struct Db {
    l: Lite,
    h: Fp,
}
struct Row<'a> {
    l: &'a Lite,
    s: Fp,
}
impl Row<'_> {
    fn text(&self, i: c_int) -> String {
        unsafe {
            let p = (self.l.text)(self.s, i);
            if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
        }
    }
    fn int(&self, i: c_int) -> i64 {
        unsafe { (self.l.int)(self.s, i) }
    }
}
impl Db {
    fn open(p: &Path) -> Option<Db> {
        let n = CString::new(p.to_str()?).ok()?;
        let l = Lite::load()?;
        let mut h = std::ptr::null();
        // read and write, on our own copy: what is still in the journal has to be folded in
        let ok = unsafe { (l.open)(n.as_ptr(), &mut h, 2, std::ptr::null()) } == 0;
        let d = Db { l, h };
        ok.then_some(d)
    }
    fn rows(&self, q: &str, mut f: impl FnMut(&Row)) -> Result<(), ()> {
        let q = CString::new(q).map_err(|_| ())?;
        unsafe {
            let mut s = std::ptr::null();
            if (self.l.prepare)(self.h, q.as_ptr(), -1, &mut s, std::ptr::null_mut()) != 0 {
                return Err(());
            }
            let end = loop {
                match (self.l.step)(s) {
                    100 => f(&Row { l: &self.l, s }),
                    e => break e,
                }
            };
            (self.l.end)(s);
            if end == 101 { Ok(()) } else { Err(()) }
        }
    }
}
impl Drop for Db {
    fn drop(&mut self) {
        if !self.h.is_null() {
            unsafe { (self.l.close)(self.h) };
        }
    }
}
/// Copies a database aside, opens the copy, and removes it again.
fn with_copy(dir: &Path, name: &str, f: impl FnOnce(&Db) -> Result<(), ()>) -> Result<(), ()> {
    let to = std::env::temp_dir().join(format!("wayfarer-{}-{:x}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())));
    std::fs::create_dir(&to).map_err(|_| ())?;
    let go = || {
        std::fs::copy(dir.join(name), to.join(name)).map_err(|_| ())?;
        let wal = format!("{name}-wal");
        if dir.join(&wal).exists() {
            std::fs::copy(dir.join(&wal), to.join(&wal)).map_err(|_| ())?;
        }
        f(&Db::open(&to.join(name)).ok_or(())?)
    };
    let r = go();
    let _ = std::fs::remove_dir_all(&to);
    r
}
impl Fave {
    pub fn new(url: &str, name: &str) -> Fave {
        let n = name.trim();
        Fave { url: url.into(), name: if n.is_empty() { host(url) } else { n.chars().take(60).collect() }, more: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn made_up() -> Option<PathBuf> {
        std::env::var_os("WF_BROWSERS").map(PathBuf::from)
    }
    #[test]
    fn chrome_folders_and_the_bar() {
        let v: Value = serde_json::from_str(r#"{"children":[{"type":"url","url":"https://a.b/","name":"A"},{"type":"folder","name":"F","children":[{"type":"url","url":"javascript:1","name":"J"},{"type":"url","url":"https://c.d/","name":""}]}]}"#).unwrap();
        let mut o = vec![];
        tree(&v, true, 0, &mut o);
        assert_eq!(o.iter().map(|f| (f.0.name.as_str(), f.1)).collect::<Vec<_>>(), vec![("A", true), ("J", false), ("c.d", false)]);
    }
    #[test]
    fn nothing_twice_and_nothing_replaced() {
        let mut d = Data::default();
        let mut h = History::default();
        h.list.push(Visit { url: "https://a.b/".into(), title: "Mine".into(), at: 50, n: 2 });
        let haul = Haul {
            faves: (0..20).map(|i| (Fave::new(&format!("https://{i}.x/"), "n"), true)).chain([(Fave::new("https://github.com/", "Other name"), true)]).collect(),
            visits: vec![Visit { url: "https://a.b/".into(), title: "Theirs".into(), at: 90, n: 7 }, Visit { url: "https://old.x/".into(), title: "".into(), at: 10, n: 1 }],
        };
        assert_eq!(merge(haul.clone(), &mut d, &mut h), (20, 1));
        assert_eq!((d.faves.len(), d.front()), (24, 16));
        assert!(d.faves[..16].iter().all(|f| !f.more) && d.faves[16..].iter().all(|f| f.more));
        assert_eq!(h.list.iter().map(|v| (v.title.as_str(), v.at, v.n)).collect::<Vec<_>>(), vec![("", 10, 1), ("Mine", 90, 7)]);
        assert_eq!(merge(haul, &mut d, &mut h), (0, 0));
    }
    #[test]
    fn reads_real_profiles() {
        let Some(p) = made_up() else { return eprintln!("skipped: set WF_BROWSERS to a folder with made-up profiles") };
        let l = find(&p.join("Local"), &p.join("Roaming"));
        assert_eq!(l.iter().map(|s| s.name).collect::<Vec<_>>(), ["Chrome", "Firefox"]);
        assert!(l[0].dir.ends_with("Profile 1"));
        for s in &l {
            let before = std::fs::read(s.dir.join(if s.kind == Kind::Firefox { "places.sqlite" } else { "History" })).unwrap();
            let h = read(s).unwrap();
            assert_eq!(h.faves.iter().map(|f| (f.0.url.as_str(), f.0.name.as_str(), f.1)).collect::<Vec<_>>(), vec![("https://bar.example/", "Bar", true), ("https://deep.example/", "Deep", false)], "{}", s.name);
            assert_eq!(h.visits.iter().map(|v| (v.url.as_str(), v.n, v.at)).collect::<Vec<_>>(), vec![("https://new.example/", 9, 1_700_000_100), ("https://old.example/", 2, 1_700_000_000)], "{}", s.name);
            assert_eq!(before, std::fs::read(s.dir.join(if s.kind == Kind::Firefox { "places.sqlite" } else { "History" })).unwrap());
        }
    }
}
