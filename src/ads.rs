//! The ad blocker. It reads EasyList, the list that most ad blockers share, and answers for every request of a page
//! whether it is an advert. Matching is done by Brave's engine, here on this computer; nobody learns what is asked.
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::RwLock;
use std::time::{Duration, SystemTime};

/// Where the list lives. Its makers ask for a look every four days.
pub const LIST: &str = "https://easylist.to/easylist/easylist.txt";
const FRESH: Duration = Duration::from_secs(4 * 86_400);
pub static ON: AtomicBool = AtomicBool::new(true);
static ENGINE: RwLock<Option<Engine>> = RwLock::new(None);
/// Sites that may show adverts
static OK: RwLock<Vec<String>> = RwLock::new(vec![]);

pub fn allow(l: &[String]) {
    *OK.write().unwrap_or_else(|e| e.into_inner()) = l.to_vec()
}
fn spared(page: &str) -> bool {
    let h = crate::model::host(page);
    OK.read().unwrap_or_else(|e| e.into_inner()).iter().any(|o| *o == h)
}
fn file(dir: &Path) -> PathBuf {
    dir.join("adverts.txt")
}
/// Whether something is a list and not, say, a hotel's sign-in page.
fn sound(s: &str) -> bool {
    s.starts_with("[Adblock") && s.len() > 200_000 && s.lines().count() > 10_000
}
fn take(s: String) {
    let mut f = FilterSet::new(false);
    f.add_filter_list(s, ParseOptions::default());
    let e = Engine::new_with_filter_set(f);
    *ENGINE.write().unwrap_or_else(|e| e.into_inner()) = Some(e)
}
pub fn ready() -> bool {
    ENGINE.read().unwrap_or_else(|e| e.into_inner()).is_some()
}
/// Loads the list kept from last time, and gets a new one when that is due. Meant for a thread of its own.
pub fn keep(dir: &Path, get: impl Fn(&str) -> Option<Vec<u8>>) {
    let p = file(dir);
    let old = std::fs::read_to_string(&p).ok().filter(|s| sound(s));
    let age = old.as_ref().and_then(|_| std::fs::metadata(&p).ok()?.modified().ok()).and_then(|t| SystemTime::now().duration_since(t).ok()).unwrap_or(Duration::MAX);
    if let Some(s) = old {
        if !ready() {
            take(s)
        }
    }
    if age > FRESH {
        if let Some(s) = get(LIST).and_then(|b| String::from_utf8(b).ok()).filter(|s| sound(s)) {
            let t = p.with_extension("new");
            if std::fs::write(&t, &s).is_ok() {
                let _ = std::fs::rename(t, &p);
            }
            take(s)
        }
    }
}
/// `kind` as the web calls it: script, image, xmlhttprequest and so on.
pub fn advert(url: &str, page: &str, kind: &str) -> bool {
    if !ON.load(Relaxed) || !page.starts_with("http") || spared(page) {
        return false;
    }
    let e = ENGINE.read().unwrap_or_else(|e| e.into_inner());
    let Some(e) = e.as_ref() else { return false };
    Request::new(url, page, kind, "GET").is_ok_and(|q| e.check_network_request(&q).should_block())
}
/// Who an address belongs to, for the report: the last two parts of its name, three where the last two are a country's.
pub fn owner(url: &str) -> String {
    let h = crate::model::host(url);
    let p: Vec<&str> = h.split('.').collect();
    let n = if p.len() > 2 && p[p.len() - 1].len() == 2 && p[p.len() - 2].len() <= 3 { 3 } else { 2 };
    p[p.len().saturating_sub(n)..].join(".")
}
fn css(l: impl Iterator<Item = String>) -> String {
    // one bad selector spoils a whole rule, so they go in one by one
    l.filter(|s| !s.contains(['{', '}', '<']) && s.len() < 400).map(|s| format!("{s}{{display:none!important}}\n")).collect()
}
/// What hides the empty places that adverts leave on a page.
pub fn hide(page: &str) -> String {
    if !ON.load(Relaxed) || !page.starts_with("http") || spared(page) {
        return String::new();
    }
    let e = ENGINE.read().unwrap_or_else(|e| e.into_inner());
    e.as_ref().map_or(String::new(), |e| css(e.url_cosmetic_resources(page).hide_selectors.into_iter()))
}
/// The same for the names a page really uses. `names` is what `NAMES` reports.
pub fn hide_named(page: &str, names: &str) -> String {
    let Ok((c, i)) = serde_json::from_str::<(Vec<String>, Vec<String>)>(names) else { return String::new() };
    if !ON.load(Relaxed) || !page.starts_with("http") || spared(page) {
        return String::new();
    }
    let e = ENGINE.read().unwrap_or_else(|e| e.into_inner());
    let Some(e) = e.as_ref() else { return String::new() };
    let u = e.url_cosmetic_resources(page);
    if u.generichide {
        return String::new();
    }
    css(e.hidden_class_id_selectors(&c, &i, &u.exceptions).into_iter())
}
/// Asks a page for the class and id names in it.
pub const NAMES: &str = "(()=>{const c=new Set,i=new Set;for(const e of document.querySelectorAll('[class],[id]')){if(c.size+i.size>6000)break;if(e.id)i.add(e.id);for(const n of e.classList)c.add(n)}return[[...c],[...i]]})()";
/// Puts styles into a page without touching its own.
pub fn dress(css: &str) -> String {
    let q = serde_json::to_string(css).unwrap_or_default();
    format!("(()=>{{try{{const s=new CSSStyleSheet;for(const r of {q}.split('\\n'))if(r)try{{s.insertRule(r,s.cssRules.length)}}catch(e){{}}document.adoptedStyleSheets=[...document.adoptedStyleSheets,s]}}catch(e){{}}}})()")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_adverts_and_leaves_the_rest() {
        let list = "[Adblock Plus 2.0]\n||doubleclick.net^$third-party\n/banner-ads/*$image\n@@||good.example/banner-ads/ok.png\n##.ad-box\nnews.example##.sponsored\nshop.example#@#.ad-box\n";
        take(list.into());
        let p = "https://news.example/today";
        assert!(advert("https://ad.doubleclick.net/x.js", p, "script"));
        assert!(advert("https://cdn.example/banner-ads/1.png", p, "image") && !advert("https://good.example/banner-ads/ok.png", p, "image"));
        assert!(!advert("https://news.example/app.js", p, "script") && !advert("https://ad.doubleclick.net/x.js", "about:blank", "script"));
        assert!(hide(p).contains(".sponsored") && !hide("https://other.example/").contains(".sponsored"));
        assert!(hide_named("https://other.example/", r#"[["ad-box","text"],[]]"#).contains(".ad-box"));
        assert!(hide_named("https://shop.example/", r#"[["ad-box"],[]]"#).is_empty() && hide_named(p, "junk").is_empty());
        // a site you want to support
        allow(&["news.example".into()]);
        assert!(!advert("https://ad.doubleclick.net/x.js", p, "script") && hide(p).is_empty());
        allow(&[]);
        assert_eq!((owner("https://a.b.doubleclick.net/x"), owner("https://ads.shop.co.uk/")), ("doubleclick.net".into(), "shop.co.uk".into()));
        assert!(!sound("<html>Welcome to the hotel</html>"));
        // the real list, when it is at hand
        if let Ok(s) = std::fs::read_to_string("/tmp/ubo/easylist.txt") {
            assert!(sound(&s));
            let t = std::time::Instant::now();
            take(s);
            println!("list read in {:?}", t.elapsed());
            let t = std::time::Instant::now();
            for i in 0..1000 {
                advert(&format!("https://static.site{i}.example/assets/app-{i}.js"), p, "script");
            }
            println!("{:?} for each request", t.elapsed() / 1000);
            for (u, k) in [("https://securepubads.g.doubleclick.net/tag/js/gpt.js", "script"), ("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js", "script"), ("https://c.amazon-adsystem.com/aax2/apstag.js", "script")] {
                assert!(advert(u, p, k), "{u}")
            }
            for u in ["https://www.youtube.com/s/player/base.js", "https://upload.wikimedia.org/logo.png", "https://cdn.jsdelivr.net/npm/jquery", "https://github.githubassets.com/assets/app.js"] {
                assert!(!advert(u, "https://www.example.org/", "script"), "{u}")
            }
        }
    }
}
