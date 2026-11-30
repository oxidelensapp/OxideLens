//! OxideLens desktop entry point.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    oxidelens_desktop::run();
}
