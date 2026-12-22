#![windows_subsystem = "windows"]

mod app;
mod apps;
mod everything;
mod icons;
mod render;
mod theme;
mod win32;

fn main() {
    app::run();
}
