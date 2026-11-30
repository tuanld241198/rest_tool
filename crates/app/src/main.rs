//! rest-tool: giao diện desktop (egui). Logic nằm ở `rest_tool_core`.
// Bản release trên Windows không mở cửa sổ console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod fonts;
mod state;
mod ui;
mod worker;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(config::default_collection_path);
    let mut state = state::AppState::open(path);

    // Dùng cho đo RAM: gửi sẵn một request khi khởi động để tính cả luồng mạng.
    if let Ok(url) = std::env::var("RT_GUI_SEND_URL") {
        state.editor.url = url;
        state.send();
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("rest-tool")
            .with_inner_size([1100.0, 720.0]),
        renderer: eframe::Renderer::Glow,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "rest-tool",
        options,
        Box::new(|cc| {
            fonts::install(&cc.egui_ctx);
            Ok(Box::new(ui::App::new(state)))
        }),
    )
}
