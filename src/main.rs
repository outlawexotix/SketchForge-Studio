#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use sketchforge_native::app::SketchForgeApp;
use sketchforge_native::mcp::McpServer;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/sketchforge_icon_256.png");

fn load_app_icon() -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn main() {
    let is_mcp_mode = std::env::args().skip(1).any(|arg| arg == "--mcp");
    if is_mcp_mode {
        let mut server = McpServer::new();
        if let Err(err) = server.run_stdio() {
            eprintln!("SketchForge MCP server error: {err}");
            std::process::exit(1);
        }
        return;
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("SketchForge Studio")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([960.0, 620.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    if let Err(err) = eframe::run_native(
        "SketchForge Studio",
        native_options,
        Box::new(|cc| Ok(Box::new(SketchForgeApp::new(cc)))),
    ) {
        eprintln!("Failed to launch SketchForge Studio: {err}");
        std::process::exit(1);
    }
}
