#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    alien_gpui::window::run(alien_gpui::app::open)
}
