//! Keeps Wayfarer itself up to date: looks at its releases on GitHub, and takes only files that GitHub vouches for.
use sha2::{Digest, Sha256};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const FILE: &str = "wayfarer-windows.zip";
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha256: String,
}
/// A test build comes before the finished one it leads to.
fn order(v: &str) -> (u64, u64, u64, u64) {
    let v = v.trim_start_matches('v');
    let (v, test) = v.split_once('-').map_or((v, None), |(a, b)| (a, Some(b)));
    let mut p = v.split('.').map(|x| x.parse().unwrap_or(0));
    let mut n = || p.next().unwrap_or(0);
    (n(), n(), n(), test.map_or(u64::MAX, |t| t.rsplit('.').next().and_then(|n| n.parse().ok()).unwrap_or(0)))
}
pub fn newer(a: &str, b: &str) -> bool {
    order(a) > order(b)
}
/// Someone with a test build hears of the next test build too.
pub fn address() -> String {
    format!("https://api.github.com/repos/gdnarrator-sketch/wayfarer/releases{}", if VERSION.contains('-') { "?per_page=20" } else { "/latest" })
}
/// The newest release in GitHub's answer that this program can use.
pub fn parse(json: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let one = |v: &serde_json::Value| {
        let a = v["assets"].as_array()?.iter().find(|a| a["name"].as_str() == Some(FILE))?;
        let url = a["browser_download_url"].as_str().filter(|u| u.starts_with("https://github.com/gdnarrator-sketch/wayfarer/"))?;
        let sha256 = a["digest"].as_str()?.strip_prefix("sha256:").filter(|s| s.len() == 64)?.to_lowercase();
        (v["draft"] != true).then(|| Release { version: v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').into(), url: url.into(), sha256 })
    };
    match v.as_array() {
        Some(l) => l.iter().filter_map(one).max_by_key(|r| order(&r.version)),
        None => one(&v),
    }
}
/// Checks the download and takes the program out of it.
pub fn unpack(zip: &[u8], sha256: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let got: String = Sha256::digest(zip).iter().map(|b| format!("{b:02x}")).collect();
    if got != sha256 {
        return None;
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).ok()?;
    let n = (0..z.len()).find(|i| z.by_index(*i).is_ok_and(|f| f.name().is_ok_and(|n| n.rsplit('/').next() == Some("wayfarer.exe"))))?;
    let mut out = vec![];
    z.by_index(n).ok()?.take(200 << 20).read_to_end(&mut out).ok()?;
    (out.starts_with(b"MZ") && out.len() > 100_000).then_some(out)
}
/// Puts a new program in place of the running one, which Windows lets us rename but not overwrite. The next start
/// uses it.
pub fn swap(me: &std::path::Path, exe: &[u8]) -> bool {
    let (new, old) = (me.with_file_name("wayfarer.new.exe"), me.with_file_name("wayfarer.old.exe"));
    let _ = std::fs::remove_file(&old);
    if std::fs::write(&new, exe).is_err() || std::fs::rename(me, &old).is_err() {
        let _ = std::fs::remove_file(new);
        return false;
    }
    if std::fs::rename(&new, me).is_err() {
        let _ = std::fs::rename(old, me);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_newer_and_vouched_for() {
        assert!(newer("1.0.1", "1.0.0") && newer("1.1.0-beta.1", "1.0.9") && newer("1.1.0", "1.1.0-beta.3") && !newer("1.0.0", "1.0.0") && !newer("junk", "1.0.0"));
        let one = |v: &str, d: &str, u: &str| format!(r#"{{"tag_name":"v{v}","draft":false,"assets":[{{"name":"{FILE}","digest":"{d}","browser_download_url":"{u}"}}]}}"#);
        let (d, u) = (format!("sha256:{}", "a".repeat(64)), "https://github.com/gdnarrator-sketch/wayfarer/releases/download/x/w.zip");
        assert_eq!(parse(&one("1.2.0", &d, u)).unwrap().version, "1.2.0");
        assert_eq!(parse(&format!("[{},{}]", one("1.2.0-beta.2", &d, u), one("1.1.0", &d, u))).unwrap().version, "1.2.0-beta.2");
        assert!(parse(&one("1.2.0", "", u)).is_none() && parse(&one("1.2.0", &d, "https://evil.example/w.zip")).is_none() && parse(&one("1.2.0", &d, "https://github.com/someone/else/w.zip")).is_none() && parse("{}").is_none());
    }
    #[test]
    fn the_program_is_swapped_whole() {
        use std::io::Write;
        let mut exe = b"MZ".to_vec();
        exe.resize(150_000, 3);
        let mut b = vec![];
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut b));
        z.start_file("Wayfarer/wayfarer.exe", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&exe).unwrap();
        z.finish().unwrap();
        let h: String = Sha256::digest(&b).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(unpack(&b, &h).as_deref(), Some(&exe[..]));
        assert!(unpack(&b, &"0".repeat(64)).is_none());
        let d = std::env::temp_dir().join(format!("wayfarer-swap-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let me = d.join("wayfarer.exe");
        std::fs::write(&me, "old").unwrap();
        assert!(swap(&me, &exe) && std::fs::read(&me).unwrap() == exe && std::fs::read(d.join("wayfarer.old.exe")).unwrap() == b"old");
        let _ = std::fs::remove_dir_all(d);
    }
}
