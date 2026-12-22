#![windows_subsystem = "windows"]
#[cfg(windows)]
fn main() {
    wayfarer::win::main(std::env::args().skip(1).collect())
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Wayfarer runs on Windows. `cargo run --bin preview` draws its interface on any system.")
}
