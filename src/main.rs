#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(clippy::too_many_arguments)]
mod bru;
mod collection;
mod config;
mod git;
mod http;
mod import;
mod model;
mod script;
#[cfg(test)]
mod tests;
mod ui;
mod vars;
mod yaml;

use eframe::egui;

fn main() -> eframe::Result {
    // git memanggil binary ini lagi untuk meminta token
    if git::askpass() {
        return Ok(());
    }
    let arg = std::env::args().nth(1).map(std::path::PathBuf::from).filter(|p| p.is_dir());
    let icon = image::load_from_memory(include_bytes!("../assets/icons/256.png")).map(|i| i.to_rgba8()).ok();
    let mut vp = egui::ViewportBuilder::default()
        .with_app_id("kancil")
        .with_title("Kancil")
        .with_inner_size([1320.0, 820.0])
        .with_min_inner_size([860.0, 540.0])
        .with_decorations(false)
        .with_drag_and_drop(true);
    if let Some(i) = icon {
        vp = vp.with_icon(egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() });
    }
    let opt = eframe::NativeOptions { viewport: vp, renderer: eframe::Renderer::Glow, ..Default::default() };
    eframe::run_native("kancil", opt, Box::new(move |cc| Ok(Box::new(ui::app::App::new(cc, arg)))))
}
