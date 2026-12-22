#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod state;
mod theme_ui;
mod views_home_lib;
mod views_now_playing;
mod views_search_dl;
mod views_settings;

use crate::state::LplayApp;
use anyhow::Result;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "lplay=info,warn".into()),
        )
        .init();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("lplay-async")
        .build()?;

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("lplay")
            .with_decorations(false)
            .with_inner_size([1240.0, 790.0])
            .with_min_inner_size([920.0, 600.0])
            .with_drag_and_drop(true),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    let rt_handle = rt.handle().clone();
    eframe::run_native(
        "lplay",
        native_options,
        Box::new(move |cc| Ok(Box::new(LplayApp::new(cc, rt_handle)))),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))?;

    Ok(())
}
