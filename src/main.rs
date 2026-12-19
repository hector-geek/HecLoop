#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(non_snake_case)]
#[cfg(windows)]
mod win;
#[cfg(windows)]
fn main() {
    win::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("TenKeyClicker requires Windows x64");
}
