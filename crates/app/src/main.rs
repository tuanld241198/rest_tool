//! rest-tool: giao diện desktop (egui). Logic nằm ở `rest_tool_core`.
// Bản release trên Windows không mở cửa sổ console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod file_dialog;
mod fonts;
#[cfg(feature = "heap-stats")]
mod heapstat;
mod image_view;
mod json;
mod query;
mod state;
mod suggest;
mod theme;
mod trim;
mod ui;
mod vars;
mod worker;

use std::path::PathBuf;

use eframe::egui;

#[cfg(feature = "heap-stats")]
#[global_allocator]
static ALLOC: heapstat::Counting = heapstat::Counting;

fn main() -> eframe::Result {
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(config::default_collection_path);
    let mut state = state::AppState::open(path);
    state.dark_mode = config::load_dark_mode();
    state.settings = config::load_settings();

    // Dùng cho chụp màn hình/đo tự động: chọn sẵn request theo đường dẫn "Thư mục/Tên".
    if let Ok(path) = std::env::var("RT_GUI_SELECT_PATH") {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if let Some(id) = state.collection.find_by_path(&parts) {
            state.select(id);
        }
    }
    if let Ok(q) = std::env::var("RT_GUI_SEARCH") {
        state.search.open = true;
        state.search.query = q;
    }
    // Dùng cho chụp màn hình: mở sẵn hộp thoại Cài đặt ở chế độ proxy off|custom|auto.
    if let Ok(mode) = std::env::var("RT_GUI_SETTINGS") {
        let mut d = state.settings.clone();
        d.proxy.mode = match mode.as_str() {
            "off" => rest_tool_core::ProxyMode::Off,
            "custom" => rest_tool_core::ProxyMode::Custom,
            _ => rest_tool_core::ProxyMode::Auto,
        };
        state.dialog = Some(state::Dialog::Settings(d));
    }
    if let Ok(dark) = std::env::var("RT_GUI_DARK") {
        state.dark_mode = dark == "1";
    }

    // Dùng cho đo RAM: gửi sẵn một request khi khởi động để tính cả luồng mạng.
    if let Ok(url) = std::env::var("RT_GUI_SEND_URL") {
        if !url.is_empty() {
            state.editor.url = url;
        }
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
            theme::apply(&cc.egui_ctx, state.dark_mode);
            if let Ok(tab) = std::env::var("RT_GUI_TAB") {
                ui::show_tab(&cc.egui_ctx, &tab);
            }
            Ok(Box::new(ui::App::new(state)))
        }),
    )
}
