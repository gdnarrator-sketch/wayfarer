//! What Wayfarer remembers, and what it makes of what you type.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const SETTINGS: &str = "wayfarer:settings";
pub const HISTORY: &str = "wayfarer:history";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Fave {
    pub url: String,
    pub name: String,
    /// Kept in the sidebar only, not on the start page. These come after all others.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Day {
    /// Requests stopped, by tracker
    pub who: BTreeMap<String, u32>,
    pub sites: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    /// Seconds since 1970
    pub at: i64,
    pub n: u32,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Look {
    Auto,
    Light,
    Dark,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Buttons {
    Left,
    Right,
}
/// How the window is drawn. `Match` follows Simple Shell where it is installed.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Style {
    Match,
    GoldenGate,
    Tahoe,
    Sequoia,
    Sonoma,
    Ventura,
}
pub const STYLES: [(&str, Style); 5] = [("Golden Gate", Style::GoldenGate), ("Tahoe", Style::Tahoe), ("Sequoia", Style::Sequoia), ("Sonoma", Style::Sonoma), ("Ventura", Style::Ventura)];
/// Search engines: name, address with the words at the end
pub const ENGINES: &[(&str, &str)] = &[
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Startpage", "https://www.startpage.com/do/search?q="),
    ("Brave Search", "https://search.brave.com/search?q="),
    ("Ecosia", "https://www.ecosia.org/search?q="),
    ("Google", "https://www.google.com/search?q="),
    ("Bing", "https://www.bing.com/search?q="),
];
pub const MODES: [(&str, &str); 3] = [
    ("Light", "Stops only harmful trackers, like cryptominers. Sites work as their makers intended."),
    ("Moderate", "Stops known trackers and limits the rest. Almost every site still works."),
    ("Strict", "Stops the most. A few sites may lose sign-ins, comments or videos."),
];

/// Settings, favorites and the privacy report. Kept in `wayfarer.json`; every field may be missing.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub faves: Vec<Fave>,
    pub days: BTreeMap<String, Day>,
    /// Tracker prevention: 0 light, 1 moderate, 2 strict
    pub level: u8,
    pub search: String,
    pub look: Look,
    pub style: Style,
    /// Whether the suggestion to get Simple Shell has been answered
    pub asked_shell: bool,
    pub buttons: Buttons,
    /// Reopen last time's tabs
    pub reopen: bool,
    pub tabs: Vec<String>,
    pub keep_history: bool,
    /// Tabs you haven't looked at for a while stop using the processor
    pub sleep: bool,
    pub gpc: bool,
    pub passwords: bool,
    /// Ask for the encrypted page first
    pub https: bool,
    /// Drop the parts of links that only follow you around
    pub strip: bool,
    /// Keep the network address from calls and games out of pages' reach
    pub webrtc: bool,
    pub no_notify: bool,
    pub no_crash: bool,
    /// Microsoft's check of dangerous sites and files
    pub smart: bool,
    /// Block adverts, except on the sites in `ads_ok`
    pub ads: bool,
    pub ads_ok: Vec<String>,
    /// Get new versions of Wayfarer by itself
    pub update: bool,
    // these are drastic, so they are off until chosen
    pub wipe: bool,
    pub no_js: bool,
    /// No animation, plain panels
    pub lite: bool,
    /// Window place: x, y, width, height, maximized
    pub place: Option<(i32, i32, i32, i32, bool)>,
}
impl Default for Data {
    fn default() -> Self {
        let f = Fave::new;
        Data {
            faves: vec![f("https://www.wikipedia.org/", "Wikipedia"), f("https://www.youtube.com/", "YouTube"), f("https://github.com/", "GitHub"), f("https://www.reddit.com/", "Reddit")],
            days: BTreeMap::new(),
            level: 2,
            search: ENGINES[0].1.into(),
            look: Look::Auto,
            style: Style::Match,
            asked_shell: false,
            buttons: Buttons::Left,
            reopen: false,
            tabs: vec![],
            keep_history: true,
            sleep: true,
            gpc: true,
            passwords: false,
            https: true,
            strip: true,
            webrtc: true,
            no_notify: true,
            no_crash: true,
            smart: true,
            ads: true,
            ads_ok: vec![],
            update: true,
            wipe: false,
            no_js: false,
            lite: false,
            place: None,
        }
    }
}
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
pub fn now() -> i64 {
    chrono::Local::now().timestamp()
}
pub struct Week {
    pub list: Vec<(String, u32)>,
    pub total: u32,
    pub sites: usize,
}
impl Data {
    pub fn engine(&self) -> &str {
        ENGINES.iter().find(|e| e.1 == self.search).map_or("the web", |e| e.0)
    }
    /// The last seven days; older ones are forgotten.
    pub fn week(&mut self) -> Week {
        let from = (chrono::Local::now() - chrono::Duration::days(6)).format("%Y-%m-%d").to_string();
        self.days.retain(|d, _| *d >= from);
        let (mut all, mut sites) = (HashMap::<&str, u32>::new(), HashSet::<&str>::new());
        for d in self.days.values() {
            for (k, n) in &d.who {
                *all.entry(k).or_default() += n
            }
            sites.extend(d.sites.iter().map(|s| s.as_str()))
        }
        let mut list: Vec<(String, u32)> = all.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        Week { total: list.iter().map(|l| l.1).sum(), sites: sites.len(), list }
    }
    pub fn blocked(&mut self, who: &str, page: &str) {
        let d = self.days.entry(today()).or_default();
        *d.who.entry(who.into()).or_default() += 1;
        if !page.is_empty() && !d.sites.iter().any(|s| s == page) {
            d.sites.push(page.into())
        }
    }
    /// How many bookmarks the start page shows.
    pub fn front(&self) -> usize {
        self.faves.iter().take_while(|f| !f.more).count()
    }
    pub fn starred(&self, url: &str) -> bool {
        self.faves.iter().any(|f| f.url == url)
    }
    pub fn star(&mut self, url: &str, title: &str) {
        if let Some(i) = self.faves.iter().position(|f| f.url == url) {
            self.faves.remove(i);
        } else if url.starts_with("http") {
            let at = self.front();
            self.faves.insert(at, Fave::new(url, title))
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct History {
    /// Newest last
    pub list: Vec<Visit>,
}
impl History {
    pub fn add(&mut self, url: &str, title: &str) {
        if !url.starts_with("http") {
            return;
        }
        let n = match self.list.iter().rposition(|v| v.url == url) {
            Some(i) => self.list.remove(i).n,
            None => 0,
        };
        self.list.push(Visit { url: url.into(), title: title.into(), at: now(), n: n + 1 });
        if self.list.len() > 5000 {
            self.list.drain(..500);
        }
    }
    pub fn title(&mut self, url: &str, title: &str) {
        if let Some(v) = self.list.iter_mut().rev().take(50).find(|v| v.url == url) {
            v.title = title.into()
        }
    }
    pub fn forget(&mut self, url: &str) {
        self.list.retain(|v| v.url != url)
    }
    /// The sites you come back to, for the start page.
    pub fn often(&self, n: usize, skip: &[Fave]) -> Vec<Visit> {
        let mut by: HashMap<String, Visit> = HashMap::new();
        for v in &self.list {
            let h = host(&v.url);
            let e = by.entry(h).or_insert_with(|| Visit { n: 0, ..v.clone() });
            e.n += v.n;
            // the shortest address is most likely the front door
            if v.url.len() < e.url.len() {
                (e.url, e.title) = (v.url.clone(), v.title.clone())
            }
            e.at = e.at.max(v.at);
        }
        let mut v: Vec<Visit> = by.into_values().filter(|v| v.n >= 3 && !skip.iter().any(|f| host(&f.url) == host(&v.url))).collect();
        v.sort_by(|a, b| b.n.cmp(&a.n).then(b.at.cmp(&a.at)));
        v.truncate(n);
        v
    }
}

/// `example.com` from an address, without `www.`
pub fn host(u: &str) -> String {
    let r = u.split_once("://").map_or("", |x| x.1);
    let h = r.split(['/', '?', '#']).next().unwrap_or("");
    let h = h.rsplit('@').next().unwrap_or("");
    let h = if h.starts_with('[') { h.split_inclusive(']').next().unwrap_or("") } else { h.split(':').next().unwrap_or("") };
    let h = h.to_lowercase();
    h.strip_prefix("www.").map(|s| s.to_string()).unwrap_or(h)
}
fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else if b == b' ' { "+".into() } else { format!("%{b:02X}") }).collect()
}
/// The address itself if it looks like one, otherwise a search. Empty for nothing usable.
pub fn address(t: &str, search: &str) -> String {
    let t = t.trim();
    if t.is_empty() {
        return String::new();
    }
    let low = t.to_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        return t.into();
    }
    if low == SETTINGS || low == HISTORY {
        return low;
    }
    let spaced = t.chars().any(|c| c.is_whitespace());
    let name = low.split(['/', '?', '#']).next().unwrap_or("");
    let (bare, port) = match name.rsplit_once(':') {
        Some((a, p)) if !p.is_empty() && p.len() < 6 && p.bytes().all(|b| b.is_ascii_digit()) && !a.is_empty() => (a, true),
        _ => (name, false),
    };
    let ip4 = bare.split('.').count() == 4 && bare.split('.').all(|p| p.parse::<u8>().is_ok());
    let ip6 = bare.starts_with('[') && bare.ends_with(']') && bare.len() > 3 && bare[1..bare.len() - 1].bytes().all(|b| b.is_ascii_hexdigit() || b == b':');
    if !spaced && (bare == "localhost" || ip4 || ip6) {
        return format!("http://{t}");
    }
    let end = bare.rsplit('.').next().unwrap_or("");
    let dotted = bare.contains('.') && !bare.starts_with('.') && !bare.contains("..") && end.chars().count() >= 2 && end.chars().all(|c| c.is_alphabetic());
    let plain = bare.chars().all(|c| c.is_alphanumeric() || c == '.' || c == '-' || c == '_');
    if !spaced && plain && (dotted || (port && bare.contains('.'))) {
        return format!("https://{t}");
    }
    format!("{search}{}", encode(t))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sug {
    /// Search for, or go to, exactly what was typed
    Go { url: String, text: String, search: bool },
    Tab { id: u32, title: String, url: String },
    Fave { title: String, url: String },
    Past { title: String, url: String },
}
impl Sug {
    pub fn url(&self) -> &str {
        match self {
            Sug::Go { url, .. } | Sug::Tab { url, .. } | Sug::Fave { url, .. } | Sug::Past { url, .. } => url,
        }
    }
}
/// How well something fits what was typed; 0 for not at all.
fn fits(q: &[String], url: &str, title: &str) -> u32 {
    let h = host(url);
    let rest = url.split_once("://").map_or(url, |x| x.1).to_lowercase();
    let t = title.to_lowercase();
    let mut n = 0;
    for w in q {
        n += if h.starts_with(w.as_str()) {
            60
        } else if t.starts_with(w.as_str()) {
            34
        } else if t.split(|c: char| !c.is_alphanumeric()).any(|x| x.starts_with(w.as_str())) || h.split('.').any(|x| x.starts_with(w.as_str())) {
            24
        } else if rest.contains(w.as_str()) || t.contains(w.as_str()) {
            8
        } else {
            return 0;
        }
    }
    n
}
/// Everything here comes from this computer: nothing you type leaves it until you press Enter.
pub fn suggest(t: &str, d: &Data, h: &History, tabs: &[(u32, String, String)]) -> Vec<Sug> {
    let t = t.trim();
    if t.is_empty() {
        return vec![];
    }
    let url = address(t, &d.search);
    let search = url.starts_with(&d.search) && !t.starts_with("http");
    let mut out = vec![Sug::Go { url: url.clone(), text: t.into(), search }];
    let q: Vec<String> = t.to_lowercase().trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").split_whitespace().map(|s| s.into()).collect();
    let mut v: Vec<(u32, Sug)> = vec![];
    for (id, title, u) in tabs {
        let n = fits(&q, u, title);
        if n > 0 {
            v.push((n + 30, Sug::Tab { id: *id, title: title.clone(), url: u.clone() }))
        }
    }
    for f in &d.faves {
        let n = fits(&q, &f.url, &f.name);
        if n > 0 {
            v.push((n + 24, Sug::Fave { title: f.name.clone(), url: f.url.clone() }))
        }
    }
    let t0 = now();
    for x in h.list.iter().rev().take(3000) {
        let n = fits(&q, &x.url, &x.title);
        if n > 0 {
            let fresh = match (t0 - x.at) / 86_400 {
                0 => 12,
                1..=6 => 6,
                _ => 0,
            };
            // a front page beats the pages below it
            let short = if x.url.trim_end_matches('/').matches('/').count() == 2 { 8 } else { 0 };
            v.push((n + (x.n.min(20)) + fresh + short, Sug::Past { title: x.title.clone(), url: x.url.clone() }))
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen = HashSet::new();
    for (_, s) in v {
        let k = s.url().trim_end_matches('/').to_string();
        if seen.insert(k) {
            out.push(s)
        }
        if out.len() > 7 {
            break;
        }
    }
    out
}

/// Where Wayfarer keeps its things.
pub fn dir() -> PathBuf {
    let b = std::env::var_os("WAYFARER_HOME").map(PathBuf::from).or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Wayfarer")));
    let d = b.unwrap_or_else(|| std::env::temp_dir().join("wayfarer"));
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn load<T: Default + serde::de::DeserializeOwned>(p: &Path) -> T {
    let Ok(b) = std::fs::read(p) else { return T::default() };
    match serde_json::from_slice(&b) {
        Ok(v) => v,
        Err(_) => {
            // unreadable: keep it aside rather than write over it
            let _ = std::fs::rename(p, p.with_extension("damaged.json"));
            T::default()
        }
    }
}
/// Written beside and then swapped in, so a power cut can't leave half a file.
pub fn store<T: Serialize>(p: &Path, v: &T) {
    let t = p.with_extension("new");
    if serde_json::to_vec(v).ok().and_then(|b| std::fs::write(&t, b).ok()).is_some() {
        let _ = std::fs::rename(&t, p);
    }
}

/// The same link without the parts that exist only to follow people; None if there are none.
pub fn clean(url: &str) -> Option<String> {
    const EXACT: &[&str] = &["fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid", "igshid", "igsh", "mc_eid", "mc_cid", "_hsenc", "_hsmi", "mkt_tok", "oly_anon_id", "oly_enc_id", "vero_id", "wickedid", "s_cid", "ml_subscriber", "ml_subscriber_hash", "rb_clickid", "irclickid", "_openstat"];
    let (rest, frag) = url.split_once('#').map_or((url, None), |x| (x.0, Some(x.1)));
    let (base, q) = rest.split_once('?')?;
    let keep: Vec<&str> = q
        .split('&')
        .filter(|p| {
            let k = p.split('=').next().unwrap_or("").to_lowercase();
            !(k.starts_with("utm_") || EXACT.contains(&k.as_str()))
        })
        .collect();
    if keep.len() == q.split('&').count() {
        return None;
    }
    let mut o = base.to_string();
    if !keep.is_empty() {
        o = format!("{o}?{}", keep.join("&"))
    }
    if let Some(f) = frag {
        o = format!("{o}#{f}")
    }
    Some(o)
}
/// Names that never leave this computer or the house.
pub fn local(host: &str) -> bool {
    host == "localhost" || !host.contains('.') || host.ends_with(".local") || host.ends_with(".localhost") || host.starts_with("127.") || host.starts_with("192.168.") || host.starts_with("10.") || host.starts_with('[')
}
/// The tracking company a request goes to, if it is a known one, and whether only Strict stops it:
/// those also carry things people may want, such as comments and embedded posts.
pub fn tracker(url: &str) -> Option<(&'static str, bool)> {
    static SET: std::sync::OnceLock<HashMap<&'static str, bool>> = std::sync::OnceLock::new();
    let set = SET.get_or_init(|| trackers().collect());
    let h = host(url);
    let mut s = h.as_str();
    loop {
        if let Some((t, strict)) = set.get_key_value(s) {
            return Some((t, *strict));
        }
        s = s.split_once('.')?.1;
    }
}
pub fn trackers() -> impl Iterator<Item = (&'static str, bool)> {
    let (a, b) = include_str!("trackers.txt").split_once("# strict").unwrap();
    a.split_whitespace().map(|t| (t, false)).chain(b.split_whitespace().map(|t| (t, true)))
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: &str = "https://duckduckgo.com/?q=";
    #[test]
    fn addresses_and_searches() {
        for (a, b) in [
            ("example.com", "https://example.com"),
            ("example.com/a b", "https://duckduckgo.com/?q=example.com%2Fa+b"),
            ("news.bbc.co.uk/world?x=1", "https://news.bbc.co.uk/world?x=1"),
            ("HTTP://Example.com/", "HTTP://Example.com/"),
            ("localhost:3000/x", "http://localhost:3000/x"),
            ("192.168.0.1", "http://192.168.0.1"),
            ("[::1]:80/", "http://[::1]:80/"),
            ("example.com:8080", "https://example.com:8080"),
            ("münchen.de", "https://münchen.de"),
            ("what is rust", "https://duckduckgo.com/?q=what+is+rust"),
            ("1.5", "https://duckduckgo.com/?q=1.5"),
            ("a..b", "https://duckduckgo.com/?q=a..b"),
            ("main.rs?", "https://main.rs?"),
            ("c++", "https://duckduckgo.com/?q=c%2B%2B"),
            ("me@example.com", "https://duckduckgo.com/?q=me%40example.com"),
            ("wayfarer:settings", SETTINGS),
            ("  ", ""),
            // never a script or a file from the address bar
            ("javascript:alert(1)", "https://duckduckgo.com/?q=javascript%3Aalert%281%29"),
            ("file:///c:/x", "https://duckduckgo.com/?q=file%3A%2F%2F%2Fc%3A%2Fx"),
        ] {
            assert_eq!(address(a, S), b, "{a}")
        }
        assert_eq!(host("https://www.Example.com:80/x?y"), "example.com");
        assert_eq!(host("https://user:pw@evil.com/"), "evil.com");
        assert_eq!(host("https://google.com@evil.com/"), "evil.com");
    }
    #[test]
    fn links_lose_their_tails() {
        let c = |u: &str| clean(u);
        assert_eq!(c("https://a.com/x?id=3&utm_source=n&fbclid=9#top").as_deref(), Some("https://a.com/x?id=3#top"));
        assert_eq!(c("https://a.com/?UTM_medium=mail").as_deref(), Some("https://a.com/"));
        assert_eq!(c("https://a.com/?q=utm_source"), None);
        assert_eq!(c("https://a.com/x"), None);
        assert!(local("localhost") && local("printer") && local("192.168.0.4") && !local("example.com"));
    }
    #[test]
    fn trackers_are_matched_by_whole_names() {
        assert!(tracker("https://stats.g.doubleclick.net/x").is_some());
        assert!(tracker("https://doubleclick.net").is_some());
        assert!(tracker("https://notdoubleclick.net/").is_none());
        assert!(tracker("https://doubleclick.net.example.com/").is_none());
        assert!(trackers().count() > 250 && trackers().all(|(t, _)| t.contains('.') && !t.contains('/')));
        assert_eq!(tracker("https://disqus.com/embed.js"), Some(("disqus.com", true)));
        // places people go to must not be on the list
        for ok in ["https://www.google.com/", "https://www.facebook.com/", "https://twitter.com/", "https://www.linkedin.com/feed", "https://www.bing.com/", "https://www.amazon.com/", "https://segment.com/", "https://www.yandex.ru/"] {
            assert!(tracker(ok).is_none(), "{ok}")
        }
    }
    #[test]
    fn suggestions_put_the_best_first() {
        let mut h = History::default();
        for _ in 0..3 {
            h.add("https://github.com/rust-lang/rust", "rust-lang/rust: Empowering everyone")
        }
        h.add("https://doc.rust-lang.org/book/", "The Rust Programming Language");
        h.add("https://example.com/", "Example");
        let d = Data::default();
        let s = suggest("git", &d, &h, &[(4, "Pull requests".into(), "https://github.com/pulls".into())]);
        assert!(matches!(&s[0], Sug::Go { search: true, text, .. } if text == "git"));
        assert!(matches!(&s[1], Sug::Tab { id: 4, .. }), "{s:?}");
        assert!(s.iter().any(|x| x.url() == "https://github.com/"));
        assert!(suggest("rust book", &d, &h, &[]).iter().any(|x| x.url().contains("/book/")));
        assert_eq!(suggest("zzz", &d, &h, &[]).len(), 1);
        assert_eq!(h.list.iter().find(|v| v.url.contains("rust-lang/rust")).unwrap().n, 3);
        assert_eq!(h.often(5, &[]).len(), 1);
    }
    #[test]
    fn files_survive_trouble() {
        let d = std::env::temp_dir().join(format!("wf-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("wayfarer.json");
        // the 0.2 file, which knew fewer things
        std::fs::write(&p, r#"{"faves":[{"url":"https://a.b/","name":"A"}],"days":{},"level":1,"search":"https://duckduckgo.com/?q="}"#).unwrap();
        let v: Data = load(&p);
        assert!(v.level == 1 && v.faves.len() == 1 && v.keep_history);
        store(&p, &v);
        assert_eq!(load::<Data>(&p).faves, v.faves);
        std::fs::write(&p, "{half").unwrap();
        assert_eq!(load::<Data>(&p).faves.len(), 4);
        assert!(d.join("wayfarer.damaged.json").exists());
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn the_report_covers_a_week() {
        let mut d = Data::default();
        d.days.insert("2001-01-01".into(), Day { who: [("old.com".to_string(), 9)].into(), sites: vec!["x".into()] });
        d.blocked("doubleclick.net", "news.com");
        d.blocked("doubleclick.net", "news.com");
        d.blocked("criteo.com", "shop.com");
        let w = d.week();
        assert_eq!((w.total, w.sites, w.list[0].clone()), (3, 2, ("doubleclick.net".into(), 2)));
    }
}
