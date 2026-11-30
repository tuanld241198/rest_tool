//! Vẽ giao diện bằng egui. Mọi logic nằm trong `AppState`; file này chỉ vẽ và gọi hành động.

use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, ComboBox, Event, Id, Key, RichText, ScrollArea, TextEdit, Ui};
use rest_tool_core::{Item, ItemId};

use crate::config;
use crate::state::{AppState, Dialog, HeaderRow, METHODS, ResponseState};
use crate::worker::Worker;

pub struct App {
    pub state: AppState,
    worker: Option<Worker>,
    autoquit: Option<Instant>,
}

impl App {
    pub fn new(state: AppState) -> Self {
        // Dùng cho đo RAM tự động: tự đóng sau N ms.
        let autoquit = std::env::var("RT_GUI_AUTOQUIT_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .map(|ms| Instant::now() + Duration::from_millis(ms));
        Self {
            state,
            worker: None,
            autoquit,
        }
    }

    fn dispatch(&mut self, ctx: &egui::Context) {
        if self.state.outbox.is_empty() {
            return;
        }
        let worker = self.worker.get_or_insert_with(|| {
            let ctx = ctx.clone();
            Worker::spawn(move || ctx.request_repaint())
        });
        for (id, spec) in self.state.outbox.drain(..) {
            worker.submit(id, spec);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(w) = &self.worker {
            while let Some((id, result)) = w.try_recv() {
                self.state.receive(id, result);
            }
        }
        if let Some(deadline) = self.autoquit {
            let now = Instant::now();
            if now >= deadline {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(deadline - now);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        draw(ui, &mut self.state);
        let ctx = ui.ctx().clone();
        self.dispatch(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.state.dirty {
            self.state.save();
        }
        config::remember(&self.state.collection_path);
    }
}

/// Vẽ toàn bộ giao diện. Tách khỏi `App` để test chạy được không cần cửa sổ.
pub fn draw(ui: &mut Ui, s: &mut AppState) {
    shortcuts(ui, s);
    egui::Panel::top("top").show(ui, |ui| top_bar(ui, s));
    egui::Panel::left("tree")
        .resizable(true)
        .default_size(260.0)
        .show(ui, |ui| sidebar(ui, s));
    // min_size: nếu không, panel co theo nội dung khung hình đầu (lúc chưa có response) và giữ luôn.
    egui::Panel::bottom("response")
        .resizable(true)
        .min_size(280.0)
        .default_size(380.0)
        .show(ui, |ui| response_panel(ui, s));
    egui::CentralPanel::default_margins().show(ui, |ui| editor(ui, s));
    dialogs(ui.ctx(), s);
}

fn shortcuts(ui: &Ui, s: &mut AppState) {
    let (save, send) = ui.input(|i| {
        (
            i.modifiers.command && i.key_pressed(Key::S),
            i.modifiers.command && i.key_pressed(Key::Enter),
        )
    });
    if save {
        s.save();
    }
    if send {
        s.send();
    }
}

fn top_bar(ui: &mut Ui, s: &mut AppState) {
    ui.horizontal(|ui| {
        // Nút trước, tên sau: đường dẫn dài không được đẩy nút ra ngoài cửa sổ.
        if ui.button("Lưu").on_hover_text("Ctrl+S").clicked() {
            s.save();
        }
        if ui.button("Mở…").clicked() {
            s.dialog = Some(Dialog::OpenCollection {
                path: s.collection_path.display().to_string(),
            });
        }
        if ui.button("Import cURL").clicked() {
            s.dialog = Some(Dialog::ImportCurl {
                text: String::new(),
            });
        }
        ui.separator();
        ui.strong(&s.collection.name);
        let file = s
            .collection_path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.weak(file)
            .on_hover_text(s.collection_path.display().to_string());
        if s.dirty {
            ui.colored_label(Color32::from_rgb(230, 160, 40), "● chưa lưu");
        }
        if let Some(st) = &s.status {
            ui.separator();
            let color = if st.is_error {
                Color32::from_rgb(220, 80, 80)
            } else {
                ui.visuals().weak_text_color()
            };
            ui.colored_label(color, &st.text);
        }
    });
}

// --- Cây collection --------------------------------------------------------------

enum TreeAction {
    Select(ItemId),
    NewFolder(Option<ItemId>),
    NewRequest(Option<ItemId>),
    Rename(ItemId, String),
    Delete(ItemId, String),
    Shift(ItemId, isize),
    MoveInto(ItemId, Option<ItemId>),
}

fn sidebar(ui: &mut Ui, s: &mut AppState) {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        if ui.button("+ Thư mục").clicked() {
            actions.push(TreeAction::NewFolder(None));
        }
        if ui.button("+ Request").clicked() {
            actions.push(TreeAction::NewRequest(None));
        }
    });
    ui.separator();
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if s.collection.items.is_empty() {
                ui.weak("Chưa có request nào.");
            }
            tree(ui, s, &s.collection.items, &mut actions);
        });

    for a in actions {
        match a {
            TreeAction::Select(id) => s.select(id),
            TreeAction::NewFolder(parent) => {
                s.dialog = Some(Dialog::NewFolder {
                    parent,
                    name: String::new(),
                })
            }
            TreeAction::NewRequest(parent) => {
                s.dialog = Some(Dialog::NewRequest {
                    parent,
                    name: String::new(),
                })
            }
            TreeAction::Rename(id, name) => s.dialog = Some(Dialog::Rename { id, name }),
            TreeAction::Delete(id, label) => s.dialog = Some(Dialog::ConfirmDelete { id, label }),
            TreeAction::Shift(id, d) => s.shift(id, d),
            TreeAction::MoveInto(id, folder) => s.move_into(id, folder),
        }
    }
}

fn tree(ui: &mut Ui, s: &AppState, items: &[Item], actions: &mut Vec<TreeAction>) {
    for item in items {
        match item {
            Item::Folder(f) => {
                let resp = egui::CollapsingHeader::new(&f.name)
                    .id_salt(("folder", f.id))
                    .show(ui, |ui| {
                        if f.items.is_empty() {
                            ui.weak("(trống)");
                        }
                        tree(ui, s, &f.items, actions);
                    });
                resp.header_response
                    .context_menu(|ui| item_menu(ui, s, f.id, &f.name, true, actions));
            }
            Item::Request(r) => {
                let selected = s.selected == Some(r.id);
                let resp = ui
                    .horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{:<6}", r.spec.method.to_uppercase()))
                                .monospace()
                                .small()
                                .color(method_color(&r.spec.method)),
                        );
                        ui.selectable_label(selected, &r.name)
                    })
                    .inner;
                if resp.clicked() {
                    actions.push(TreeAction::Select(r.id));
                }
                resp.context_menu(|ui| item_menu(ui, s, r.id, &r.name, false, actions));
            }
        }
    }
}

