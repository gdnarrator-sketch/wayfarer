//! Puts the icon and version into the Windows program. Skipped where no resource compiler is found.
use std::process::Command;
fn main() {
    println!("cargo:rerun-if-changed=assets/app/wayfarer.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::env::var("OUT_DIR").unwrap();
    let ico = std::fs::canonicalize("assets/app/wayfarer.ico").unwrap().to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/");
    let v = std::env::var("CARGO_PKG_VERSION").unwrap();
    let n: String = v.split(['.', '-']).take(3).collect::<Vec<_>>().join(",");
    let rc = format!("{out}/app.rc");
    std::fs::write(
        &rc,
        format!("1 ICON \"{ico}\"\n1 VERSIONINFO\nFILEVERSION {n},0\nPRODUCTVERSION {n},0\nBEGIN\n BLOCK \"StringFileInfo\"\n BEGIN\n  BLOCK \"040904b0\"\n  BEGIN\n   VALUE \"FileDescription\", \"Wayfarer\"\n   VALUE \"ProductName\", \"Wayfarer\"\n   VALUE \"FileVersion\", \"{v}\"\n   VALUE \"ProductVersion\", \"{v}\"\n  END\n END\n BLOCK \"VarFileInfo\"\n BEGIN\n  VALUE \"Translation\", 0x409, 1200\n END\nEND\n"),
    )
    .unwrap();
    let gnu = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let obj = format!("{out}/app.{}", if gnu { "o" } else { "res" });
    let ok = if gnu {
        ["x86_64-w64-mingw32-windres", "windres"].iter().any(|w| Command::new(w).args([&rc, "-O", "coff", "-o", &obj]).status().map_or(false, |s| s.success()))
    } else {
        rc_exe().map_or(false, |p| Command::new(p).args(["/nologo", "/fo", &obj, &rc]).status().map_or(false, |s| s.success()))
    };
    if ok {
        println!("cargo:rustc-link-arg-bin=wayfarer={obj}")
    } else {
        println!("cargo:warning=no resource compiler found, so the program has no icon")
    }
}
/// The newest rc.exe in the Windows SDK.
fn rc_exe() -> Option<std::path::PathBuf> {
    let d = std::path::Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut v: Vec<_> = std::fs::read_dir(d).ok()?.flatten().map(|e| e.path().join(r"x64\rc.exe")).filter(|p| p.is_file()).collect();
    v.sort();
    v.pop()
}
