use sketchforge_native::app::SketchForgeApp;
use sketchforge_native::mcp::McpServer;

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

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SketchForge Studio")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 620.0]),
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