fn item_menu(
    ui: &mut Ui,
    s: &AppState,
    id: ItemId,
    name: &str,
    is_folder: bool,
    actions: &mut Vec<TreeAction>,
) {
    if is_folder {
        if ui.button("Request mới trong đây").clicked() {
            actions.push(TreeAction::NewRequest(Some(id)));
            ui.close();
        }
        if ui.button("Thư mục con mới").clicked() {
            actions.push(TreeAction::NewFolder(Some(id)));
            ui.close();
        }
        ui.separator();
    }
    if ui.button("Đổi tên").clicked() {
        actions.push(TreeAction::Rename(id, name.to_string()));
        ui.close();
    }
    if ui.button("Lên").clicked() {
        actions.push(TreeAction::Shift(id, -1));
        ui.close();
    }
    if ui.button("Xuống").clicked() {
        actions.push(TreeAction::Shift(id, 1));
        ui.close();
    }
    ui.menu_button("Chuyển vào…", |ui| {
        for (target, label) in s.move_targets(id) {
            if ui.button(label).clicked() {
                actions.push(TreeAction::MoveInto(id, target));
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button("Xoá").clicked() {
        actions.push(TreeAction::Delete(id, name.to_string()));
        ui.close();
    }
}

fn method_color(method: &str) -> Color32 {
    match method.to_ascii_uppercase().as_str() {
        "GET" => Color32::from_rgb(90, 170, 90),
        "POST" => Color32::from_rgb(220, 160, 60),
        "PUT" | "PATCH" => Color32::from_rgb(90, 140, 220),
        "DELETE" => Color32::from_rgb(220, 80, 80),
        _ => Color32::GRAY,
    }
}

// --- Editor ---------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum EditorTab {
    #[default]
    Headers,
    Body,
}

const URL_ID: &str = "url-input";

fn editor(ui: &mut Ui, s: &mut AppState) {
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.heading(&s.editor.name);
        if s.selected.is_none() {
            ui.weak("(nháp, chưa lưu vào collection)");
            if ui.button("Lưu vào collection").clicked() {
                s.dialog = Some(Dialog::NewRequest {
                    parent: None,
                    name: String::new(),
                });
            }
        }
    });

    // Dán lệnh curl vào ô URL: chặn sự kiện dán trước khi ô text nhận nó.
    let url_id = Id::unique(URL_ID);
    if ui.memory(|m| m.has_focus(url_id)) {
        let pasted = ui.input_mut(|i| {
            let mut found = None;
            i.events.retain(|e| match e {
                Event::Paste(t) if found.is_none() && AppState::looks_like_curl(t) => {
                    found = Some(t.clone());
                    false
                }
                _ => true,
            });
            found
        });
        if let Some(text) = pasted {
            s.import_curl(&text);
        }
    }

    ui.horizontal(|ui| {
        ComboBox::from_id_salt("method")
            .selected_text(s.editor.method.clone())
            .width(90.0)
            .show_ui(ui, |ui| {
                for m in METHODS {
                    if ui
                        .selectable_value(&mut s.editor.method, m.to_string(), m)
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        let sending = s.is_sending();
        let send_label = if sending { "Đang gửi…" } else { "Gửi" };
        let right_width = 190.0;
        let url = ui.add(
            TextEdit::singleline(&mut s.editor.url)
                .id(url_id)
                .hint_text("https://… hoặc dán lệnh curl")
                .desired_width((ui.available_width() - right_width).max(120.0)),
        );
        if url.changed() {
            changed = true;
            if AppState::looks_like_curl(&s.editor.url) {
                let text = s.editor.url.clone();
                s.import_curl(&text);
            }
        }
        if ui
            .add_enabled(!sending, egui::Button::new(send_label))
            .on_hover_text("Ctrl+Enter")
            .clicked()
        {
            s.send();
        }
        if ui.button("Copy as cURL").clicked() {
            ui.ctx().copy_text(s.copy_as_curl());
            s.info("Đã chép lệnh curl vào clipboard");
        }
    });

    if !s.curl_warnings.is_empty() {
        for w in &s.curl_warnings {
            ui.colored_label(Color32::from_rgb(230, 160, 40), format!("⚠ {w}"));
        }
    }

    let tab_id = Id::unique("editor-tab");
    let mut tab: EditorTab = ui.data(|d| d.get_temp(tab_id)).unwrap_or_default();
    ui.horizontal(|ui| {
        let n = s.editor.headers.len();
        ui.selectable_value(&mut tab, EditorTab::Headers, format!("Headers ({n})"));
        ui.selectable_value(&mut tab, EditorTab::Body, "Body");
    });
    ui.data_mut(|d| d.insert_temp(tab_id, tab));
    ui.separator();

    match tab {
        EditorTab::Headers => changed |= headers_editor(ui, &mut s.editor.headers),
        EditorTab::Body => {
            ScrollArea::vertical()
                .id_salt("body-scroll")
                .show(ui, |ui| {
                    let resp = ui.add(
                        TextEdit::multiline(&mut s.editor.body)
                            .code_editor()
                            .desired_rows(10)
                            .desired_width(f32::INFINITY),
                    );
                    changed |= resp.changed();
                });
        }
    }

    if changed {
        s.commit_editor();
    }
}

fn headers_editor(ui: &mut Ui, rows: &mut Vec<HeaderRow>) -> bool {
    let mut changed = false;
    let mut remove = None;
    ScrollArea::vertical()
        .id_salt("headers-scroll")
        .show(ui, |ui| {
            egui::Grid::new("headers")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    for (i, row) in rows.iter_mut().enumerate() {
                        changed |= ui.checkbox(&mut row.enabled, "").changed();
                        changed |= ui
                            .add(
                                TextEdit::singleline(&mut row.name)
                                    .hint_text("Tên")
                                    .desired_width(180.0),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                TextEdit::singleline(&mut row.value)
                                    .hint_text("Giá trị")
                                    .desired_width(f32::INFINITY),
                            )
                            .changed();
                        if ui.small_button("x").on_hover_text("Xoá header").clicked() {
                            remove = Some(i);
                        }
                        ui.end_row();
                    }
                });
            if ui.button("+ Header").clicked() {
                rows.push(HeaderRow {
                    enabled: true,
                    ..Default::default()
                });
                changed = true;
            }
        });
    if let Some(i) = remove {
        rows.remove(i);
        changed = true;
    }
    changed
}

// --- Response --------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ResponseTab {
    #[default]
    Body,
    Headers,
}

fn response_panel(ui: &mut Ui, s: &mut AppState) {
    match &s.response {
        ResponseState::None => {
            ui.weak("Chưa có response. Bấm Gửi (Ctrl+Enter).");
        }
        ResponseState::Waiting => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Đang gửi…");
            });
        }
        ResponseState::Failed(e) => {
            ui.colored_label(Color32::from_rgb(220, 80, 80), format!("Lỗi: {e}"));
        }
        ResponseState::Done(v) => {
            let mut copy = None;
            ui.horizontal(|ui| {
                let color = match v.status {
                    200..=299 => Color32::from_rgb(90, 170, 90),
                    300..=399 => Color32::from_rgb(90, 140, 220),
                    _ => Color32::from_rgb(220, 80, 80),
                };
                ui.colored_label(color, RichText::new(v.status.to_string()).strong());
                ui.label(format!("{} ms", v.elapsed_ms));
                ui.label(human_size(v.size_bytes));
                if v.truncated {
                    ui.colored_label(
                        Color32::from_rgb(230, 160, 40),
                        "body quá lớn, chỉ hiển thị phần đầu",
                    );
                }
                if ui.button("Copy body").clicked() {
                    copy = Some(v.body.clone());
                }
            });

            let tab_id = Id::unique("response-tab");
            let mut tab: ResponseTab = ui.data(|d| d.get_temp(tab_id)).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.selectable_value(&mut tab, ResponseTab::Body, "Body");
                ui.selectable_value(
                    &mut tab,
                    ResponseTab::Headers,
                    format!("Headers ({})", v.headers.len()),
                );
            });
            ui.data_mut(|d| d.insert_temp(tab_id, tab));

            ScrollArea::both()
                .id_salt("response-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| match tab {
                    ResponseTab::Body => {
                        let mut text: &str = &v.body;
                        ui.add(
                            TextEdit::multiline(&mut text)
                                .code_editor()
                                .desired_width(f32::INFINITY),
                        );
                    }
                    ResponseTab::Headers => {
                        egui::Grid::new("resp-headers")
                            .num_columns(2)
                            .striped(true)
                            .show(ui, |ui| {
                                for h in &v.headers {
                                    ui.monospace(&h.name);
                                    ui.monospace(&h.value);
                                    ui.end_row();
                                }
                            });
                    }
                });

            if let Some(text) = copy {
                ui.ctx().copy_text(text);
                s.info("Đã chép body");
            }
        }
    }
}

