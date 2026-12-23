//! Puts a new version of the Firefox edition in place once the browser has closed. The browser has downloaded it as
//! `fresh.zip` beside this program and tells us its fingerprint, which is checked again here. If anything goes wrong
//! halfway, every file goes back to where it was.
#![cfg_attr(windows, windows_subsystem = "windows")]
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

fn wait_for(pid: u32) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::*;
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, 120_000);
            let _ = CloseHandle(h);
        }
    }
    let _ = pid;
}
fn unzip(zip: &[u8], to: &Path) -> Option<()> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).ok()?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).ok()?;
        let n = PathBuf::from(f.name().ok()?.replace('\\', "/"));
        if n.components().any(|c| !matches!(c, Component::Normal(_))) {
            return None;
        }
        // everything lies in one folder, "Wayfarer"
        let rest: PathBuf = n.components().skip(1).collect();
        if rest.as_os_str().is_empty() || f.is_dir() {
            continue;
        }
        let p = to.join(rest);
        std::fs::create_dir_all(p.parent()?).ok()?;
        std::io::copy(&mut f, &mut std::fs::File::create(p).ok()?).ok()?;
    }
    Some(())
}
/// A file can stay busy for a moment after its program has ended.
fn shift(a: &Path, b: &Path) -> bool {
    for _ in 0..60 {
        if std::fs::rename(a, b).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250))
    }
    false
}
fn freshen(dir: &Path, sha: &str) -> Option<()> {
    let zip = std::fs::read(dir.join("fresh.zip")).ok()?;
    let got: String = Sha256::digest(&zip).iter().map(|b| format!("{b:02x}")).collect();
    if got != sha {
        return None;
    }
    let (new, old) = (dir.join("fresh.tmp"), dir.join("old.tmp"));
    for d in [&new, &old] {
        let _ = std::fs::remove_dir_all(d);
        std::fs::create_dir_all(d).ok()?;
    }
    unzip(&zip, &new)?;
    if !["Wayfarer.exe", "xul.dll", "omni.ja"].iter().all(|n| new.join(n).exists()) {
        return None;
    }
    let mut done: Vec<(std::ffi::OsString, bool)> = vec![];
    let mut ok = true;
    for e in std::fs::read_dir(&new).ok()?.flatten() {
        let n = e.file_name();
        let had = dir.join(&n).exists();
        if had && !shift(&dir.join(&n), &old.join(&n)) {
            ok = false;
            break;
        }
        done.push((n.clone(), had));
        if !shift(&new.join(&n), &dir.join(&n)) {
            ok = false;
            break;
        }
    }
    if !ok {
        for (n, had) in done.iter().rev() {
            let p = dir.join(n);
            if p.is_dir() { let _ = std::fs::remove_dir_all(&p); } else { let _ = std::fs::remove_file(&p); }
            if *had {
                shift(&old.join(n), &p);
            }
        }
    }
    ok.then_some(())
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (Some(pid), Some(sha), Ok(me)) = (a.get(1).and_then(|p| p.parse().ok()), a.get(2), std::env::current_exe()) else { return };
    let Some(dir) = me.parent() else { return };
    wait_for(pid);
    std::thread::sleep(Duration::from_millis(800));
    let _ = freshen(dir, sha);
    let _ = std::fs::remove_file(dir.join("fresh.zip"));
    for d in ["fresh.tmp", "old.tmp"] {
        // this very program may still lie in there; the next round takes it
        let _ = std::fs::remove_dir_all(dir.join(d));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn all_or_nothing() {
        let d = std::env::temp_dir().join(format!("freshen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("browser")).unwrap();
        for n in ["Wayfarer.exe", "xul.dll", "omni.ja", "browser/omni.ja", "mine.txt"] {
            std::fs::write(d.join(n), "old").unwrap()
        }
        let pack = |names: &[&str]| {
            let mut b = vec![];
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut b));
            for n in names {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b"new").unwrap()
            }
            z.finish().unwrap();
            let h: String = Sha256::digest(&b).iter().map(|b| format!("{b:02x}")).collect();
            std::fs::write(d.join("fresh.zip"), b).unwrap();
            h
        };
        let read = |n: &str| std::fs::read_to_string(d.join(n)).unwrap_or_default();
        let all = ["Wayfarer/Wayfarer.exe", "Wayfarer/xul.dll", "Wayfarer/omni.ja", "Wayfarer/browser/omni.ja", "Wayfarer/extra.dll"];
        let h = pack(&all);
        assert!(freshen(&d, &"0".repeat(64)).is_none() && read("xul.dll") == "old", "the wrong fingerprint");
        assert!(freshen(&d, &h).is_some());
        assert!(["Wayfarer.exe", "xul.dll", "omni.ja", "browser/omni.ja", "extra.dll"].iter().all(|n| read(n) == "new") && read("mine.txt") == "old");
        let h = pack(&all[..2]);
        assert!(freshen(&d, &h).is_none(), "half a browser");
        let h = pack(&["Wayfarer/../../evil.txt", "Wayfarer/Wayfarer.exe", "Wayfarer/xul.dll", "Wayfarer/omni.ja"]);
        assert!(freshen(&d, &h).is_none(), "a name that leads elsewhere");
        let _ = std::fs::remove_dir_all(d);
    }
}