fn human_size(n: usize) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    }
}

// --- Hộp thoại ------------------------------------------------------------------

fn dialogs(ctx: &egui::Context, s: &mut AppState) {
    let Some(mut dialog) = s.dialog.take() else {
        return;
    };
    let title = match &dialog {
        Dialog::NewFolder { .. } => "Thư mục mới",
        Dialog::NewRequest { .. } => "Request mới",
        Dialog::Rename { .. } => "Đổi tên",
        Dialog::ImportCurl { .. } => "Import cURL",
        Dialog::OpenCollection { .. } => "Mở collection",
        Dialog::ConfirmDelete { .. } => "Xoá",
    };

    let mut keep = true;
    let mut ok = false;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, [0.0, 80.0])
        .show(ctx, |ui| {
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            match &mut dialog {
                Dialog::NewFolder { name, .. }
                | Dialog::NewRequest { name, .. }
                | Dialog::Rename { name, .. } => {
                    let r = ui.add(TextEdit::singleline(name).hint_text("Tên"));
                    if !r.has_focus() && name.is_empty() {
                        r.request_focus();
                    }
                    ok |= enter && !name.trim().is_empty();
                }
                Dialog::OpenCollection { path } => {
                    ui.label(
                        "Đường dẫn file collection (.json). File chưa có sẽ được tạo khi Lưu.",
                    );
                    let r = ui.add(TextEdit::singleline(path).desired_width(480.0));
                    ok |= enter && r.lost_focus() && !path.trim().is_empty();
                }
                Dialog::ImportCurl { text } => {
                    ui.label("Dán lệnh curl (bash hoặc cmd của Chrome):");
                    ui.add(
                        TextEdit::multiline(text)
                            .code_editor()
                            .desired_rows(8)
                            .desired_width(520.0),
                    );
                }
                Dialog::ConfirmDelete { label, .. } => {
                    ui.label(format!("Xoá \"{label}\"? Xoá thư mục sẽ xoá cả bên trong."));
                }
            }
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    ok = true;
                }
                if ui.button("Huỷ").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    keep = false;
                }
            });
        });

    if !keep {
        return;
    }
    // Bấm OK: thực hiện; hộp thoại còn mở (Some) nếu dữ liệu chưa hợp lệ.
    s.dialog = if ok { confirm(s, dialog) } else { Some(dialog) };
}

fn confirm(s: &mut AppState, dialog: Dialog) -> Option<Dialog> {
    match dialog {
        Dialog::NewFolder { parent, name } if !name.trim().is_empty() => {
            s.new_folder(parent, name.trim().to_string());
        }
        Dialog::NewRequest { parent, name } if !name.trim().is_empty() => {
            if s.selected.is_none() && !s.editor.url.is_empty() {
                s.save_draft_as(parent, name.trim().to_string());
            } else {
                s.new_request(parent, name.trim().to_string());
            }
        }
        Dialog::Rename { id, name } if !name.trim().is_empty() => {
            s.rename(id, name.trim().to_string());
        }
        Dialog::ImportCurl { text } => {
            if !s.import_curl(&text) {
                return Some(Dialog::ImportCurl { text });
            }
        }
        Dialog::OpenCollection { path } if !path.trim().is_empty() => {
            let p = Path::new(path.trim());
            if s.switch_collection(p) {
                config::remember(p);
            }
        }
        Dialog::ConfirmDelete { id, .. } => s.delete(id),
        // Tên/đường dẫn trống: giữ hộp thoại mở.
        other => return Some(other),
    }
    None
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use eframe::egui::{FontFamily, FontId, RawInput, Rect, pos2, vec2};
    use rest_tool_core::{Collection, Header, RequestSpec, ResponseData};

    use super::*;

    fn frame(ctx: &egui::Context, s: &mut AppState, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| draw(ui, s))
            .drop_without_applying_deltas();
    }

    fn sample() -> AppState {
        let mut c = Collection::new("Mẫu");
        let f = c.add_folder(None, "Người dùng").unwrap();
        c.add_request(Some(f), "Danh sách", RequestSpec::get("http://h/u"))
            .unwrap();
        c.add_folder(Some(f), "Trống").unwrap();
        c.add_request(None, "Ping", RequestSpec::get("http://h/p"))
            .unwrap();
        AppState::new(PathBuf::from("x.json"), c)
    }

    #[test]
    fn every_screen_state_renders_without_panic() {
        let ctx = egui::Context::default();
        let mut s = sample();
        frame(&ctx, &mut s, vec![]);

        let id = s
            .collection
            .find_by_path(&["Người dùng", "Danh sách"])
            .unwrap();
        s.select(id);
        s.editor.headers.push(HeaderRow {
            enabled: true,
            name: "Accept".into(),
            value: "*/*".into(),
        });
        s.curl_warnings.push("cảnh báo thử".into());
        frame(&ctx, &mut s, vec![]);

        s.send();
        frame(&ctx, &mut s, vec![]);
        let (job, _) = s.outbox.remove(0);
        s.receive(
            job,
            Ok(ResponseData {
                status: 201,
                headers: vec![Header::new("content-type", "application/json")],
                body: "{\"tên\":\"Hà Nội\"}".into(),
                size_bytes: 20,
                elapsed_ms: 5,
            }),
        );
        frame(&ctx, &mut s, vec![]);

        for d in [
            Dialog::NewFolder {
                parent: None,
                name: String::new(),
            },
            Dialog::NewRequest {
                parent: None,
                name: "x".into(),
            },
            Dialog::Rename {
                id,
                name: "y".into(),
            },
            Dialog::ImportCurl {
                text: "curl http://h".into(),
            },
            Dialog::OpenCollection {
                path: "a.json".into(),
            },
            Dialog::ConfirmDelete {
                id,
                label: "z".into(),
            },
        ] {
            s.dialog = Some(d.clone());
            frame(&ctx, &mut s, vec![]);
            assert_eq!(s.dialog, Some(d), "hộp thoại phải còn mở khi chưa bấm gì");
        }

        s.dialog = None;
        s.response = ResponseState::Failed("hết giờ".into());
        frame(&ctx, &mut s, vec![]);
    }

    #[test]
    fn pasting_curl_into_focused_url_field_imports_it() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        frame(&ctx, &mut s, vec![]);
        ctx.memory_mut(|m| m.request_focus(Id::unique(URL_ID)));
        frame(&ctx, &mut s, vec![]);
        frame(
            &ctx,
            &mut s,
            vec![Event::Paste(
                "curl -X POST 'http://h/new' \\\n  -H 'Content-Type: application/json' \\\n  --data-raw '{\"a\":1}'"
                    .into(),
            )],
        );
        assert_eq!(s.editor.method, "POST");
        assert_eq!(s.editor.url, "http://h/new");
        assert_eq!(s.editor.body, "{\"a\":1}");
        assert_eq!(s.collection.request(id).unwrap().spec.url, "http://h/new");
    }

    fn missing_glyphs(ctx: &egui::Context, family: FontFamily) -> String {
        let font = FontId::new(14.0, family);
        crate::fonts::VIETNAMESE_SAMPLE
            .chars()
            .filter(|c| !c.is_whitespace() && !ctx.fonts_mut(|f| f.has_glyph(&font, *c)))
            .collect()
    }

    /// Mỗi font ứng viên có trên máy phải đủ chữ tiếng Việt, nếu không thì danh sách sai.
    #[test]
    fn each_available_candidate_font_covers_vietnamese() {
        let mut found = 0;
        for path in crate::fonts::candidates() {
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            found += 1;
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::fonts::definitions_with(bytes));
            let mut s = sample();
            frame(&ctx, &mut s, vec![]);
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                let missing = missing_glyphs(&ctx, family.clone());
                assert!(
                    missing.is_empty(),
                    "{} ({family:?}) thiếu: {missing}",
                    path.display()
                );
            }
        }
        assert!(
            found > 0,
            "không tìm thấy font hệ thống nào trong danh sách"
        );
    }

    #[test]
    fn installed_fonts_cover_vietnamese() {
        let ctx = egui::Context::default();
        assert!(crate::fonts::install(&ctx).is_some());
        let mut s = sample();
        frame(&ctx, &mut s, vec![]);
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let missing = missing_glyphs(&ctx, family.clone());
            assert!(missing.is_empty(), "{family:?} thiếu: {missing}");
        }
    }

    /// Ghi lại vì sao cần font hệ thống: font mặc định của egui thiếu chữ có dấu.
    #[test]
    fn egui_default_font_lacks_vietnamese() {
        let ctx = egui::Context::default();
        let mut s = sample();
        frame(&ctx, &mut s, vec![]);
        assert!(!missing_glyphs(&ctx, FontFamily::Proportional).is_empty());
    }
}
