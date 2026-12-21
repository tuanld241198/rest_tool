//! Vẽ giao diện bằng egui. Mọi logic nằm trong `AppState`; file này chỉ vẽ và gọi hành động.

use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, ComboBox, Event, FontId, Frame, Id, Key, Margin, RichText, ScrollArea,
    Sense, TextEdit, Ui, vec2,
};
use rest_tool_core::exchange::Format;
use rest_tool_core::{
    BodyKind, Item, ItemId, ProxyMode, ProxySettings, SioArg, SioArgKind, SioListen, SocketIoSpec,
    Variable,
};

use crate::vars::VarHit;

use crate::config;
use crate::file_dialog;
use crate::state::{
    AppState, AuthMode, Dialog, Editor, EnvDraft, FormRow, HeaderRow, MAX_MATCHES, METHODS, Mark,
    PickTarget, ResponseState, ResponseView, Search, SioDir, SioFilter, SioOut,
};
use crate::theme::{self, Palette};
use crate::trim::{self, Trimmer};
use crate::worker::{Output, Worker};
use eframe::egui::text::{CCursor, LayoutJob, TextFormat};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

pub struct App {
    pub state: AppState,
    worker: Option<Worker>,
    /// Proxy worker đang dùng (để chỉ gửi khi đổi).
    worker_proxy: ProxySettings,
    autoquit: Option<Instant>,
    /// Hộp thoại chọn file đang mở (trên luồng riêng) và nơi nhận kết quả.
    pick: Option<(PickTarget, Receiver<Option<PathBuf>>)>,
    /// Trả RAM driver đồ hoạ cho hệ điều hành lúc khởi động và khi app xuống nền.
    trimmer: Trimmer,
}

impl App {
    pub fn new(state: AppState) -> Self {
        // Dùng cho đo RAM tự động: tự đóng sau N ms.
        let autoquit = std::env::var("RT_GUI_AUTOQUIT_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .map(|ms| Instant::now() + Duration::from_millis(ms));
        Self {
            worker_proxy: state.settings.proxy.clone(),
            state,
            worker: None,
            autoquit,
            pick: None,
            trimmer: Trimmer::new(Instant::now()),
        }
    }

    /// Mở hộp thoại chọn file cho yêu cầu đang chờ (nếu chưa có hộp thoại nào mở).
    fn open_pickers(&mut self, ctx: &egui::Context) {
        for target in self.state.pick_requests.drain(..) {
            if self.pick.is_some() {
                continue;
            }
            let filter = match target {
                PickTarget::Collection => file_dialog::Filter::Json,
                PickTarget::FormRow(_) | PickTarget::Import => file_dialog::Filter::Any,
            };
            let ctx = ctx.clone();
            let rx = file_dialog::pick_file(filter, move || ctx.request_repaint());
            self.pick = Some((target, rx));
        }
    }

    fn dispatch(&mut self, ctx: &egui::Context) {
        // Huỷ chỉ có nghĩa khi worker đã chạy (job đã được chuyển đi).
        for job in self.state.cancel.drain(..) {
            if let Some(w) = &self.worker {
                w.cancel(job);
            }
        }
        if self.state.outbox.is_empty() && self.state.sio_outbox.is_empty() {
            return;
        }
        let proxy = &self.state.settings.proxy;
        let worker = self.worker.get_or_insert_with(|| {
            let ctx = ctx.clone();
            Worker::spawn(proxy.clone(), move || ctx.request_repaint())
        });
        // Proxy đổi sau khi worker đã chạy: báo trước khi gửi request kế tiếp.
        if *proxy != self.worker_proxy {
            worker.set_proxy(proxy.clone());
        }
        self.worker_proxy = proxy.clone();
        for (id, spec) in self.state.outbox.drain(..) {
            worker.submit(id, spec);
        }
        for out in self.state.sio_outbox.drain(..) {
            match out {
                SioOut::Connect(id, spec) => worker.sio_connect(id, spec),
                SioOut::Command(id, cmd) => worker.sio_command(id, cmd),
            }
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(w) = &self.worker {
            while let Some(out) = w.try_recv() {
                match out {
                    Output::Http(id, result) => self.state.receive(id, result),
                    Output::Sio(id, event) => self.state.receive_sio(id, event),
                }
            }
        }
        if let Some((target, rx)) = &self.pick {
            let result = match rx.try_recv() {
                Ok(path) => Some(path),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(None), // luồng hộp thoại không chạy được
            };
            if let Some(path) = result {
                let target = *target;
                self.pick = None;
                self.state.apply_pick(target, path);
            }
        }
        let (focused, minimized) = ctx.input(|i| (i.viewport().focused, i.viewport().minimized));
        let (trim, wake) = self.trimmer.poll(Instant::now(), focused, minimized);
        if trim {
            trim::trim_working_set();
        }
        if let Some(after) = wake {
            ctx.request_repaint_after(after);
        }
        if let Some(deadline) = self.autoquit {
            let now = Instant::now();
            if now >= deadline {
                #[cfg(feature = "heap-stats")]
                crate::heapstat::dump();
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
        self.open_pickers(&ctx);
    }

    /// Màu nền xoá khung hình. Mặc định của eframe là xám gần đen, lộ ra thành vạch tối 1 px
    /// giữa các panel khi màn hình scale lẻ (150%). Dùng màu nền panel để không thấy khe.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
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
    let p = Palette::of(ui);
    let bar = Frame::new()
        .fill(p.bar_bg)
        .inner_margin(Margin::symmetric(12, 7));
    egui::Panel::top("top")
        .frame(bar)
        .show(ui, |ui| top_bar(ui, s));
    egui::Panel::bottom("status")
        .frame(
            Frame::new()
                .fill(p.bar_bg)
                .inner_margin(Margin::symmetric(12, 3)),
        )
        .show(ui, |ui| status_bar(ui, s));
    egui::Panel::left("tree")
        .resizable(true)
        .default_size(270.0)
        .frame(
            Frame::new()
                .fill(p.sidebar_bg)
                .inner_margin(Margin::same(10)),
        )
        .show(ui, |ui| sidebar(ui, s));
    // Thanh tab nằm trên cả editor lẫn response (bên phải cột trái). Luôn vẽ (task 026): chưa có tab
    // nào thì vẫn có nút + để tạo request mới.
    egui::Panel::top("tabs")
        .frame(
            Frame::new()
                .fill(p.sidebar_bg)
                .inner_margin(Margin::symmetric(8, 4)),
        )
        .show(ui, |ui| tab_bar(ui, s));
    // min_size: nếu không, panel co theo nội dung khung hình đầu (lúc chưa có response) và giữ luôn.
    egui::Panel::bottom("response")
        .resizable(true)
        .min_size(280.0)
        .default_size(380.0)
        .frame(
            Frame::new()
                .fill(ui.visuals().panel_fill)
                .inner_margin(Margin::symmetric(16, 10)),
        )
        .show(ui, |ui| response_panel(ui, s));
    egui::CentralPanel::default_margins()
        .frame(
            Frame::new()
                .fill(ui.visuals().panel_fill)
                .inner_margin(Margin::symmetric(16, 12)),
        )
        .show(ui, |ui| editor(ui, s));
    dialogs(ui.ctx(), s);
    crate::vars::popup(ui.ctx(), s);
}

fn shortcuts(ui: &Ui, s: &mut AppState) {
    let (save, send, find, esc) = ui.input(|i| {
        (
            i.modifiers.command && i.key_pressed(Key::S),
            i.modifiers.command && i.key_pressed(Key::Enter),
            i.modifiers.command && i.key_pressed(Key::F),
            i.key_pressed(Key::Escape),
        )
    });
    if save {
        s.save();
    }
    if send {
        s.send();
    }
    // Esc: huỷ request đang gửi. Hộp thoại/popup đang mở thì Esc là của chúng (đóng lại).
    if esc && s.is_sending() && s.dialog.is_none() && s.var_popup.is_none() {
        s.cancel_send();
    }
    // Ctrl+F: mở tìm kiếm trong response body (chuyển sang tab Body, đặt con trỏ vào ô tìm).
    if find && matches!(&s.response, ResponseState::Done(v) if v.image.is_none()) {
        s.search.open = true;
        s.search.scroll_pending = !s.search.matches.is_empty();
        ui.data_mut(|d| d.insert_temp(Id::unique(RESPONSE_TAB_ID), ResponseTab::Body));
        ui.memory_mut(|m| m.request_focus(Id::unique(SEARCH_ID)));
    }
}

/// Nhãn ô tick đi thẳng tới host nội bộ trong Cài đặt → Proxy.
const PROXY_DIRECT_LABEL: &str = "Tự đi thẳng tới host nội bộ";

/// Id của nút bánh răng (Cài đặt) trên thanh trên cùng.
pub const SETTINGS_BUTTON_ID: &str = "settings_gear";

/// Nút bánh răng tự vẽ bằng vài hình cơ bản: font mặc định của egui không có glyph ⚙,
/// và nhúng thêm font biểu tượng chỉ vì một nút thì tốn RAM/binary hơn.
fn gear_button(ui: &mut Ui) -> egui::Response {
    let p = Palette::of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::hover());
    let resp = ui.interact(rect, Id::unique(SETTINGS_BUTTON_ID), Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, 4.0, p.row_hover);
    }
    let color = if resp.hovered() { p.accent } else { p.text };
    let c = rect.center();
    // Răng là hình thang đặc (không dùng line_segment: vạch kẻ dành cho đường ngăn panel).
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let (d, n) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
        let pts = vec![
            c + d * 4.5 - n * 1.5,
            c + d * 8.0 - n * 1.2,
            c + d * 8.0 + n * 1.2,
            c + d * 4.5 + n * 1.5,
        ];
        painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
    }
    painter.circle_filled(c, 5.8, color);
    let hole = if resp.hovered() {
        p.row_hover
    } else {
        p.bar_bg
    };
    painter.circle_filled(c, 2.4, hole);
    resp
}

fn top_bar(ui: &mut Ui, s: &mut AppState) {
    let p = Palette::of(ui);
    ui.horizontal(|ui| {
        // Không lặp tên app (đã có trên thanh tiêu đề cửa sổ) hay tên collection (đầu cột trái);
        // "chưa lưu" thể hiện bằng màu nút Lưu. Thanh chỉ còn các nút, xếp bên phải
        // (bố cục phải sang trái, nên thứ tự trong code ngược với trên màn hình):
        //   [môi trường ▾] [Biến…]  │  [Mở…] [Lưu]  │  ⚙
        // Import/Export/cURL/giao diện nằm trong Cài đặt.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if gear_button(ui)
                .on_hover_text("Cài đặt: giao diện, import/export, proxy")
                .clicked()
            {
                s.dialog = Some(Dialog::Settings(s.settings.clone()));
            }
            ui.add_space(2.0);
            ui.separator();
            // Lưu nổi bật (màu nhấn) khi có thay đổi chưa lưu, bình thường thì như nút thường.
            let save = if s.dirty {
                egui::Button::new(RichText::new("Lưu").strong().color(p.accent_text)).fill(p.accent)
            } else {
                egui::Button::new("Lưu")
            };
            let hint = if s.dirty {
                "Có thay đổi chưa lưu (Ctrl+S)"
            } else {
                "Đã lưu (Ctrl+S)"
            };
            if ui
                .add(save.min_size(vec2(64.0, 0.0)))
                .on_hover_text(hint)
                .clicked()
            {
                s.save();
            }
            if ui
                .add(egui::Button::new("Mở…").min_size(vec2(64.0, 0.0)))
                .on_hover_text("Mở file collection khác")
                .clicked()
            {
                s.dialog = Some(Dialog::OpenCollection {
                    path: s.collection_path.display().to_string(),
                });
            }
            ui.separator();
            environment_picker(ui, s);
        });
    });
}

/// Việc người dùng chọn trong hộp thoại Cài đặt mà cần tới `AppState`/`Context`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsAction {
    /// Đổi giao diện (true = tối), áp dụng ngay.
    Theme(bool),
    Import,
    Export,
    ImportCurl,
}

/// Thực hiện việc chọn trong Cài đặt. Trả về hộp thoại thay cho Cài đặt (Import/Export/cURL),
/// hoặc None nếu Cài đặt vẫn mở.
fn settings_action(ctx: &egui::Context, s: &mut AppState, a: SettingsAction) -> Option<Dialog> {
    match a {
        SettingsAction::Theme(dark) => {
            s.dark_mode = dark;
            theme::apply(ctx, dark);
            config::save_dark_mode(dark);
            None
        }
        SettingsAction::Import => Some(Dialog::ImportCollection {
            path: String::new(),
            format: None,
        }),
        SettingsAction::Export => Some(Dialog::ExportCollection {
            path: s.export_path(Format::Xml),
            format: Format::Xml,
        }),
        SettingsAction::ImportCurl => Some(Dialog::ImportCurl {
            text: String::new(),
        }),
    }
}

/// Chọn môi trường đang dùng + nút mở hộp thoại sửa biến (bố cục phải sang trái).
fn environment_picker(ui: &mut Ui, s: &mut AppState) {
    if ui
        .button("Biến…")
        .on_hover_text("Sửa môi trường và biến {{tên}}")
        .clicked()
    {
        s.dialog = Some(Dialog::Environments(EnvDraft::of(&s.collection)));
    }
    let current = s
        .collection
        .active_environment()
        .map_or("Không có môi trường", |e| e.name.as_str())
        .to_string();
    let mut choice: Option<Option<String>> = None;
    ComboBox::from_id_salt("environment")
        .selected_text(current)
        .width(150.0)
        .show_ui(ui, |ui| {
            let active = s.collection.active_env.as_deref();
            if ui
                .selectable_label(active.is_none(), "Không có môi trường")
                .clicked()
            {
                choice = Some(None);
            }
            for e in &s.collection.environments {
                if ui
                    .selectable_label(active == Some(e.name.as_str()), &e.name)
                    .clicked()
                {
                    choice = Some(Some(e.name.clone()));
                }
            }
        });
    if let Some(name) = choice {
        s.use_environment(name.as_deref());
    }
}

/// Nội dung hộp thoại Môi trường: danh sách môi trường, tên, "đang dùng", bảng biến.
fn environments_dialog(ui: &mut Ui, d: &mut EnvDraft) {
    ui.label(
        RichText::new("Dùng trong request dạng {{tên}}: URL, header, body, form, token.").small(),
    );
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for i in 0..d.envs.len() {
            let mut label = d.envs[i].name.clone();
            if d.active == Some(i) {
                label.push_str(" ✓");
            }
            if ui.selectable_label(d.current == i, label).clicked() {
                d.current = i;
            }
        }
        let r = ui.add(
            TextEdit::singleline(&mut d.new_name)
                .hint_text("Môi trường mới")
                .desired_width(140.0),
        );
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if ui.button("+ Thêm").clicked() || enter {
            d.add();
        }
    });
    ui.separator();
    if d.envs.is_empty() {
        ui.weak("Chưa có môi trường. Nhập tên (ví dụ Dev) rồi bấm + Thêm.");
        return;
    }
    let i = d.current.min(d.envs.len() - 1);
    d.current = i;
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.label("Tên:");
        ui.add(TextEdit::singleline(&mut d.envs[i].name).desired_width(180.0));
        let mut is_active = d.active == Some(i);
        if ui.checkbox(&mut is_active, "Đang dùng").changed() {
            d.active = is_active.then_some(i);
        }
        remove = ui.button("Xoá môi trường").clicked();
    });
    if remove {
        d.remove_current();
        return;
    }
    ui.add_space(4.0);
    let vars = &mut d.envs[i].variables;
    let mut remove_var = None;
    ScrollArea::vertical()
        .id_salt("env-vars")
        .max_height(320.0)
        .show(ui, |ui| {
            for (j, v) in vars.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut v.enabled, "");
                    ui.add(
                        TextEdit::singleline(&mut v.name)
                            .hint_text("Tên biến")
                            .desired_width(180.0),
                    );
                    ui.add(
                        TextEdit::singleline(&mut v.value)
                            .hint_text("Giá trị")
                            .desired_width(320.0),
                    );
                    if ui.small_button("x").on_hover_text("Xoá biến").clicked() {
                        remove_var = Some(j);
                    }
                });
            }
            if ui.button("+ Biến").clicked() {
                vars.push(Variable::new("", ""));
            }
        });
    if let Some(j) = remove_var {
        vars.remove(j);
    }
}

fn status_bar(ui: &mut Ui, s: &AppState) {
    let p = Palette::of(ui);
    ui.horizontal(|ui| {
        match &s.status {
            Some(st) => {
                let c = if st.is_error { p.error } else { p.weak };
                ui.label(RichText::new(&st.text).color(c).small());
            }
            None => {
                ui.label(RichText::new("Sẵn sàng").color(p.weak).small());
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "{} request · Ctrl+Enter gửi · Ctrl+S lưu",
                    s.collection.request_count()
                ))
                .color(p.weak)
                .small(),
            );
        });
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
    let p = Palette::of(ui);
    let mut actions = Vec::new();
    // Tên collection (rê chuột: đường dẫn file). Thay cho dải tên trên thanh trên cùng.
    ui.add(
        egui::Label::new(
            RichText::new(s.collection.name.to_uppercase())
                .small()
                .strong()
                .color(p.weak),
        )
        .selectable(false)
        .truncate(),
    )
    .on_hover_text(s.collection_path.display().to_string());
    ui.horizontal(|ui| {
        if ui.button("+ Request").clicked() {
            actions.push(TreeAction::NewRequest(None));
        }
        if ui.button("+ Thư mục").clicked() {
            actions.push(TreeAction::NewFolder(None));
        }
    });
    ui.add_space(4.0);
    // Tìm request theo URL: có chữ thì thay cây bằng danh sách phẳng các request khớp.
    ui.horizontal(|ui| {
        let clear = !s.request_filter.is_empty();
        let w = ui.available_width() - if clear { 28.0 } else { 0.0 };
        ui.add(
            TextEdit::singleline(&mut s.request_filter)
                .id(Id::unique(REQUEST_FILTER_ID))
                .hint_text("Tìm theo URL…")
                .desired_width(w),
        );
        if clear
            && ui
                .add(egui::Button::new("×").frame(false))
                .on_hover_text("Xoá ô tìm")
                .clicked()
        {
            s.request_filter.clear();
        }
    });
    ui.add_space(4.0);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if !s.request_filter.trim().is_empty() {
                search_results(ui, s, &mut actions);
                return;
            }
            if s.collection.items.is_empty() {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(
                        "Chưa có request nào.\nBấm \"+ Request\" hoặc dán lệnh curl vào ô URL.",
                    )
                    .color(p.weak),
                );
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

/// Id ô tìm request theo URL ở cột trái.
pub const REQUEST_FILTER_ID: &str = "request-filter";

/// Các request có URL khớp ô tìm: tên (badge method) và URL bên dưới, bấm để mở.
fn search_results(ui: &mut Ui, s: &AppState, actions: &mut Vec<TreeAction>) {
    let p = Palette::of(ui);
    let found = s.find_requests(&s.request_filter);
    if found.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("Không có request nào có URL khớp.").color(p.weak));
        return;
    }
    for r in found {
        let selected = s.selected == Some(r.id);
        let resp = request_row(ui, &r.spec.method, &r.name, selected, s.mark(r.id));
        if resp.clicked() {
            actions.push(TreeAction::Select(r.id));
        }
        resp.context_menu(|ui| item_menu(ui, s, r.id, &r.name, false, actions));
        ui.horizontal(|ui| {
            ui.add_space(52.0);
            ui.add(
                egui::Label::new(RichText::new(&r.spec.url).small().monospace().color(p.weak))
                    .truncate(),
            );
        });
    }
}

/// Việc người dùng chọn trên thanh tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TabAction {
    Select(ItemId),
    Close(ItemId),
    /// Đóng mọi tab trừ tab này (None = đóng tất cả).
    CloseOthers(Option<ItemId>),
    /// Nút +: tạo request mới và mở nó.
    New,
}

/// Id nút mũi tên (danh sách tab, đóng tất cả) ở cuối thanh tab.
pub const TAB_MENU_ID: &str = "tab-menu";
/// Id nút + (thêm request mới) cạnh thanh tab.
pub const TAB_ADD_ID: &str = "tab-add";

/// Nút + tự vẽ (hai nét), cùng cỡ với nút mũi tên.
fn tab_add_button(ui: &mut Ui) -> egui::Response {
    let p = Palette::of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
    let resp = ui.interact(rect, Id::unique(TAB_ADD_ID), Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, 4.0, p.row_hover);
    }
    let c = rect.center();
    let color = if resp.hovered() { p.accent } else { p.text };
    painter.rect_filled(egui::Rect::from_center_size(c, vec2(11.0, 1.6)), 0.0, color);
    painter.rect_filled(egui::Rect::from_center_size(c, vec2(1.6, 11.0)), 0.0, color);
    resp
}

/// Thanh ngang các request đang mở: bấm để chuyển, × (hoặc chuột giữa) để đóng, chuột phải để đóng
/// tab khác/tất cả. Không có thanh trượt: tab nhiều quá thì cuộn bằng con lăn, hoặc mở nút mũi tên
/// ở cuối thanh để thấy mọi tab; tab đang xem luôn được cuộn vào tầm nhìn.
fn tab_bar(ui: &mut Ui, s: &mut AppState) {
    let mut action = None;
    // Tab vừa đổi (bấm trong cây, kết quả tìm, menu): cuộn tới nó.
    let last_id = Id::unique("tab-bar-last-selected");
    let last: Option<ItemId> = ui.data(|d| d.get_temp(last_id)).flatten();
    let reveal = last != s.selected;
    ui.data_mut(|d| d.insert_temp(last_id, s.selected));

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let arrow = tab_menu_button(ui).on_hover_text("Các tab đang mở");
        egui::Popup::menu(&arrow).show(|ui| {
            for &id in &s.tabs {
                let Some(r) = s.collection.request(id) else {
                    continue;
                };
                let text = format!("{}  {}", short_method(&r.spec.method), r.name);
                if ui
                    .selectable_label(s.selected == Some(id), text)
                    .on_hover_text(&r.spec.url)
                    .clicked()
                {
                    action = Some(TabAction::Select(id));
                    ui.close();
                }
            }
            ui.separator();
            if s.selected.is_some() && s.tabs.len() > 1 && ui.button("Đóng tab khác").clicked() {
                action = Some(TabAction::CloseOthers(s.selected));
                ui.close();
            }
            if ui.button("Đóng tất cả tab").clicked() {
                action = Some(TabAction::CloseOthers(None));
                ui.close();
            }
        });
        if tab_add_button(ui)
            .on_hover_text("Thêm request mới (ở gốc collection)")
            .clicked()
        {
            action = Some(TabAction::New);
        }
        ui.add_space(4.0);
        ScrollArea::horizontal()
            .id_salt("tab-bar")
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for &id in &s.tabs {
                        let Some(r) = s.collection.request(id) else {
                            continue;
                        };
                        let selected = s.selected == Some(id);
                        let (resp, shut) = tab_chip(ui, r, selected, s.mark(id));
                        if selected && reveal {
                            resp.scroll_to_me(None);
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Đóng").clicked() {
                                action = Some(TabAction::Close(id));
                                ui.close();
                            }
                            if s.tabs.len() > 1 && ui.button("Đóng tab khác").clicked() {
                                action = Some(TabAction::CloseOthers(Some(id)));
                                ui.close();
                            }
                            if ui.button("Đóng tất cả tab").clicked() {
                                action = Some(TabAction::CloseOthers(None));
                                ui.close();
                            }
                        });
                        if shut {
                            action = Some(TabAction::Close(id));
                        } else if resp.clicked() {
                            action = Some(TabAction::Select(id));
                        }
                    }
                });
            });
    });
    match action {
        Some(TabAction::Select(id)) => s.select(id),
        Some(TabAction::Close(id)) => s.close_tab(id),
        Some(TabAction::New) => {
            s.new_tab_request();
            // Focus ô URL ở khung hình sau: khung này nhả chuột (ô URL sẽ coi là bấm ra ngoài).
            ui.data_mut(|d| d.insert_temp(Id::unique(FOCUS_URL_ID), true));
            ui.ctx().request_repaint();
        }
        Some(TabAction::CloseOthers(keep)) => {
            if let Some(id) = keep {
                s.select(id);
            }
            s.close_other_tabs(keep);
        }
        None => {}
    }
}

/// Nút mũi tên xuống tự vẽ (tam giác đặc), không phụ thuộc font có glyph ▾ hay không.
fn tab_menu_button(ui: &mut Ui) -> egui::Response {
    let p = Palette::of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
    let resp = ui.interact(rect, Id::unique(TAB_MENU_ID), Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, 4.0, p.row_hover);
    }
    let c = rect.center();
    let color = if resp.hovered() { p.accent } else { p.text };
    painter.add(egui::Shape::convex_polygon(
        vec![
            c + vec2(-5.0, -2.5),
            c + vec2(5.0, -2.5),
            c + vec2(0.0, 3.5),
        ],
        color,
        egui::Stroke::NONE,
    ));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Id nút đóng của tab `id` (để test bấm được).
pub fn tab_close_id(id: ItemId) -> Id {
    Id::unique("tab-close").with(id)
}

/// Một tab: badge method, tên (cắt bớt nếu dài), dấu đang chạy/có kết quả, nút ×.
/// Trả về (response của tab, bấm đóng).
fn tab_chip(
    ui: &mut Ui,
    r: &rest_tool_core::SavedRequest,
    selected: bool,
    mark: Mark,
) -> (egui::Response, bool) {
    let p = Palette::of(ui);
    let short = short_method(&r.spec.method);
    let name_color = if selected { p.accent } else { p.text };
    let mut job = LayoutJob::single_section(
        r.name.clone(),
        TextFormat::simple(FontId::proportional(13.0), name_color),
    );
    job.wrap.max_width = 160.0;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let name = ui.painter().layout_job(job);
    let badge_w = 34.0;
    let mark_w = if mark == Mark::None { 0.0 } else { 12.0 };
    let close_w = 18.0;
    let width = 8.0 + badge_w + name.size().x + 6.0 + mark_w + close_w + 4.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let close_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 4.0 - close_w / 2.0, rect.center().y),
        vec2(close_w, close_w),
    );
    let close_resp = ui
        .interact(close_rect, tab_close_id(r.id), Sense::click())
        .on_hover_text("Đóng tab");
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let bg = if selected {
            p.row_selected
        } else if resp.hovered() {
            p.row_hover
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, 6.0, bg);
        painter.text(
            rect.left_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            short,
            FontId::monospace(10.5),
            p.method(&r.spec.method),
        );
        let name_pos = rect.left_center() + vec2(8.0 + badge_w, -name.size().y / 2.0);
        painter.galley(name_pos, name, name_color);
        let mark_x = close_rect.left() - 6.0;
        match mark {
            Mark::None => {}
            Mark::Running => {
                painter.text(
                    egui::pos2(mark_x, rect.center().y),
                    Align2::RIGHT_CENTER,
                    "…",
                    FontId::proportional(13.0),
                    p.weak,
                );
            }
            Mark::Ready => {
                painter.circle_filled(egui::pos2(mark_x - 3.0, rect.center().y), 3.5, p.accent);
            }
        }
        if close_resp.hovered() {
            painter.rect_filled(close_rect, 4.0, p.row_hover);
        }
        painter.text(
            close_rect.center(),
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(14.0),
            if close_resp.hovered() { p.text } else { p.weak },
        );
    }
    let resp = resp
        .on_hover_text(&r.spec.url)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let shut = close_resp.clicked() || resp.middle_clicked();
    (resp, shut)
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
                let resp = request_row(ui, &r.spec.method, &r.name, selected, s.mark(r.id));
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

/// Method viết tắt cho badge (tối đa 4 ký tự để cột tên thẳng hàng).
fn short_method(method: &str) -> String {
    let upper = method.to_ascii_uppercase();
    match upper.as_str() {
        "DELETE" => "DEL".into(),
        "OPTIONS" => "OPT".into(),
        rest_tool_core::SOCKET_IO => "SIO".into(),
        _ => upper,
    }
}

/// Một hàng request trong cây: badge method + tên, cả hàng bấm được, nền khi rê chuột/được chọn.
/// Bên phải: "…" khi request đang gửi, chấm màu khi đã có kết quả chưa xem (vẽ tĩnh, không
/// làm app vẽ lại liên tục như spinner).
fn request_row(
    ui: &mut Ui,
    method: &str,
    name: &str,
    selected: bool,
    mark: Mark,
) -> egui::Response {
    let p = Palette::of(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let bg = if selected {
            p.row_selected
        } else if resp.hovered() {
            p.row_hover
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, 6.0, bg);
        painter.text(
            rect.left_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            short_method(method),
            FontId::monospace(10.5),
            p.method(method),
        );
        painter.text(
            rect.left_center() + vec2(52.0, 0.0),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(13.5),
            if selected { p.accent } else { p.text },
        );
        let right = rect.right_center() - vec2(10.0, 0.0);
        match mark {
            Mark::None => {}
            Mark::Running => {
                painter.text(
                    right,
                    Align2::RIGHT_CENTER,
                    "…",
                    FontId::proportional(13.5),
                    p.weak,
                );
            }
            Mark::Ready => {
                painter.circle_filled(right - vec2(3.0, 0.0), 3.5, p.accent);
            }
        }
    }
    let tip = match mark {
        Mark::None => None,
        Mark::Running => Some("Đang gửi"),
        Mark::Ready => Some("Đã có kết quả, chưa xem"),
    };
    let resp = match tip {
        Some(t) => resp.on_hover_text(t),
        None => resp,
    };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// --- Editor ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum EditorTab {
    /// Query của URL, tách thành dòng tên/giá trị.
    Params,
    Auth,
    #[default]
    Headers,
    Body,
    /// Socket.IO: tab Message.
    SocketIo,
    SioSettings,
    SioEvents,
}

const URL_ID: &str = "url-input";
/// Cờ tạm: focus ô URL ở khung hình kế tiếp (sau khi bấm nút +).
const FOCUS_URL_ID: &str = "focus-url-next";
const SIO_TAB_ID: &str = "editor-tab-sio";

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
    // Vừa bấm + trên thanh tab: focus ô URL khi chuột đã nhả xong.
    let focus_flag = Id::unique(FOCUS_URL_ID);
    if ui.data(|d| d.get_temp::<bool>(focus_flag).is_some()) {
        if ui.input(|i| i.pointer.any_released() || i.pointer.any_down()) {
            ui.ctx().request_repaint();
        } else {
            ui.data_mut(|d| d.remove::<bool>(focus_flag));
            ui.memory_mut(|m| m.request_focus(url_id));
        }
    }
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

    let p = Palette::of(ui);
    let mut url_hit = None;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let method_color = p.method(&s.editor.method);
        ComboBox::from_id_salt("method")
            .selected_text(
                RichText::new(s.editor.method.clone())
                    .strong()
                    .color(method_color),
            )
            .width(96.0)
            .height(300.0)
            .show_ui(ui, |ui| {
                for m in METHODS {
                    let text = RichText::new(m).strong().color(p.method(m));
                    if ui
                        .selectable_value(&mut s.editor.method, m.to_string(), text)
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        let sio = s.editor.is_socketio();
        let sending = s.is_sending();
        let send_label = if sio {
            if s.sio.conn.is_some() {
                "Ngắt"
            } else {
                "Kết nối"
            }
        } else if sending {
            "Huỷ"
        } else {
            "Gửi"
        };
        let right_width = if sio { 110.0 } else { 230.0 };
        let has_vars = s.editor.url.contains("{{");
        let field = crate::vars::Field {
            id: Some(url_id),
            margin: Some(Margin::symmetric(10, 7)),
            ..crate::vars::Field::line(
                "https://api.example.com/…  hoặc {{base_url}}/…  hoặc dán lệnh curl",
                (ui.available_width() - right_width).max(120.0),
            )
        };
        let url = crate::vars::show(
            ui,
            &mut s.editor.url,
            field,
            s.collection.variables(),
            &mut url_hit,
        );
        // Rê chuột vào URL có {{biến}} (không giữ Ctrl): xem URL sau khi thay.
        let ctrl = ui.input(|i| i.modifiers.command);
        let url = if has_vars && !ctrl {
            let (col, raw) = (&s.collection, &s.editor.url);
            url.on_hover_ui(|ui| {
                let mut missing = Vec::new();
                let resolved = rest_tool_core::env::substitute(raw, col.variables(), &mut missing);
                ui.label(resolved.as_ref());
                if !missing.is_empty() {
                    ui.label(format!("Thiếu biến: {}", missing.join(", ")));
                }
            })
        } else {
            url
        };
        if url.changed() {
            changed = true;
            if AppState::looks_like_curl(&s.editor.url) {
                let text = s.editor.url.clone();
                s.import_curl(&text);
            }
        }
        let send = egui::Button::new(RichText::new(send_label).strong().color(p.accent_text))
            .fill(p.accent)
            .min_size(vec2(88.0, 32.0));
        if sio {
            let hint = if s.sio.connected {
                "Ctrl+Enter: emit event đang soạn"
            } else {
                "Ctrl+Enter: kết nối"
            };
            if ui.add(send).on_hover_text(hint).clicked() {
                if s.sio.conn.is_some() {
                    s.sio_disconnect();
                } else {
                    s.sio_connect();
                }
            }
            return;
        }
        let hint = if sending {
            "Huỷ request đang gửi (Esc)"
        } else {
            "Ctrl+Enter"
        };
        if ui.add(send).on_hover_text(hint).clicked() {
            if sending {
                s.cancel_send();
            } else {
                s.send();
            }
        }
        if ui
            .add(egui::Button::new("Copy as cURL").min_size(vec2(0.0, 32.0)))
            .clicked()
        {
            ui.ctx().copy_text(s.copy_as_curl());
            s.info("Đã chép lệnh curl vào clipboard");
        }
    });

    if !s.curl_warnings.is_empty() {
        ui.add_space(2.0);
        for w in &s.curl_warnings {
            ui.label(
                RichText::new(format!("Cảnh báo: {w}"))
                    .color(p.warn)
                    .small(),
            );
        }
    }
    ui.add_space(6.0);

    // Socket.IO nhớ tab riêng, thứ tự như Postman: Message, Headers, Auth, Settings, Events.
    let sio = s.editor.is_socketio();
    let tab_id = Id::unique(if sio { SIO_TAB_ID } else { "editor-tab" });
    let mut tab: EditorTab = ui.data(|d| d.get_temp(tab_id)).unwrap_or(if sio {
        EditorTab::SocketIo
    } else {
        EditorTab::Headers
    });
    let auth_label = match s.editor.auth {
        AuthMode::None => "Auth".to_string(),
        AuthMode::Bearer => "Auth (Bearer)".to_string(),
    };
    let n = s.editor.headers.len();
    let params_label = match crate::query::count(&s.editor.url) + s.editor.off_params.len() {
        0 => "Params".to_string(),
        q => format!("Params ({q})"),
    };
    ui.horizontal(|ui| {
        if sio {
            let args = s.editor.sio.args.len();
            let msg = if args > 0 {
                format!("Message ({args})")
            } else {
                "Message".into()
            };
            ui.selectable_value(&mut tab, EditorTab::SocketIo, msg);
            ui.selectable_value(&mut tab, EditorTab::Params, params_label);
            ui.selectable_value(&mut tab, EditorTab::Headers, format!("Headers ({n})"));
            ui.selectable_value(&mut tab, EditorTab::Auth, auth_label);
            ui.selectable_value(&mut tab, EditorTab::SioSettings, "Settings");
            let ev = s.editor.sio.listen.len();
            let ev = if ev > 0 {
                format!("Events ({ev})")
            } else {
                "Events".into()
            };
            ui.selectable_value(&mut tab, EditorTab::SioEvents, ev);
        } else {
            ui.selectable_value(&mut tab, EditorTab::Params, params_label);
            ui.selectable_value(&mut tab, EditorTab::Auth, auth_label);
            ui.selectable_value(&mut tab, EditorTab::Headers, format!("Headers ({n})"));
            ui.selectable_value(
                &mut tab,
                EditorTab::Body,
                format!("Body ({})", body_kind_label(s.editor.body_kind)),
            );
        }
    });
    ui.data_mut(|d| d.insert_temp(tab_id, tab));
    ui.separator();

    let mut pick = None;
    let mut emit_now = false;
    let mut vc = VarCtx {
        vars: s.collection.variables(),
        hit: url_hit,
    };
    match tab {
        EditorTab::Params => {
            let e = &mut s.editor;
            changed |= params_editor(ui, &mut e.url, &mut e.off_params, &mut vc);
        }
        EditorTab::Auth => changed |= auth_editor(ui, &mut s.editor, &p, &mut vc),
        EditorTab::Headers => {
            auto_headers_view(ui, &s.editor, &p);
            changed |= headers_editor(ui, &mut s.editor.headers, &mut vc);
        }
        EditorTab::Body => {
            let can_pick = s.picking.is_none() && file_dialog::available();
            changed |= body_editor(ui, &mut s.editor, &p, can_pick, &mut pick, &mut vc);
        }
        EditorTab::SocketIo => {
            let (c, emit) = sio_message_tab(ui, &mut s.editor.sio, s.sio.connected, &p, &mut vc);
            changed |= c;
            emit_now = emit;
        }
        EditorTab::SioSettings => changed |= sio_settings_tab(ui, &mut s.editor, &p, &mut vc),
        EditorTab::SioEvents => changed |= sio_events_tab(ui, &mut s.editor.sio, &p, &mut vc),
    }
    let hit = vc.hit;

    if changed {
        s.commit_editor();
    }
    // Đã lưu thay đổi đang sửa ở trên, giờ mới mở hộp thoại chọn file cho dòng được bấm.
    if let Some(i) = pick {
        s.request_pick(PickTarget::FormRow(i));
    }
    if emit_now {
        s.sio_emit();
    }
    crate::vars::open_popup(s, hit);
}

/// Tab Message (như Postman): tên event, Ack, nút Send; các Arg (Text/JSON) để gửi kèm.
/// Trả về (đã sửa, bấm Send).
fn sio_message_tab(
    ui: &mut Ui,
    io: &mut SocketIoSpec,
    connected: bool,
    p: &Palette,
    vc: &mut VarCtx,
) -> (bool, bool) {
    let mut changed = false;
    let mut send = false;
    // Hàng Event + Ack + Send đặt trên cùng để luôn thấy dù khung soạn thấp.
    ui.horizontal(|ui| {
        ui.label("Event");
        changed |= single(ui, vc, &mut io.event, "message", 220.0).changed();
        changed |= ui
            .checkbox(&mut io.ack, "Ack")
            .on_hover_text("Chờ server trả lời qua callback (ack)")
            .changed();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let can = connected && !io.event.trim().is_empty();
            let btn = egui::Button::new(RichText::new("Send").strong().color(p.accent_text))
                .fill(p.accent)
                .min_size(vec2(72.0, 28.0));
            if ui
                .add_enabled(can, btn)
                .on_hover_text("Ctrl+Enter")
                .on_disabled_hover_text(if connected {
                    "Nhập tên event"
                } else {
                    "Kết nối trước"
                })
                .clicked()
            {
                send = true;
            }
        });
    });
    ui.add_space(4.0);
    let sel_id = Id::unique("sio-arg");
    let mut sel: usize = ui.data(|d| d.get_temp(sel_id)).unwrap_or(0);
    if sel >= io.args.len() {
        sel = io.args.len().saturating_sub(1);
    }

    // Hàng Arg 1, Arg 2... và nút thêm; bên phải: kiểu của Arg đang chọn, định dạng, xoá.
    ui.horizontal(|ui| {
        for i in 0..io.args.len() {
            ui.selectable_value(&mut sel, i, format!("Arg {}", i + 1));
        }
        if ui
            .button("+ Arg")
            .on_hover_text("Thêm tham số cho event")
            .clicked()
        {
            io.args.push(SioArg::default());
            sel = io.args.len() - 1;
            changed = true;
        }
        if let Some(arg) = io.args.get_mut(sel) {
            let mut remove = false;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Xoá Arg").clicked() {
                    remove = true;
                }
                if arg.kind == SioArgKind::Json
                    && ui
                        .add_enabled(
                            crate::json::is_valid(&arg.value),
                            egui::Button::new("Định dạng"),
                        )
                        .clicked()
                    && let Some(pretty) = crate::json::pretty(&arg.value)
                {
                    arg.value = pretty;
                    changed = true;
                }
                ComboBox::from_id_salt("sio-arg-kind")
                    .selected_text(sio_kind_label(arg.kind))
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        for k in [SioArgKind::Text, SioArgKind::Json] {
                            changed |= ui
                                .selectable_value(&mut arg.kind, k, sio_kind_label(k))
                                .changed();
                        }
                    });
            });
            if remove {
                io.args.remove(sel);
                sel = sel.saturating_sub(1);
                changed = true;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(sel_id, sel));

    let editor_h = (ui.available_height() - 20.0).max(60.0);
    match io.args.get_mut(sel) {
        Some(arg) => {
            let json = arg.kind == SioArgKind::Json;
            let hint = if json {
                r#"{"text": "xin chào"}"#
            } else {
                "Nội dung gửi như chuỗi"
            };
            let field = crate::vars::Field {
                id: Some(Id::unique("sio-arg-value")),
                rows: 6,
                mono: true,
                ..crate::vars::Field::line(hint, f32::INFINITY)
            };
            ScrollArea::vertical()
                .id_salt("sio-arg-scroll")
                .max_height(editor_h)
                .show(ui, |ui| {
                    changed |= crate::vars::show(ui, &mut arg.value, field, vc.vars, &mut vc.hit)
                        .changed();
                });
            if json
                && !arg.value.trim().is_empty()
                && !arg.value.contains("{{")
                && !crate::json::is_valid(&arg.value)
            {
                ui.label(RichText::new("JSON chưa hợp lệ").color(p.warn).small());
            }
        }
        None => {
            ui.add_space(6.0);
            ui.label(
                RichText::new("Event không có tham số. Bấm \"+ Arg\" để thêm (Text hoặc JSON).")
                    .color(p.weak),
            );
            ui.add_space(6.0);
        }
    }

    (changed, send)
}

fn sio_kind_label(k: SioArgKind) -> &'static str {
    match k {
        SioArgKind::Text => "Text",
        SioArgKind::Json => "JSON",
    }
}

/// Tab Settings: phiên bản client, path, namespace, thời gian chờ, auth payload.
fn sio_settings_tab(ui: &mut Ui, e: &mut Editor, p: &Palette, vc: &mut VarCtx) -> bool {
    let mut changed = false;
    egui::Grid::new("sio-settings")
        .num_columns(2)
        .spacing(vec2(12.0, 8.0))
        .show(ui, |ui| {
            ui.label("Client version");
            ui.label(RichText::new("v4 (Engine.IO 4, WebSocket)").color(p.weak));
            ui.end_row();
            ui.label("Handshake path");
            changed |= single(ui, vc, &mut e.sio.path, "/socket.io", 240.0).changed();
            ui.end_row();
            ui.label("Namespace");
            changed |= single(
                ui,
                vc,
                &mut e.sio.namespace,
                "/  (hoặc path của URL)",
                240.0,
            )
            .changed();
            ui.end_row();
            ui.label("Handshake timeout");
            ui.horizontal(|ui| {
                let mut ms = e.timeout_ms.unwrap_or(10_000);
                if ui
                    .add(
                        egui::DragValue::new(&mut ms)
                            .range(500..=600_000)
                            .speed(100),
                    )
                    .changed()
                {
                    e.timeout_ms = Some(ms);
                    changed = true;
                }
                ui.label(RichText::new("ms").color(p.weak));
            });
            ui.end_row();
        });
    ui.add_space(6.0);
    ui.label("Auth payload (JSON object, gửi khi vào namespace)");
    let auth = crate::vars::Field {
        id: Some(Id::unique("sio-auth")),
        rows: 3,
        mono: true,
        ..crate::vars::Field::line(r#"{"token": "{{token}}"}"#, f32::INFINITY)
    };
    changed |= crate::vars::show(ui, &mut e.sio.auth, auth, vc.vars, &mut vc.hit).changed();
    if !e.sio.auth.trim().is_empty()
        && !e.sio.auth.contains("{{")
        && !matches!(
            serde_json::from_str::<serde_json::Value>(&e.sio.auth),
            Ok(serde_json::Value::Object(_))
        )
    {
        ui.label(
            RichText::new("Auth phải là JSON object")
                .color(p.warn)
                .small(),
        );
    }
    changed
}

/// Tab Events: danh sách event lắng nghe. Rỗng = hiện mọi event server gửi.
fn sio_events_tab(ui: &mut Ui, io: &mut SocketIoSpec, p: &Palette, vc: &mut VarCtx) -> bool {
    let mut changed = false;
    let any_on = io
        .listen
        .iter()
        .any(|l| l.enabled && !l.name.trim().is_empty());
    ui.label(
        RichText::new(if any_on {
            "Chỉ hiện event có trong danh sách (đang bật). Event khác bị ẩn và chỉ đếm."
        } else {
            "Đang hiện mọi event server gửi. Thêm tên event để chỉ lắng nghe những event đó."
        })
        .color(p.weak)
        .small(),
    );
    ui.add_space(4.0);
    let mut remove = None;
    for (i, l) in io.listen.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            changed |= ui.checkbox(&mut l.enabled, "").changed();
            changed |= single(ui, vc, &mut l.name, "tên event", 260.0).changed();
            if ui.button("Xoá").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        io.listen.remove(i);
        changed = true;
    }
    if ui.button("+ Thêm event").clicked() {
        io.listen.push(SioListen::new(""));
        changed = true;
    }
    changed
}

/// Biến của môi trường đang dùng (mượn) + biến đang được Ctrl + rê chuột trong khung hình này.
struct VarCtx<'a> {
    vars: &'a [Variable],
    hit: Option<VarHit>,
}

/// Ô nhập một dòng có tô biến.
fn single(
    ui: &mut Ui,
    vc: &mut VarCtx,
    text: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    crate::vars::show(
        ui,
        text,
        crate::vars::Field::line(hint, width),
        vc.vars,
        &mut vc.hit,
    )
}

fn body_kind_label(kind: BodyKind) -> &'static str {
    match kind {
        BodyKind::None => "Không có",
        BodyKind::Text => "Text",
        BodyKind::Json => "JSON",
        BodyKind::Xml => "XML",
        BodyKind::Form => "Form URL-encoded",
        BodyKind::Multipart => "Multipart",
    }
}

/// Tab Auth: chọn kiểu xác thực; trước mắt có Bearer token (JWT).
fn auth_editor(ui: &mut Ui, e: &mut Editor, p: &Palette, vc: &mut VarCtx) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Kiểu");
        let text = match e.auth {
            AuthMode::None => "Không có",
            AuthMode::Bearer => "Bearer Token (JWT)",
        };
        ComboBox::from_id_salt("auth-kind")
            .selected_text(text)
            .width(200.0)
            .show_ui(ui, |ui| {
                changed |= ui
                    .selectable_value(&mut e.auth, AuthMode::None, "Không có")
                    .changed();
                changed |= ui
                    .selectable_value(&mut e.auth, AuthMode::Bearer, "Bearer Token (JWT)")
                    .changed();
            });
    });
    ui.add_space(6.0);
    match e.auth {
        AuthMode::None => {
            ui.label(RichText::new("Request này không dùng xác thực.").color(p.weak));
        }
        AuthMode::Bearer => {
            ui.label("Token");
            let field = crate::vars::Field {
                id: Some(Id::unique(TOKEN_ID)),
                rows: 3,
                mono: true,
                ..crate::vars::Field::line(
                    "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9…  hoặc {{token}}",
                    f32::INFINITY,
                )
            };
            changed |= crate::vars::show(ui, &mut e.token, field, vc.vars, &mut vc.hit).changed();
            ui.label(
                RichText::new("Gửi dạng header: Authorization: Bearer <token>")
                    .color(p.weak)
                    .small(),
            );
            if e.auth_overridden_by_header() {
                ui.label(
                    RichText::new(
                        "Tab Headers đang có header Authorization tự đặt: header đó sẽ được dùng thay cho tab Auth.",
                    )
                    .color(p.warn)
                    .small(),
                );
            }
        }
    }
    changed
}

/// Header được thêm tự động khi gửi (Authorization từ tab Auth, Content-Type theo kiểu body).
fn auto_headers_view(ui: &mut Ui, e: &Editor, p: &Palette) {
    let auto = e.auto_headers();
    if auto.is_empty() {
        return;
    }
    Frame::new()
        .fill(p.bar_bg)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(
                RichText::new("Tự động thêm khi gửi (header tự đặt cùng tên sẽ thay thế):")
                    .color(p.weak)
                    .small(),
            );
            for h in &auto {
                let value = if h.name.eq_ignore_ascii_case("authorization") && h.value.len() > 24 {
                    format!("{}…", &h.value[..h.value.floor_char_boundary(24)])
                } else {
                    h.value.clone()
                };
                ui.label(
                    RichText::new(format!("{}: {value}", h.name))
                        .monospace()
                        .color(p.weak),
                );
            }
        });
    ui.add_space(4.0);
}

/// Tab Body: chọn kiểu dữ liệu, rồi sửa nội dung theo kiểu đó.
/// `can_pick`: bật nút "Chọn…" cho dòng file; dòng được bấm ghi vào `pick`.
fn body_editor(
    ui: &mut Ui,
    e: &mut Editor,
    p: &Palette,
    can_pick: bool,
    pick: &mut Option<usize>,
    vc: &mut VarCtx,
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for kind in BodyKind::ALL {
            if ui
                .selectable_value(&mut e.body_kind, kind, body_kind_label(kind))
                .changed()
            {
                changed = true;
                if kind == BodyKind::Json {
                    e.format_body_json();
                }
            }
        }
    });
    ui.add_space(4.0);
    match e.body_kind {
        BodyKind::None => {
            ui.label(RichText::new("Request này không gửi body.").color(p.weak));
        }
        BodyKind::Form | BodyKind::Multipart => {
            let multipart = e.body_kind == BodyKind::Multipart;
            changed |= form_editor(ui, &mut e.form, multipart, can_pick, pick, vc);
        }
        _ => changed |= raw_body_editor(ui, e, p, vc),
    }
    changed
}

fn raw_body_editor(ui: &mut Ui, e: &mut Editor, p: &Palette, vc: &mut VarCtx) -> bool {
    let mut changed = false;
    let json = e.body_kind == BodyKind::Json;
    let body_id = Id::unique(BODY_ID);
    if json {
        ui.horizontal(|ui| {
            // Có dòng comment `//`: không tự định dạng (sẽ mất comment); hợp lệ xét trên bản gửi đi.
            let commented = rest_tool_core::jsonc::has_comments(&e.body);
            let can_format = !commented && crate::json::is_valid(&e.body);
            if ui
                .add_enabled(can_format, egui::Button::new("Định dạng JSON"))
                .on_hover_text("Tự động khi dán JSON hoặc khi rời ô body")
                .on_disabled_hover_text("Không định dạng khi body có dòng comment //")
                .clicked()
                && e.format_body_json()
            {
                changed = true;
            }
            let valid = can_format
                || (commented && crate::json::is_valid(&rest_tool_core::jsonc::strip(&e.body)));
            if !valid && !e.body.trim().is_empty() {
                ui.label(RichText::new("JSON chưa hợp lệ").color(p.warn).small());
            } else if commented {
                ui.label(
                    RichText::new("Dòng // không được gửi (Ctrl+/ để bật/tắt)")
                        .color(p.weak)
                        .small(),
                );
            }
        });
        // Ctrl+/: comment / bỏ comment các dòng đang chọn (chặn trước khi ô text nhận phím).
        if ui.memory(|m| m.has_focus(body_id))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Slash))
        {
            toggle_body_comment(ui.ctx(), body_id, &mut e.body);
            changed = true;
        }
    }
    // Dán vào ô body: định dạng ngay sau khi ô text nhận nội dung dán.
    let pasting = ui.memory(|m| m.has_focus(body_id))
        && ui.input(|i| i.events.iter().any(|ev| matches!(ev, Event::Paste(_))));
    // Ô body chiếm hết chiều cao còn lại của khung (ít nhất 10 dòng), bấm vào chỗ trống phía dưới vẫn
    // đặt được con trỏ. Chỉ đổi kích thước khung, không thêm bộ đệm nào.
    ScrollArea::vertical()
        .id_salt("body-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let fill_h = ui.available_height();
            let vars = vc.vars;
            let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                let text = buf.as_str();
                let spans = crate::vars::spans(text, vars);
                ui.painter()
                    .layout_job(code_job(ui, text, wrap, json, &[], 0, &spans))
            };
            let nav = crate::suggest::before(ui, body_id);
            let focused_before = ui.memory(|m| m.has_focus(body_id));
            let out = TextEdit::multiline(&mut e.body)
                .id(body_id)
                .code_editor()
                .desired_rows(10)
                .desired_width(f32::INFINITY)
                .min_size(egui::vec2(0.0, fill_h))
                .layouter(&mut layouter)
                .show(ui);
            if let Some(h) = crate::vars::hit_test(ui, &out) {
                vc.hit = Some(h);
            }
            // Gợi ý biến khi gõ `{{` (task 028). Bấm chọn trong popup làm ô mất focus trong khung
            // hình này: đã chèn thì không coi là rời ô.
            let inserted =
                crate::suggest::after(ui, body_id, &out, &mut e.body, vars, nav, focused_before);
            let resp = out.response.response;
            changed |= resp.changed() || inserted;
            // Không định dạng khi đang gõ (con trỏ sẽ nhảy): chỉ khi dán hoặc rời ô.
            if json && !inserted && ((pasting && resp.changed()) || resp.lost_focus()) {
                changed |= e.format_body_json();
            }
        });
    changed
}

/// Bật/tắt comment `// ` cho các dòng chứa vùng chọn của ô text `id`, giữ vùng chọn trên các dòng đó.
fn toggle_body_comment(ctx: &egui::Context, id: Id, body: &mut String) {
    let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    let r = st.cursor.char_range().unwrap_or_default();
    let (text, a, b) =
        crate::json::toggle_line_comment(body, r.primary.index.0, r.secondary.index.0);
    *body = text;
    st.cursor.set_char_range(Some(egui::text::CCursorRange {
        primary: CCursor::new(a),
        secondary: CCursor::new(b),
        h_pos: None,
    }));
    st.store(ctx, id);
}

/// Bảng dòng form-urlencoded / multipart. Multipart: mỗi dòng chọn Text hoặc File (đường dẫn).
/// Dòng file (multipart) có nút "Chọn…" mở hộp thoại chọn file; chỉ số dòng được bấm ghi vào `pick`.
fn form_editor(
    ui: &mut Ui,
    rows: &mut Vec<FormRow>,
    multipart: bool,
    can_pick: bool,
    pick: &mut Option<usize>,
    vc: &mut VarCtx,
) -> bool {
    let mut changed = false;
    let mut remove = None;
    ScrollArea::vertical()
        .id_salt("form-scroll")
        .show(ui, |ui| {
            for (i, row) in rows.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut row.enabled, "").changed();
                    let name_w = (ui.available_width() * 0.28).clamp(120.0, 260.0);
                    changed |= single(ui, vc, &mut row.name, "Tên", name_w).changed();
                    if multipart {
                        let label = if row.file { "File" } else { "Text" };
                        if ui
                            .button(label)
                            .on_hover_text("Đổi giữa giá trị chữ và file")
                            .clicked()
                        {
                            row.file = !row.file;
                            changed = true;
                        }
                    } else if row.file {
                        // Form URL-encoded không gửi được file: dòng file bị bỏ qua.
                        ui.label("(file, bỏ qua)");
                    }
                    let hint = if row.file {
                        "Đường dẫn file, ví dụ C:\\anh.png"
                    } else {
                        "Giá trị"
                    };
                    let show_pick = multipart && row.file && file_dialog::available();
                    let reserve = if show_pick { 110.0 } else { 44.0 };
                    let value_w = (ui.available_width() - reserve).max(120.0);
                    changed |= single(ui, vc, &mut row.value, hint, value_w).changed();
                    if show_pick {
                        let r = ui
                            .add_enabled(can_pick, egui::Button::new("Chọn…"))
                            .on_hover_text("Mở hộp thoại chọn file");
                        #[cfg(test)]
                        ui.data_mut(|d| d.insert_temp(Id::unique(("pick-button", i)), r.rect));
                        if r.clicked() {
                            *pick = Some(i);
                        }
                    }
                    if ui.small_button("x").on_hover_text("Xoá dòng").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if ui.button("+ Dòng").clicked() {
                rows.push(FormRow {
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

/// Tab Params: các dòng tách từ query của URL; sửa dòng nào thì ghi lại vào URL ngay.
/// Param đang bật nằm trong URL (không lưu bản sao), param bỏ tích nằm ở `off`.
/// Chỉ tách khi tab này đang mở.
fn params_editor(
    ui: &mut Ui,
    url: &mut String,
    off: &mut Vec<crate::query::Off>,
    vc: &mut VarCtx,
) -> bool {
    let mut rows = crate::query::rows(url, off);
    let mut changed = false;
    let mut remove = None;
    ScrollArea::vertical()
        .id_salt("params-scroll")
        .show(ui, |ui| {
            if rows.is_empty() {
                ui.weak("URL chưa có query. Thêm dòng ở dưới hoặc gõ ?tên=giá_trị vào URL.");
            }
            for (i, row) in rows.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    changed |= ui
                        .checkbox(&mut row.enabled, "")
                        .on_hover_text("Bỏ tích: không gửi param này (bỏ khỏi URL)")
                        .changed();
                    let p = &mut row.param;
                    let name_w = (ui.available_width() * 0.32).clamp(140.0, 300.0);
                    changed |= single(ui, vc, &mut p.name, "Tên", name_w).changed();
                    let value_w = (ui.available_width() - 44.0).max(120.0);
                    changed |= single(ui, vc, &mut p.value, "Giá trị", value_w).changed();
                    if ui.small_button("x").on_hover_text("Xoá param").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if ui.button("+ Param").clicked() {
                rows.push(crate::query::Row {
                    enabled: true,
                    param: crate::query::Param {
                        eq: true,
                        ..Default::default()
                    },
                });
                changed = true;
            }
        });
    if let Some(i) = remove {
        rows.remove(i);
        changed = true;
    }
    if changed {
        crate::query::store(url, off, &rows);
    }
    changed
}

fn headers_editor(ui: &mut Ui, rows: &mut Vec<HeaderRow>, vc: &mut VarCtx) -> bool {
    let mut changed = false;
    let mut remove = None;
    ScrollArea::vertical()
        .id_salt("headers-scroll")
        .show(ui, |ui| {
            // Không dùng Grid: Grid co cột theo nội dung nên ô text bị hẹp còn vài chữ.
            for (i, row) in rows.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut row.enabled, "").changed();
                    let name_w = (ui.available_width() * 0.32).clamp(140.0, 300.0);
                    changed |= single(ui, vc, &mut row.name, "Tên", name_w).changed();
                    let value_w = (ui.available_width() - 44.0).max(120.0);
                    changed |= single(ui, vc, &mut row.value, "Giá trị", value_w).changed();
                    if ui.small_button("x").on_hover_text("Xoá header").clicked() {
                        remove = Some(i);
                    }
                });
            }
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
    let p = Palette::of(ui);
    if s.editor.is_socketio() {
        sio_log(ui, s, &p);
        return;
    }
    ui.label(RichText::new("RESPONSE").small().strong().color(p.weak));
    s.reveal_search_target();
    if !matches!(&s.response, ResponseState::Done(v) if v.image.is_some()) {
        // Không còn xem ảnh: bỏ texture ngay (RAM/GPU), không đợi ảnh kế tiếp.
        ui.data_mut(|d| d.remove::<ImageCache>(Id::unique(IMAGE_TEX_ID)));
    }
    // Xuống dòng body theo bề rộng khung (chỉ tính lại khi bề rộng đổi).
    if let ResponseState::Done(v) = &mut s.response {
        let g = BodyGeometry::of(ui, v);
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        ui.fonts_mut(|f| {
            v.rewrap(g.text_w, |c| {
                if c.is_ascii() {
                    g.char_w
                } else {
                    f.glyph_width(&font, c)
                }
            })
        });
    }
    match &s.response {
        ResponseState::None => {
            ui.add_space(8.0);
            ui.label(RichText::new("Chưa có response. Bấm Gửi (Ctrl+Enter).").color(p.weak));
        }
        ResponseState::Waiting => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Đang gửi…");
                if ui.button("Huỷ").on_hover_text("Esc").clicked() {
                    s.cancel_send();
                }
            });
        }
        ResponseState::Cancelled => {
            ui.add_space(8.0);
            ui.label(RichText::new("Đã huỷ request.").color(p.weak));
        }
        ResponseState::Failed(e) => {
            ui.label(RichText::new(format!("Lỗi: {e}")).color(p.error));
        }
        ResponseState::Done(v) => {
            let mut copy = None;
            ui.horizontal(|ui| {
                let (fg, bg) = p.status(v.status);
                Frame::new()
                    .fill(bg)
                    .corner_radius(6)
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{} {}", v.status, reason(v.status)))
                                .strong()
                                .color(fg),
                        );
                    });
                ui.label(RichText::new(format!("{} ms", v.elapsed_ms)).color(p.weak));
                ui.label(RichText::new(human_size(v.size_bytes)).color(p.weak));
                if v.truncated {
                    ui.label(
                        RichText::new("body quá lớn, chỉ hiển thị phần đầu")
                            .color(p.warn)
                            .small(),
                    );
                }
                if v.image.is_none() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Copy body").clicked() {
                            copy = Some(v.body.clone());
                        }
                    });
                }
            });

            let tab_id = Id::unique(RESPONSE_TAB_ID);
            let mut tab: ResponseTab = ui.data(|d| d.get_temp(tab_id)).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.selectable_value(&mut tab, ResponseTab::Body, "Body");
                ui.selectable_value(
                    &mut tab,
                    ResponseTab::Headers,
                    format!("Headers ({})", v.headers.len()),
                );
                if tab == ResponseTab::Body && !s.search.open && v.image.is_none() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Tìm (Ctrl+F)").clicked() {
                            s.search.open = true;
                            ui.memory_mut(|m| m.request_focus(Id::unique(SEARCH_ID)));
                        }
                    });
                }
            });
            ui.data_mut(|d| d.insert_temp(tab_id, tab));

            if tab == ResponseTab::Body && s.search.open && v.image.is_none() {
                s.search.refresh(&v.body, s.response_gen);
                search_bar(ui, &mut s.search, &p);
            }

            let mut out = BodyOut::default();
            match tab {
                ResponseTab::Body if v.image.is_some() => {
                    image_body(
                        ui,
                        v.image.as_deref().unwrap_or_default(),
                        s.response_gen,
                        &p,
                    );
                }
                ResponseTab::Body => {
                    // Chỉ cuộn dọc: dòng dài đã xuống dòng theo khung.
                    let area = ScrollArea::vertical()
                        .id_salt("response-scroll")
                        .auto_shrink([false, false]);
                    out = response_body(ui, area, v, &s.search, &p);
                }
                ResponseTab::Headers => {
                    let area = ScrollArea::both()
                        .id_salt("response-scroll")
                        .auto_shrink([false, false]);
                    area.show(ui, |ui| {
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
                    });
                }
            }

            if out.scrolled {
                s.search.scroll_pending = false;
            }
            if let Some(row) = out.toggle {
                s.toggle_fold(row);
            }
            if let Some(sel) = out.sel
                && let ResponseState::Done(v) = &mut s.response
            {
                v.sel = sel;
            }
            if out.copied {
                s.info("Đã chép phần bôi đen");
            }
            if let Some(text) = copy {
                ui.ctx().copy_text(text);
                s.info("Đã chép body");
            }
        }
    }
}

/// Id bộ nhớ tạm giữ texture ảnh của response đang xem (chỉ một texture sống mỗi lúc).
const IMAGE_TEX_ID: &str = "response-image";

/// Ảnh response đã giải mã cho lần nhận gen: texture + kích thước gốc, hoặc lỗi giải mã
/// (lưu cả lỗi để không giải mã lại mỗi khung hình).
#[derive(Clone)]
struct ImageCache {
    response_gen: u64,
    tex: Result<(egui::TextureHandle, u32, u32), String>,
}

/// Body là ảnh (task 030): giải mã một lần cho mỗi response, vừa bề rộng khung, không phóng to quá
/// kích thước thật; cuộn khi cao hơn khung.
fn image_body(ui: &mut Ui, bytes: &[u8], response_gen: u64, p: &Palette) {
    let id = Id::unique(IMAGE_TEX_ID);
    let cache = match ui.data(|d| d.get_temp::<ImageCache>(id)) {
        Some(c) if c.response_gen == response_gen => c,
        _ => {
            // Bỏ texture cũ trước khi giải mã ảnh mới để không có hai texture cùng lúc.
            ui.data_mut(|d| d.remove::<ImageCache>(id));
            let tex = crate::image_view::decode(bytes).map(|d| {
                let t =
                    ui.ctx()
                        .load_texture("response-image", d.image, egui::TextureOptions::LINEAR);
                (t, d.width, d.height)
            });
            let c = ImageCache { response_gen, tex };
            ui.data_mut(|d| d.insert_temp(id, c.clone()));
            c
        }
    };
    match &cache.tex {
        Ok((tex, w, h)) => {
            ui.label(RichText::new(format!("Ảnh {w}×{h}")).color(p.weak).small());
            ScrollArea::both()
                .id_salt("response-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let real = egui::vec2(*w as f32, *h as f32) / ui.ctx().pixels_per_point();
                    let scale = (ui.available_width() / real.x).min(1.0);
                    ui.add(egui::Image::new(tex).fit_to_exact_size(real * scale));
                });
        }
        Err(e) => {
            ui.label(RichText::new(format!("Không hiển thị được ảnh: {e}")).color(p.error));
        }
    }
}

/// Kích thước cột của body response: số dòng, nút thu gọn, phần chữ (để xuống dòng).
struct BodyGeometry {
    gutter_w: f32,
    fold_w: f32,
    char_w: f32,
    /// Bề rộng tối đa của chữ trong một dòng hiển thị.
    text_w: f32,
}

impl BodyGeometry {
    /// Khoảng cách giữa số dòng, nút thu gọn và chữ.
    const GAP: f32 = 2.0;

    fn of(ui: &Ui, v: &ResponseView) -> Self {
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
        let digits = v.line_count().max(1).ilog10() as usize + 1;
        let char_w = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
        let gutter_w = digits as f32 * char_w + 8.0;
        let fold_w = row_h * 0.8;
        // Chừa chỗ cho thanh cuộn dọc và chút lề để chữ không chạm mép.
        let used =
            gutter_w + fold_w + 2.0 * Self::GAP + ui.spacing().scroll.allocated_width() + 8.0;
        Self {
            gutter_w,
            fold_w,
            char_w,
            text_w: (ui.available_width() - used).max(char_w * 8.0),
        }
    }
}

/// Kết quả một lần vẽ body response.
#[derive(Default)]
struct BodyOut {
    /// Đã cuộn tới chỗ khớp tìm kiếm đang chọn.
    scrolled: bool,
    /// Dòng vừa bấm thu gọn/mở.
    toggle: Option<usize>,
    /// Vùng bôi đen mới (Some(None) = bỏ bôi đen).
    sel: Option<Option<(usize, usize)>>,
    /// Vừa chép phần bôi đen (Ctrl+C).
    copied: bool,
}

/// Id cờ "đang kéo chuột bôi đen body" (lưu trong bộ nhớ tạm của egui giữa các khung hình).
const BODY_DRAG_ID: &str = "body-select-drag";

/// Body response: chỉ dựng chữ cho các dòng đang thấy (`show_rows`). Dựng cả body trong một ô text
/// tốn ~200 byte mỗi ký tự (body 512 KB → hơn 100 MB heap). Dòng dài đã xuống dòng theo khung
/// (`ResponseView::rewrap`) nên chỉ cuộn dọc.
/// Bôi đen tự làm (không dùng chọn chữ của label): vùng chọn lưu theo byte trong `ResponseView`, nên
/// không mất khi cuộn chuột, kéo thanh trượt hay khi dòng neo đã ra khỏi màn hình; kéo chuột ra
/// ngoài khung thì tự cuộn. Nháy đúp chọn một từ/giá trị, Shift+bấm nối vùng chọn, Ctrl+C chép.
/// Bên trái mỗi dòng: số dòng (không nằm trong vùng chọn) và nút thu gọn khối JSON.
fn response_body(
    ui: &mut Ui,
    area: ScrollArea,
    v: &ResponseView,
    search: &Search,
    p: &Palette,
) -> BodyOut {
    let active = search.open && !search.matches.is_empty();
    let marks: &[(usize, usize)] = if active { &search.matches } else { &[] };
    // Chỗ khớp cần cuộn tới: dòng của nó, cuộn dọc sẵn cho dòng đó vào giữa khung.
    let target = (active && search.scroll_pending)
        .then(|| marks.get(search.current))
        .flatten()
        .map(|&(start, _)| (v.row_of(start), start));
    let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
    // Dòng code sát nhau như trình soạn thảo (theme để 7 px giữa các phần tử, quá thưa cho body).
    // `show_rows` tính bước cuộn theo khoảng cách của `ui` lúc gọi nên đặt trong `scope` bao quanh.
    let step = row_h + BODY_LINE_GAP;
    let area = match target {
        Some((row, _)) => {
            let half = ui.available_height() / 2.0;
            let k = v.visible_index(row);
            area.vertical_scroll_offset((k as f32 * step - half).max(0.0))
        }
        None => area,
    };
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let g = BodyGeometry::of(ui, v);
    let sel = v.selection();
    let sel_color = ui.visuals().selection.bg_fill;
    let mut out = BodyOut::default();
    let mut row_marks = Vec::new();
    // Các dòng đang vẽ: (khung chữ, galley, byte đầu, byte cuối) để đổi vị trí chuột ra byte.
    let mut hits: Vec<(egui::Rect, std::sync::Arc<egui::Galley>, usize, usize)> = Vec::new();
    let mut hovered = false;
    ui.scope(|ui| {
        tight_lines(ui, row_h);
        area.show_rows(ui, row_h, v.visible_len(), |ui, range| {
            for k in range {
                let i = v.visible_row(k);
                let (s, e) = v.row(i);
                // Chỗ khớp trong dòng, đổi về vị trí tương đối (cắt phần nằm ngoài dòng).
                row_marks.clear();
                let mut current = usize::MAX;
                let first = marks.partition_point(|m| m.1 <= s);
                for (k, &(ms, me)) in marks.iter().enumerate().skip(first) {
                    if ms >= e {
                        break;
                    }
                    if k == search.current {
                        current = row_marks.len();
                    }
                    row_marks.push((ms.max(s) - s, me.min(e) - s));
                }
                let line = &v.body[s..e];
                // Phần xuống dòng của một chuỗi dài: tô màu tiếp chuỗi (không tách từ đầu dòng).
                let json = v.is_json.then(|| v.starts_in_string(i));
                let mut job =
                    code_job_from(ui, line, f32::INFINITY, json, &row_marks, current, &[]);
                let folded = v.folded_end(i);
                if let Some(end) = folded {
                    // Khối đã thu gọn: "{ … }  (N dòng)".
                    let close = if line.trim_end().ends_with('[') {
                        "]"
                    } else {
                        "}"
                    };
                    let n = end - i - 1;
                    job.append(
                        &format!(" … {close}  ({n} dòng)"),
                        0.0,
                        TextFormat {
                            font_id: font.clone(),
                            color: p.weak,
                            ..Default::default()
                        },
                    );
                }
                let galley = ui.painter().layout_job(job);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = BodyGeometry::GAP;
                    let (num_rect, _) =
                        ui.allocate_exact_size(vec2(g.gutter_w, row_h), Sense::hover());
                    if let Some(n) = v.line_no(i) {
                        ui.painter().text(
                            num_rect.right_center() - vec2(4.0, 0.0),
                            Align2::RIGHT_CENTER,
                            n.to_string(),
                            font.clone(),
                            p.weak,
                        );
                    }
                    let (fold_rect, fold) =
                        ui.allocate_exact_size(vec2(g.fold_w, row_h), Sense::click());
                    if v.fold_opener(i).is_some() {
                        fold_arrow(ui, fold_rect, folded.is_some(), fold.hovered(), p);
                        let tip = if folded.is_some() {
                            "Mở khối"
                        } else {
                            "Thu gọn khối"
                        };
                        if fold.on_hover_text(tip).clicked() {
                            out.toggle = Some(i);
                        }
                    }
                    // Nền bôi đen vẽ trước chữ: giữ chỗ, điền sau khi biết vị trí chữ.
                    let bg = ui.painter().add(egui::Shape::Noop);
                    // Cả phần còn lại của dòng nhận chuột (bấm vào khoảng trống cuối dòng cũng được).
                    let w = ui.available_width().max(galley.size().x);
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(w, row_h), Sense::click_and_drag());
                    let text_pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
                    if let Some((a, b)) = sel
                        && a <= e
                        && b > s
                        && !(a == e && b > e && e > s)
                    {
                        let x = |at: usize| {
                            let ci = v.body[s..at.clamp(s, e)].chars().count();
                            galley.pos_from_cursor(CCursor::new(ci)).left()
                        };
                        let mut x1 = x(b);
                        if b > e {
                            // Vùng chọn chạy qua cuối dòng: tô thêm nửa ký tự cho thấy.
                            x1 += g.char_w * 0.5;
                        }
                        let r = egui::Rect::from_x_y_ranges(
                            text_pos.x + x(a)..=text_pos.x + x1,
                            rect.y_range(),
                        );
                        ui.painter()
                            .set(bg, egui::Shape::rect_filled(r, 0.0, sel_color));
                    }
                    ui.painter().galley(text_pos, galley.clone(), p.text);
                    if resp.hovered() {
                        hovered = true;
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                    }
                    if let Some((row, start)) = target
                        && row == i
                    {
                        let ci = v.body[s..start.max(s)].chars().count();
                        let r = galley
                            .pos_from_cursor(CCursor::new(ci))
                            .translate(text_pos.to_vec2())
                            .expand(24.0);
                        ui.scroll_to_rect(r, Some(egui::Align::Center));
                        out.scrolled = true;
                    }
                    hits.push((
                        egui::Rect::from_min_size(text_pos, vec2(w, row_h)),
                        galley,
                        s,
                        e,
                    ));
                });
            }
            select_in_body(ui, v, &hits, hovered, &mut out);
        });
    });
    copy_selection(ui, v, &mut out);
    out
}

/// Đổi vị trí chuột ra byte trong body, theo các dòng đang vẽ. Chuột ở trên/dưới mọi dòng thì lấy
/// đầu dòng đầu / cuối dòng cuối; bên trái chữ (cột số dòng) là đầu dòng.
fn body_offset_at(
    v: &ResponseView,
    hits: &[(egui::Rect, std::sync::Arc<egui::Galley>, usize, usize)],
    pos: egui::Pos2,
) -> Option<usize> {
    let first = hits.first()?;
    if pos.y < first.0.top() {
        return Some(first.2);
    }
    let (rect, galley, s, e) = hits
        .iter()
        .find(|h| pos.y < h.0.bottom() + BODY_LINE_GAP)
        .unwrap_or_else(|| hits.last().expect("hits không rỗng"));
    if pos.y > rect.bottom() + BODY_LINE_GAP {
        return Some(*e);
    }
    let ci = galley.cursor_from_pos(pos - rect.min).index;
    let line = &v.body[*s..*e];
    let byte = line
        .char_indices()
        .nth(ci.into())
        .map_or(line.len(), |(b, _)| b);
    Some(s + byte)
}

/// Xử lý chuột để bôi đen: nhấn đặt neo (Shift: giữ neo cũ), kéo kéo dài vùng chọn (kể cả khi đã
/// cuộn, hay chuột ra ngoài khung — khi đó tự cuộn theo), thả mà không kéo thì bỏ chọn, nháy đúp
/// chọn một từ. Gọi trong khung cuộn (để `scroll_with_delta` cuộn đúng khung).
fn select_in_body(
    ui: &mut Ui,
    v: &ResponseView,
    hits: &[(egui::Rect, std::sync::Arc<egui::Galley>, usize, usize)],
    hovered: bool,
    out: &mut BodyOut,
) {
    let drag_id = Id::unique(BODY_DRAG_ID);
    let mut dragging: bool = ui.data(|d| d.get_temp(drag_id)).unwrap_or(false);
    let (pos, pressed, down, double, shift) = ui.input(|i| {
        (
            i.pointer.interact_pos(),
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary),
            i.modifiers.shift,
        )
    });
    let Some(pos) = pos else { return };
    let at = |p| body_offset_at(v, hits, p);
    if pressed && hovered {
        if let Some(o) = at(pos) {
            let anchor = match v.sel {
                Some((a, _)) if shift => a,
                _ => o,
            };
            out.sel = Some(Some((anchor, o)));
            dragging = true;
            // Bỏ focus ô nhập (URL, tìm…) để Ctrl+C chép phần bôi đen.
            if let Some(f) = ui.memory(|m| m.focused()) {
                ui.memory_mut(|m| m.surrender_focus(f));
            }
        }
    } else if dragging && down {
        if let (Some((a, _)), Some(o)) = (v.sel, at(pos)) {
            out.sel = Some(Some((a, o)));
        }
        // Kéo ra ngoài khung: tự cuộn theo hướng chuột (nhanh hơn khi chuột càng xa).
        let clip = ui.clip_rect();
        let dy = if pos.y < clip.top() {
            (clip.top() - pos.y).min(60.0)
        } else if pos.y > clip.bottom() {
            -(pos.y - clip.bottom()).min(60.0)
        } else {
            0.0
        };
        if dy != 0.0 {
            ui.scroll_with_delta(vec2(0.0, dy));
            ui.ctx().request_repaint();
        }
    } else if dragging {
        dragging = false;
        if double && hovered {
            if let Some(o) = at(pos) {
                let (s, e) = crate::state::word_at(&v.body, o);
                out.sel = Some(Some((s, e)));
            }
        } else if v.selection().is_none() {
            out.sel = Some(None);
        }
    }
    ui.data_mut(|d| d.insert_temp(drag_id, dragging));
}

/// Ctrl+C khi không có ô nhập nào đang focus: chép phần bôi đen của body.
fn copy_selection(ui: &Ui, v: &ResponseView, out: &mut BodyOut) {
    let Some((s, e)) = v.selection() else { return };
    let wants = ui.input(|i| {
        i.events.iter().any(|ev| {
            matches!(ev, Event::Copy)
                || matches!(ev, Event::Key { key: Key::C, pressed: true, modifiers, .. } if modifiers.command)
        })
    });
    if wants && ui.memory(|m| m.focused().is_none()) {
        ui.ctx().copy_text(v.body[s..e].to_string());
        out.copied = true;
    }
}

/// Khoảng cách dọc giữa hai dòng của body response (px).
const BODY_LINE_GAP: f32 = 1.0;

/// Dòng body sát nhau như trình soạn thảo: theme để 7 px giữa các phần tử, và `horizontal` giữ
/// chiều cao tối thiểu = interact_size.y (28 px cho nút bấm) — mỗi dòng sẽ cao gần gấp đôi chữ.
fn tight_lines(ui: &mut Ui, row_h: f32) {
    ui.spacing_mut().item_spacing.y = BODY_LINE_GAP;
    ui.spacing_mut().interact_size.y = row_h;
}

/// Tam giác thu gọn:▸ khi đã thu gọn, ▾ khi đang mở (vẽ tay, không cần font có ký tự này).
fn fold_arrow(ui: &Ui, rect: egui::Rect, folded: bool, hovered: bool, p: &Palette) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.28;
    let pts = if folded {
        vec![
            c + vec2(-r * 0.6, -r),
            c + vec2(r * 0.9, 0.0),
            c + vec2(-r * 0.6, r),
        ]
    } else {
        vec![
            c + vec2(-r, -r * 0.6),
            c + vec2(r, -r * 0.6),
            c + vec2(0.0, r * 0.9),
        ]
    };
    let color = if hovered { p.text } else { p.weak };
    ui.painter()
        .add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
}

/// Khung Response của Socket.IO (như Postman): trạng thái, ô tìm, lọc Tất cả/Đã gửi/Đã nhận, xoá;
/// mỗi tin nhắn một dòng (mũi tên hướng, tên event, tóm tắt, giờ), bấm để xem từng Arg.
fn sio_log(ui: &mut Ui, s: &mut AppState, p: &Palette) {
    let mut clear = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("RESPONSE").small().strong().color(p.weak));
        let (text, fg) = if s.sio.connected {
            ("Connected", p.ok)
        } else if s.sio.conn.is_some() {
            ("Đang kết nối…", p.warn)
        } else {
            ("Disconnected", p.weak)
        };
        Frame::new()
            .stroke(egui::Stroke::new(1.0, fg))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(8, 1))
            .show(ui, |ui| {
                ui.label(RichText::new(format!("● {text}")).small().color(fg));
            });
        if s.sio.hidden > 0 {
            ui.label(
                RichText::new(format!("ẩn {} event ngoài tab Events", s.sio.hidden))
                    .small()
                    .color(p.weak),
            );
        }
        if s.sio.dropped > 0 {
            ui.label(
                RichText::new(format!("bỏ {} dòng cũ", s.sio.dropped))
                    .small()
                    .color(p.weak),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!s.sio.log.is_empty(), egui::Button::new("Xoá"))
                .on_hover_text("Xoá mọi tin nhắn")
                .clicked()
            {
                clear = true;
            }
            let label = |f: SioFilter| match f {
                SioFilter::All => "Tất cả",
                SioFilter::Sent => "Đã gửi",
                SioFilter::Received => "Đã nhận",
            };
            ComboBox::from_id_salt("sio-filter")
                .selected_text(label(s.sio.filter))
                .width(80.0)
                .show_ui(ui, |ui| {
                    for f in [SioFilter::All, SioFilter::Sent, SioFilter::Received] {
                        ui.selectable_value(&mut s.sio.filter, f, label(f));
                    }
                });
            ui.add(
                TextEdit::singleline(&mut s.sio.search)
                    .hint_text("Tìm tin nhắn")
                    .desired_width(170.0),
            );
        });
    });
    if clear {
        s.sio.clear();
    }
    ui.add_space(4.0);
    if s.sio.log.is_empty() {
        ui.label(
            RichText::new("Chưa có tin nhắn. Bấm Kết nối (Ctrl+Enter), rồi Send ở tab Message.")
                .color(p.weak),
        );
        return;
    }
    let rows = s.sio.visible();
    if rows.is_empty() {
        ui.label(RichText::new("Không có tin nhắn khớp bộ lọc.").color(p.weak));
        return;
    }
    let mut toggle = None;
    let mut copy = None;
    ScrollArea::vertical()
        .id_salt("sio-log")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for &i in &rows {
                let line = &s.sio.log[i];
                let color = match line.dir {
                    SioDir::In => p.method("POST"),
                    SioDir::Out => p.ok,
                    SioDir::Info => p.weak,
                    SioDir::Error => p.error,
                };
                let bg = if line.expanded {
                    p.bar_bg
                } else {
                    Color32::TRANSPARENT
                };
                Frame::new()
                    .fill(bg)
                    .corner_radius(6)
                    .inner_margin(Margin::symmetric(6, 3))
                    .show(ui, |ui| {
                        let head = ui.horizontal(|ui| {
                            sio_icon(ui, line.dir, color);
                            if matches!(line.dir, SioDir::In | SioDir::Out) {
                                Frame::new()
                                    .fill(p.row_hover)
                                    .corner_radius(4)
                                    .inner_margin(Margin::symmetric(6, 1))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(&line.title).strong().color(color));
                                    });
                            } else {
                                ui.label(RichText::new(&line.title).color(color));
                            }
                            if !line.note.is_empty() {
                                ui.label(RichText::new(&line.note).small().color(p.weak));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(&line.time).monospace().small().color(p.weak),
                                    );
                                    if !line.expanded && !line.preview.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&line.preview)
                                                    .monospace()
                                                    .color(p.weak),
                                            )
                                            .truncate(),
                                        );
                                    }
                                },
                            );
                        });
                        let click = ui.interact(
                            head.response.rect,
                            Id::unique(("sio-row", i)),
                            Sense::click(),
                        );
                        if !line.args.is_empty() && click.clicked() {
                            toggle = Some(i);
                        }
                        if !line.args.is_empty() {
                            click.on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                        if line.expanded {
                            for (k, a) in line.args.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("Arg {}", k + 1))
                                            .small()
                                            .strong()
                                            .color(p.weak),
                                    );
                                    if ui.small_button("Copy").clicked() {
                                        copy = Some(a.clone());
                                    }
                                });
                                let mut text: &str = a;
                                let json = crate::json::is_valid(a);
                                let mut layouter =
                                    |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                                        ui.painter().layout_job(code_job(
                                            ui,
                                            buf.as_str(),
                                            wrap,
                                            json,
                                            &[],
                                            0,
                                            &[],
                                        ))
                                    };
                                TextEdit::multiline(&mut text)
                                    .id(Id::unique(("sio-arg-view", i, k)))
                                    .code_editor()
                                    .desired_rows(1)
                                    .desired_width(f32::INFINITY)
                                    .layouter(&mut layouter)
                                    .show(ui);
                            }
                        }
                    });
            }
        });
    if let Some(i) = toggle
        && let Some(l) = s.sio.log.get_mut(i)
    {
        l.expanded = !l.expanded;
    }
    if let Some(text) = copy {
        ui.ctx().copy_text(text);
        s.info("Đã chép tham số");
    }
}

/// Biểu tượng hướng tự vẽ (font mặc định không có glyph mũi tên): gửi ↑, nhận ↓, trạng thái ●.
fn sio_icon(ui: &mut Ui, dir: SioDir, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let arrow = |up: bool| {
        let s = if up { -1.0 } else { 1.0 };
        let head = vec![
            c + vec2(0.0, 6.0 * s),
            c + vec2(-5.0, 0.5 * s),
            c + vec2(5.0, 0.5 * s),
        ];
        let stem = egui::Rect::from_center_size(c + vec2(0.0, -2.5 * s), vec2(2.4, 7.0));
        (head, stem)
    };
    match dir {
        SioDir::Out | SioDir::In => {
            let (head, stem) = arrow(dir == SioDir::Out);
            painter.add(egui::Shape::convex_polygon(head, color, egui::Stroke::NONE));
            painter.rect_filled(stem, 0.0, color);
        }
        SioDir::Info | SioDir::Error => {
            painter.circle_filled(c, 3.5, color);
        }
    }
}

/// Trên mức này không tô màu JSON nữa (tô màu tạo một đoạn văn bản cho mỗi token mỗi lần vẽ).
const JSON_COLOR_MAX: usize = 256 * 1024;

/// Dựng đoạn văn bản monospace: tô màu cú pháp JSON (nếu `color_json`) và tô nền các chỗ khớp
/// tìm kiếm `marks` (chỗ thứ `current` đậm hơn). Không lưu gì giữa các lần vẽ.
pub fn code_job(
    ui: &Ui,
    text: &str,
    wrap: f32,
    color_json: bool,
    marks: &[(usize, usize)],
    current: usize,
    vars: &[crate::vars::VarSpan],
) -> LayoutJob {
    code_job_from(
        ui,
        text,
        wrap,
        color_json.then_some(false),
        marks,
        current,
        vars,
    )
}

/// Như `code_job`; `json` = Some(đang ở giữa chuỗi) để tô màu JSON, kể cả khi `text` là phần xuống
/// dòng bắt đầu ở giữa một chuỗi dài (Some(true)).
fn code_job_from(
    ui: &Ui,
    text: &str,
    wrap: f32,
    json: Option<bool>,
    marks: &[(usize, usize)],
    current: usize,
    vars: &[crate::vars::VarSpan],
) -> LayoutJob {
    let p = Palette::of(ui);
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let (hl, hl_current) = if p.text == theme::DARK.text {
        (
            Color32::from_rgb(70, 62, 20),
            Color32::from_rgb(180, 110, 20),
        )
    } else {
        (
            Color32::from_rgb(255, 240, 170),
            Color32::from_rgb(255, 176, 60),
        )
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;

    // Ghi đoạn [s, e) với màu chữ `color`, tách thêm theo ranh giới các chỗ khớp tìm kiếm.
    let mut mi = 0;
    let mut push = |s: usize, e: usize, color: Color32| {
        let mut pos = s;
        while pos < e {
            while mi < marks.len() && marks[mi].1 <= pos {
                mi += 1;
            }
            let (end, bg) = match marks.get(mi) {
                Some(&(ms, me)) if ms <= pos => {
                    (e.min(me), if mi == current { hl_current } else { hl })
                }
                Some(&(ms, _)) => (e.min(ms), Color32::TRANSPARENT),
                None => (e, Color32::TRANSPARENT),
            };
            if end <= pos || !text.is_char_boundary(end) {
                // Chỗ khớp cũ không còn khớp văn bản: vẽ phần còn lại không tô nền.
                let f = fmt(&font, color, Color32::TRANSPARENT);
                crate::vars::append(&mut job, text, pos, e, &f, vars, &p);
                return;
            }
            crate::vars::append(&mut job, text, pos, end, &fmt(&font, color, bg), vars, &p);
            pos = end;
        }
    };
    if let Some(in_str) = json
        && text.len() <= JSON_COLOR_MAX
    {
        crate::json::tokenize_from(text, in_str, |s, e, kind| push(s, e, p.json(kind)));
    } else {
        push(0, text.len(), ui.visuals().text_color());
    }
    job
}

fn fmt(font: &egui::FontId, color: Color32, background: Color32) -> TextFormat {
    TextFormat {
        font_id: font.clone(),
        color,
        background,
        ..Default::default()
    }
}

/// Mở sẵn một tab của editor (dùng khi chụp màn hình tự động: RT_GUI_TAB=auth|headers|body).
pub fn show_tab(ctx: &egui::Context, name: &str) {
    let tab = match name {
        "auth" => EditorTab::Auth,
        "body" => EditorTab::Body,
        _ => EditorTab::Headers,
    };
    ctx.data_mut(|d| d.insert_temp(Id::unique("editor-tab"), tab));
}

const RESPONSE_TAB_ID: &str = "response-tab";
const BODY_ID: &str = "request-body";
const TOKEN_ID: &str = "auth-token";
const SEARCH_ID: &str = "search-input";

/// Thanh tìm kiếm: ô nhập, số kết quả, Trước/Sau, phân biệt hoa thường, Đóng.
/// Enter = kế tiếp, Shift+Enter = trước, Esc = đóng.
fn search_bar(ui: &mut Ui, search: &mut Search, p: &Palette) {
    let id = Id::unique(SEARCH_ID);
    let (enter, shift, esc) = ui.input(|i| {
        (
            i.key_pressed(Key::Enter),
            i.modifiers.shift,
            i.key_pressed(Key::Escape),
        )
    });
    Frame::new()
        .fill(p.bar_bg)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let resp = ui.add(
                    TextEdit::singleline(&mut search.query)
                        .id(id)
                        .hint_text("Tìm trong body…")
                        .desired_width(260.0),
                );
                // Ô text một dòng mất focus khi nhấn Enter/Esc: xử lý phím rồi giữ focus lại.
                if resp.lost_focus() {
                    if esc {
                        search.close();
                        return;
                    }
                    if enter {
                        if shift {
                            search.prev()
                        } else {
                            search.next()
                        }
                        resp.request_focus();
                    }
                }

                let label = if search.query.is_empty() {
                    String::new()
                } else if search.matches.is_empty() {
                    "Không thấy".to_string()
                } else if search.matches.len() >= MAX_MATCHES {
                    format!("{}/{}+", search.current + 1, search.matches.len())
                } else {
                    format!("{}/{}", search.current + 1, search.matches.len())
                };
                let color = if !search.query.is_empty() && search.matches.is_empty() {
                    p.error
                } else {
                    p.weak
                };
                ui.label(RichText::new(label).color(color));

                let has = !search.matches.is_empty();
                if ui
                    .add_enabled(has, egui::Button::new("Trước"))
                    .on_hover_text("Shift+Enter")
                    .clicked()
                {
                    search.prev();
                }
                if ui
                    .add_enabled(has, egui::Button::new("Sau"))
                    .on_hover_text("Enter")
                    .clicked()
                {
                    search.next();
                }
                ui.toggle_value(&mut search.case_sensitive, "Aa")
                    .on_hover_text("Phân biệt chữ hoa/thường");
                if ui.button("Đóng").on_hover_text("Esc").clicked() {
                    search.close();
                }
            });
        });
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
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
        Dialog::ImportCollection { .. } => "Import collection",
        Dialog::ExportCollection { .. } => "Export collection",
        Dialog::ConfirmDelete { .. } => "Xoá",
        Dialog::Environments(_) => "Môi trường",
        Dialog::Settings(_) => "Cài đặt",
    };

    let mut keep = true;
    let mut ok = false;
    let can_pick = s.picking.is_none();
    let dark = s.dark_mode;
    let mut pick = None;
    let mut action = None;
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
                    ui.horizontal(|ui| {
                        let r = ui.add(TextEdit::singleline(path).desired_width(480.0));
                        ok |= enter && r.lost_focus() && !path.trim().is_empty();
                        if file_dialog::available()
                            && ui
                                .add_enabled(can_pick, egui::Button::new("Chọn file…"))
                                .on_hover_text("Mở hộp thoại chọn file .json")
                                .clicked()
                        {
                            pick = Some(PickTarget::Collection);
                        }
                    });
                }
                Dialog::ImportCollection { path, format } => {
                    ui.label("Nhập file vào collection đang mở, thành một thư mục mới ở gốc.");
                    ui.horizontal(|ui| {
                        ui.label("Định dạng");
                        ui.radio_value(format, None, "Tự nhận diện");
                        for f in Format::IMPORT {
                            ui.radio_value(format, Some(f), f.label());
                        }
                    });
                    ui.horizontal(|ui| {
                        let r = ui.add(
                            TextEdit::singleline(path)
                                .hint_text("Đường dẫn file .json / .xml")
                                .desired_width(480.0),
                        );
                        ok |= enter && r.lost_focus() && !path.trim().is_empty();
                        if file_dialog::available()
                            && ui
                                .add_enabled(can_pick, egui::Button::new("Chọn file…"))
                                .clicked()
                        {
                            pick = Some(PickTarget::Import);
                        }
                    });
                }
                Dialog::ExportCollection { path, format } => {
                    ui.label(
                        "Xuất collection đang mở (kể cả thay đổi chưa lưu). File đích bị ghi đè.",
                    );
                    ui.horizontal(|ui| {
                        ui.label("Định dạng");
                        for f in Format::ALL {
                            let old = *format;
                            if ui.radio_value(format, f, f.label()).changed() {
                                // Đổi đuôi file theo định dạng nếu đường dẫn đang dùng đuôi cũ.
                                if let Some(stem) = path.strip_suffix(old.extension()) {
                                    *path = format!("{stem}{}", f.extension());
                                }
                            }
                        }
                    });
                    let r = ui.add(TextEdit::singleline(path).desired_width(560.0));
                    ok |= enter && r.lost_focus() && !path.trim().is_empty();
                    if *format == Format::Postman {
                        ui.label(
                            RichText::new(
                                "Postman: chỉ xuất biến của môi trường đang dùng, bỏ timeout.",
                            )
                            .small(),
                        );
                    }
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
                Dialog::Environments(d) => environments_dialog(ui, d),
                Dialog::Settings(d) => action = settings_dialog(ui, d, dark),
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
    if let Some(a) = action
        && let Some(next) = settings_action(ctx, s, a)
    {
        // Import/Export/cURL thay chỗ Cài đặt (mỗi lúc một hộp thoại); sửa proxy chưa OK thì bỏ.
        s.dialog = Some(next);
        return;
    }
    if let Some(target) = pick {
        s.request_pick(target);
    }
    // Bấm OK: thực hiện; hộp thoại còn mở (Some) nếu dữ liệu chưa hợp lệ.
    s.dialog = if ok { confirm(s, dialog) } else { Some(dialog) };
}

/// Nội dung hộp thoại Cài đặt: Giao diện, Dữ liệu (import/export), Proxy.
/// Giao diện và Dữ liệu có hiệu lực ngay (trả về việc cần làm); Proxy áp dụng khi bấm OK.
fn settings_dialog(
    ui: &mut Ui,
    d: &mut crate::state::Settings,
    dark: bool,
) -> Option<SettingsAction> {
    let p = Palette::of(ui);
    let mut action = None;
    let section = |ui: &mut Ui, title: &str| {
        ui.add_space(4.0);
        ui.label(RichText::new(title).strong());
    };

    section(ui, "Giao diện");
    ui.horizontal(|ui| {
        if ui.selectable_label(!dark, "Sáng").clicked() && dark {
            action = Some(SettingsAction::Theme(false));
        }
        if ui.selectable_label(dark, "Tối").clicked() && !dark {
            action = Some(SettingsAction::Theme(true));
        }
    });
    ui.separator();

    section(ui, "Dữ liệu");
    ui.horizontal(|ui| {
        if ui
            .button("Import collection…")
            .on_hover_text("Nhập file JSON / XML / Postman / Yaak thành thư mục mới")
            .clicked()
        {
            action = Some(SettingsAction::Import);
        }
        if ui
            .button("Export collection…")
            .on_hover_text("Xuất collection ra JSON / XML / Postman")
            .clicked()
        {
            action = Some(SettingsAction::Export);
        }
        if ui
            .button("Import cURL…")
            .on_hover_text("Dán lệnh curl để điền vào request đang mở")
            .clicked()
        {
            action = Some(SettingsAction::ImportCurl);
        }
    });
    ui.label(RichText::new("Mẹo: dán lệnh curl thẳng vào ô URL cũng được.").color(p.weak));
    ui.separator();

    section(ui, "Proxy");
    let proxy = &mut d.proxy;
    ui.horizontal(|ui| {
        ui.radio_value(&mut proxy.mode, ProxyMode::Off, "Tắt");
        ui.radio_value(&mut proxy.mode, ProxyMode::Custom, "Tuỳ chỉnh");
        ui.radio_value(&mut proxy.mode, ProxyMode::Auto, "Tự phát hiện");
    });
    match proxy.mode {
        ProxyMode::Off => {
            ui.label(RichText::new("Kết nối trực tiếp, bỏ qua mọi proxy.").color(p.weak));
        }
        ProxyMode::Auto | ProxyMode::Custom => {
            let custom = proxy.mode == ProxyMode::Custom;
            if !custom {
                ui.label(
                    RichText::new(
                        "Dùng proxy của hệ thống và biến môi trường HTTP_PROXY / HTTPS_PROXY / NO_PROXY.",
                    )
                    .color(p.weak),
                );
            }
            egui::Grid::new("proxy_grid")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    if custom {
                        ui.label("Địa chỉ");
                        ui.add(
                            TextEdit::singleline(&mut proxy.url)
                                .hint_text("http://127.0.0.1:8080")
                                .desired_width(360.0),
                        );
                        ui.end_row();
                    }
                    ui.label("Bỏ qua");
                    ui.add(
                        TextEdit::singleline(&mut proxy.bypass)
                            .hint_text("*.noi-bo.vn, 10.0.0.0/8, <local>")
                            .desired_width(360.0),
                    );
                    ui.end_row();
                });
            ui.checkbox(&mut proxy.direct_internal, PROXY_DIRECT_LABEL);
            ui.label(
                RichText::new(
                    "Mỗi request tự quyết theo host: localhost, IP nội bộ (10.x, 172.16–31.x, \
                     192.168.x, 169.254.x, fc00::/7), tên không có dấu chấm và host khớp \"Bỏ qua\" \
                     đi thẳng; còn lại qua proxy.",
                )
                .color(p.weak),
            );
            if custom {
                ui.label(
                    RichText::new("Có thể kèm tài khoản: http://user:pass@host:port").color(p.weak),
                );
                if !proxy.url.trim().is_empty()
                    && let Err(e) = proxy.validate()
                {
                    ui.label(RichText::new(e).color(p.error));
                }
            }
        }
    }
    ui.add_space(6.0);
    action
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
        Dialog::ImportCollection { path, format } if !path.trim().is_empty() => {
            if !s.import_from(Path::new(path.trim()), format) {
                return Some(Dialog::ImportCollection { path, format });
            }
        }
        Dialog::ExportCollection { path, format } if !path.trim().is_empty() => {
            if !s.export_to(Path::new(path.trim()), format) {
                return Some(Dialog::ExportCollection { path, format });
            }
        }
        Dialog::ConfirmDelete { id, .. } => s.delete(id),
        Dialog::Environments(d) => {
            if let Err(d) = s.apply_environments(d) {
                return Some(Dialog::Environments(d));
            }
        }
        Dialog::Settings(d) => match s.apply_settings(d) {
            Err(d) => return Some(Dialog::Settings(d)),
            Ok(true) => {
                if let Err(e) = config::save_settings(&s.settings) {
                    s.error(format!("Đã áp dụng nhưng không lưu được cài đặt: {e}"));
                }
            }
            Ok(false) => {}
        },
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

    fn frame(ctx: &egui::Context, s: &mut AppState, mut events: Vec<Event>) {
        // Như winit: báo phím bổ trợ (Ctrl/Shift) đang giữ bằng ModifiersChanged trước phím.
        let modifiers = events
            .iter()
            .find_map(|e| match e {
                Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        events.insert(0, Event::ModifiersChanged(modifiers));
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

    /// Đang gửi: Esc huỷ (trừ khi hộp thoại đang mở), màn "Đã huỷ" vẽ được, gửi lại được.
    #[test]
    fn escape_cancels_sending_request_unless_dialog_is_open() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.send();
        frame(&ctx, &mut s, vec![]); // vẽ màn "Đang gửi…" có nút Huỷ
        let (job, _) = s.outbox.remove(0);

        s.dialog = Some(Dialog::ImportCurl {
            text: String::new(),
        });
        frame(&ctx, &mut s, vec![key(Key::Escape, egui::Modifiers::NONE)]);
        assert!(s.is_sending(), "Esc khi có hộp thoại là của hộp thoại");

        s.dialog = None;
        frame(&ctx, &mut s, vec![key(Key::Escape, egui::Modifiers::NONE)]);
        assert!(!s.is_sending());
        assert_eq!(s.response, ResponseState::Cancelled);
        assert_eq!(s.cancel, [job], "App phải báo worker dừng job");
        frame(&ctx, &mut s, vec![]);

        frame(
            &ctx,
            &mut s,
            vec![key(Key::Enter, egui::Modifiers::COMMAND)],
        );
        assert!(s.is_sending(), "huỷ xong gửi lại được");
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
                image: None,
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
            Dialog::ImportCollection {
                path: String::new(),
                format: None,
            },
            Dialog::ExportCollection {
                path: "x.xml".into(),
                format: Format::Postman,
            },
            Dialog::ConfirmDelete {
                id,
                label: "z".into(),
            },
            Dialog::Environments(EnvDraft::default()),
            Dialog::Settings(Default::default()),
            Dialog::Environments(EnvDraft {
                envs: vec![rest_tool_core::Environment {
                    name: "Dev".into(),
                    variables: vec![Variable::new("base_url", "http://h")],
                }],
                active: Some(0),
                ..Default::default()
            }),
        ] {
            s.dialog = Some(d.clone());
            frame(&ctx, &mut s, vec![]);
            assert_eq!(s.dialog, Some(d), "hộp thoại phải còn mở khi chưa bấm gì");
        }

        s.dialog = None;
        s.response = ResponseState::Failed("hết giờ".into());
        frame(&ctx, &mut s, vec![]);
    }

    /// Môi trường Dev đang dùng, có vài biến; mở request Ping.
    fn sample_with_vars() -> AppState {
        let mut s = sample();
        s.collection.add_environment("Dev").unwrap();
        let env = s.collection.environment_mut("Dev").unwrap();
        env.set("base_url", "http://h");
        env.set("token", "abc");
        env.set("user_id", "7");
        s.use_environment(Some("Dev"));
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s
    }

    fn has_text(ctx: &egui::Context, s: &mut AppState, t: &str) -> bool {
        drawn_texts(ctx, s).iter().any(|(x, _)| x == t)
    }

    /// Task 028: gõ `{{` trong ô URL hiện gợi ý biến, lọc theo từng ký tự gõ; Enter chèn (không gửi
    /// request), ↓ + Tab chọn dòng khác, Esc đóng và không mở lại cho cùng `{{`.
    #[test]
    fn typing_double_brace_in_url_suggests_and_filters_variables() {
        let ctx = egui::Context::default();
        let mut s = sample_with_vars();
        s.editor.url.clear();
        ctx.memory_mut(|m| m.request_focus(Id::unique(URL_ID)));
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![Event::Text("{{".into())]);
        for name in ["base_url", "token", "user_id"] {
            assert!(
                has_text(&ctx, &mut s, name),
                "chưa gõ tên: hiện mọi biến ({name})"
            );
        }
        frame(&ctx, &mut s, vec![Event::Text("to".into())]);
        assert!(has_text(&ctx, &mut s, "token"));
        assert!(!has_text(&ctx, &mut s, "base_url"), "lọc ngay khi gõ");
        frame(&ctx, &mut s, vec![key(Key::Enter, egui::Modifiers::NONE)]);
        assert_eq!(s.editor.url, "{{token}}");
        assert!(!s.is_sending(), "Enter để chọn biến, không gửi request");
        assert!(!has_text(&ctx, &mut s, "user_id"), "đã đóng gợi ý");

        // Gõ tiếp `/{{` (chưa gõ tên): ↓ rồi Tab chọn dòng thứ hai.
        frame(&ctx, &mut s, vec![Event::Text("/{{".into())]);
        frame(
            &ctx,
            &mut s,
            vec![key(Key::ArrowDown, egui::Modifiers::NONE)],
        );
        frame(&ctx, &mut s, vec![key(Key::Tab, egui::Modifiers::NONE)]);
        assert_eq!(s.editor.url, "{{token}}/{{token}}");
        assert!(
            ctx.memory(|m| m.has_focus(Id::unique(URL_ID))),
            "Tab không chuyển focus"
        );

        // Không biến nào khớp: không có popup. Esc đóng, gõ tiếp cùng `{{` vẫn đóng.
        frame(&ctx, &mut s, vec![Event::Text("{{zz".into())]);
        assert!(!has_text(&ctx, &mut s, "token"));
        frame(&ctx, &mut s, vec![Event::Text("?{{u".into())]);
        assert!(has_text(&ctx, &mut s, "user_id"));
        frame(&ctx, &mut s, vec![key(Key::Escape, egui::Modifiers::NONE)]);
        assert!(!has_text(&ctx, &mut s, "user_id"));
        frame(&ctx, &mut s, vec![Event::Text("s".into())]);
        assert!(!has_text(&ctx, &mut s, "user_id"), "Esc: không mở lại");
        assert!(s.editor.url.ends_with("?{{us"));
    }

    /// Task 028: trong body JSON, bấm chuột vào dòng gợi ý thì chèn biến (thay cả phần đã gõ),
    /// lưu vào request, và ô body vẫn giữ focus.
    #[test]
    fn clicking_suggestion_in_body_inserts_variable() {
        let ctx = egui::Context::default();
        let mut s = sample_with_vars();
        s.editor.body_kind = BodyKind::Json;
        s.editor.body.clear();
        open_body_tab(&ctx);
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![Event::Text(r#"{"u": "{{ba"#.into())]);
        let (_, pos) = drawn_texts(&ctx, &mut s)
            .into_iter()
            .find(|(t, _)| t == "base_url")
            .expect("có gợi ý base_url");
        click_at(&ctx, &mut s, pos + vec2(6.0, 6.0));
        assert_eq!(s.editor.body, r#"{"u": "{{base_url}}"#);
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        assert_eq!(
            s.collection.request(id).unwrap().spec.body.as_deref(),
            Some(s.editor.body.as_str()),
            "đã lưu"
        );
        frame(&ctx, &mut s, vec![]);
        assert!(ctx.memory(|m| m.has_focus(Id::unique(BODY_ID))));
        frame(&ctx, &mut s, vec![Event::Text("\"}".into())]);
        assert_eq!(
            s.editor.body, r#"{"u": "{{base_url}}"}"#,
            "gõ tiếp sau biến"
        );
    }

    #[test]
    fn top_bar_shows_active_environment_and_resolved_url_renders() {
        let ctx = egui::Context::default();
        let mut s = sample();
        s.collection.add_environment("Dev").unwrap();
        s.collection
            .environment_mut("Dev")
            .unwrap()
            .set("base_url", "http://h");
        s.use_environment(Some("Dev"));
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.url = "{{base_url}}/p".into();
        frame(&ctx, &mut s, vec![]);
        let out = ctx.run_ui(RawInput::default(), |ui| draw(ui, &mut s));
        let texts: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "Dev"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Biến…"), "{texts:?}");
    }

    /// Khung hình với chuột tại `pos` và Ctrl đang giữ (hoặc không).
    fn hover(ctx: &egui::Context, s: &mut AppState, pos: egui::Pos2, ctrl: bool) {
        let modifiers = if ctrl {
            egui::Modifiers::COMMAND
        } else {
            egui::Modifiers::NONE
        };
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            events: vec![Event::ModifiersChanged(modifiers), Event::PointerMoved(pos)],
            ..Default::default()
        };
        ctx.run_ui(input, |ui| draw(ui, s))
            .drop_without_applying_deltas();
    }

    #[test]
    fn ctrl_hover_on_url_variable_opens_popup_to_view_and_edit_it() {
        let ctx = egui::Context::default();
        let mut s = sample();
        s.collection.add_environment("Dev").unwrap();
        s.collection
            .environment_mut("Dev")
            .unwrap()
            .set("tv360_host", "http://h");
        s.use_environment(Some("Dev"));
        s.dirty = false;
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.url = "{{tv360_host}}/p/{{thieu}}".into();
        frame(&ctx, &mut s, vec![]);
        let url = ctx.read_response(Id::unique(URL_ID)).unwrap().rect;
        // Lề trái ô URL là 10 px: điểm này nằm trên "{{tv360_host}}".
        let on_var = pos2(url.left() + 24.0, url.center().y);

        hover(&ctx, &mut s, on_var, false);
        hover(&ctx, &mut s, on_var, false);
        assert_eq!(s.var_popup, None, "không giữ Ctrl thì không mở popup");

        hover(&ctx, &mut s, on_var, true);
        hover(&ctx, &mut s, on_var, true);
        let popup = s.var_popup.clone().expect("Ctrl + rê chuột mở popup");
        assert_eq!(popup.name, "tv360_host");

        // Popup vẽ được và sửa được giá trị (ghi thẳng vào môi trường đang dùng).
        ctx.memory_mut(|m| m.request_focus(Id::unique(crate::vars::POPUP_VALUE_ID)));
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![Event::Text(":8080".into())]);
        assert_eq!(
            s.collection.active_environment().unwrap().get("tv360_host"),
            Some("http://h:8080")
        );
        assert!(s.dirty);
        assert!(s.copy_as_curl().contains("http://h:8080/p/"));

        // Chuột rời đi, nhả Ctrl: popup vẫn mở để sửa tiếp; Esc thì đóng.
        hover(&ctx, &mut s, pos2(600.0, 700.0), false);
        assert!(s.var_popup.is_some());
        frame(&ctx, &mut s, vec![key(Key::Escape, egui::Modifiers::NONE)]);
        assert_eq!(s.var_popup, None);

        // Biến thiếu (nằm sau): rê dần sang phải đến khi gặp; popup cho thêm vào môi trường.
        for i in 0..40 {
            let p = pos2(url.left() + 10.0 + i as f32 * 8.0, url.center().y);
            hover(&ctx, &mut s, p, true);
            hover(&ctx, &mut s, p, true);
            if s.var_popup.as_ref().is_some_and(|v| v.name == "thieu") {
                break;
            }
        }
        assert_eq!(s.var_popup.as_ref().unwrap().name, "thieu");
        assert!(s.active_variable_mut("thieu").is_none());
        s.add_active_variable("thieu");
        assert_eq!(s.active_variable_mut("thieu").unwrap().value, "");
    }

    fn key(k: Key, modifiers: egui::Modifiers) -> Event {
        Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// Luồng thật: Ctrl+F → gõ từ khoá → Enter (kế tiếp) → Shift+Enter (trước) → Esc (đóng).
    #[test]
    fn search_scrolls_to_match_on_far_row_of_long_body() {
        // Body 5.000 dòng: chỉ các dòng đang thấy được dựng; chỗ khớp ở dòng cuối vẫn phải cuộn tới.
        let ctx = egui::Context::default();
        let mut s = sample();
        s.editor.url = "http://h".into();
        s.send();
        let (job, _) = s.outbox.remove(0);
        let mut body: String = (0..5000).map(|i| format!("dòng {i}\n")).collect();
        body.push_str("ĐÍCH ở cuối");
        s.receive(
            job,
            Ok(ResponseData {
                status: 200,
                headers: vec![Header::new("content-type", "text/plain")],
                size_bytes: body.len(),
                body,
                elapsed_ms: 1,
                image: None,
            }),
        );
        frame(&ctx, &mut s, vec![]);
        s.search.open = true;
        s.search.query = "đích".into();
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.search.matches.len(), 1);
        frame(&ctx, &mut s, vec![]);
        assert!(
            !s.search.scroll_pending,
            "dòng chứa chỗ khớp phải được dựng và cuộn tới"
        );
    }

    /// Gửi request nháp và nhận `body` (text/plain hoặc JSON).
    fn with_body(s: &mut AppState, body: String, ct: &str) {
        s.editor.url = "http://h".into();
        s.send();
        let (job, _) = s.outbox.remove(0);
        s.receive(
            job,
            Ok(ResponseData {
                status: 200,
                headers: vec![Header::new("content-type", ct)],
                size_bytes: body.len(),
                body,
                elapsed_ms: 1,
                image: None,
            }),
        );
    }

    /// Task 030: response ảnh hiện thành ảnh (một texture đúng kích thước), không có nút Copy/Tìm;
    /// Ctrl+F không mở tìm kiếm; response kế tiếp là văn bản thì texture được bỏ.
    #[test]
    fn image_response_renders_as_texture() {
        let ctx = egui::Context::default();
        let mut s = sample();
        s.editor.url = "http://h".into();
        s.send();
        let (job, _) = s.outbox.remove(0);
        let png = testkit::png_2x1();
        s.receive(
            job,
            Ok(ResponseData {
                status: 200,
                headers: vec![Header::new("content-type", "image/png")],
                size_bytes: png.len(),
                body: String::new(),
                elapsed_ms: 1,
                image: Some(png),
            }),
        );
        let (texts, out) = body_texts(&ctx, &mut s, vec![]);
        let has = |t: &str| texts.iter().any(|(x, _)| x.contains(t));
        assert!(has("Ảnh 2×1"), "{texts:?}");
        assert!(!has("Copy body") && !has("Tìm (Ctrl+F)"));
        let sizes: Vec<_> = out
            .textures_delta
            .set
            .values()
            .flat_map(|d| d.iter().map(|d| d.image.size()))
            .collect();
        assert!(sizes.contains(&[2, 1]), "{sizes:?}");
        out.drop_without_applying_deltas();
        let id = Id::unique(IMAGE_TEX_ID);
        assert!(ctx.data(|d| d.get_temp::<ImageCache>(id)).is_some());

        // Khung hình sau không giải mã lại (không tải texture mới).
        let (_, out) = body_texts(&ctx, &mut s, vec![]);
        let again = out.textures_delta.set.values().flat_map(|d| d.iter());
        assert!(again.into_iter().all(|d| d.image.size() != [2, 1]));
        out.drop_without_applying_deltas();

        frame(&ctx, &mut s, vec![key(Key::F, egui::Modifiers::COMMAND)]);
        assert!(!s.search.open, "ảnh không có gì để tìm");

        with_body(&mut s, "xin chào".into(), "text/plain");
        frame(&ctx, &mut s, vec![]);
        assert!(
            ctx.data(|d| d.get_temp::<ImageCache>(id)).is_none(),
            "bỏ texture cũ"
        );
    }

    /// Ảnh hỏng: báo lỗi trong khung, không panic.
    #[test]
    fn broken_image_shows_error() {
        let ctx = egui::Context::default();
        let mut s = sample();
        s.editor.url = "http://h".into();
        s.send();
        let (job, _) = s.outbox.remove(0);
        s.receive(
            job,
            Ok(ResponseData {
                status: 200,
                headers: vec![Header::new("content-type", "image/jpeg")],
                size_bytes: 3,
                body: String::new(),
                elapsed_ms: 1,
                image: Some(vec![1, 2, 3]),
            }),
        );
        let (texts, out) = body_texts(&ctx, &mut s, vec![]);
        out.drop_without_applying_deltas();
        assert!(
            texts
                .iter()
                .any(|(x, _)| x.contains("Không hiển thị được ảnh")),
            "{texts:?}"
        );
    }

    /// Chữ đã vẽ (kèm khung) trong một khung hình 1200×800, có thể kèm sự kiện.
    fn body_texts(
        ctx: &egui::Context,
        s: &mut AppState,
        events: Vec<Event>,
    ) -> (Vec<(String, Rect)>, egui::FullOutput) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| draw(ui, s));
        fn go(sh: &egui::epaint::Shape, out: &mut Vec<(String, Rect)>) {
            match sh {
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| go(s, out)),
                egui::epaint::Shape::Text(t) => out.push((
                    t.galley.text().to_string(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                _ => {}
            }
        }
        let mut all = Vec::new();
        out.shapes.iter().for_each(|c| go(&c.shape, &mut all));
        (all, out)
    }

    fn body_view(s: &AppState) -> &ResponseView {
        match &s.response {
            ResponseState::Done(v) => v,
            other => panic!("{other:?}"),
        }
    }

    /// Task 024: field dài xuống dòng trong khung, không chữ nào tràn ra ngoài cửa sổ; nội dung
    /// không mất chữ nào.
    #[test]
    fn long_field_wraps_inside_response_panel() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let token = "x".repeat(3000);
        with_body(
            &mut s,
            format!("{{\"token\":\"{token}\",\"tên\":\"Hà Nội\"}}"),
            "application/json",
        );
        frame(&ctx, &mut s, vec![]);
        let (texts, out) = body_texts(&ctx, &mut s, vec![]);
        out.drop_without_applying_deltas();
        let v = body_view(&s);
        assert!(v.wrap_px > 0 && v.wrap_px < 1200, "{}", v.wrap_px);
        assert!(
            v.cont.len() >= 3,
            "dòng token phải xuống dòng: {:?}",
            v.cont
        );
        let xs: Vec<_> = texts
            .iter()
            .filter(|(t, _)| t.starts_with("xxxx"))
            .collect();
        assert!(xs.len() >= 3, "{texts:?}");
        for (_, r) in &xs {
            assert!(r.max.x <= 1200.0, "chữ tràn khỏi cửa sổ: {r:?}");
        }
        let joined: String = (0..v.rows.len())
            .map(|i| {
                let (a, b) = v.row(i);
                &v.body[a..b]
            })
            .collect();
        assert!(joined.contains(&token));
    }

    fn mouse(pos: egui::Pos2, pressed: Option<bool>) -> Vec<Event> {
        let mut ev = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            ev.push(Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
        ev
    }

    /// Task 024: kéo chuột bôi đen, cuộn chuột đi xa rồi về, kéo ra ngoài đáy khung (tự cuộn):
    /// vùng bôi đen vẫn còn và kéo dài đúng; nhấn rồi thả tại chỗ thì bỏ chọn; Ctrl+C chép đúng chữ.
    #[test]
    fn selection_survives_scrolling_and_extends_past_panel() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let body: String = (0..400).map(|i| format!("dòng-{i:03}\n")).collect();
        with_body(&mut s, body, "text/plain");
        frame(&ctx, &mut s, vec![]);
        let (texts, out) = body_texts(&ctx, &mut s, vec![]);
        out.drop_without_applying_deltas();
        let row = |texts: &[(String, Rect)], t: &str| {
            texts
                .iter()
                .find(|(x, _)| x == t)
                .unwrap_or_else(|| panic!("không thấy {t}: {texts:?}"))
                .1
        };
        let r1 = row(&texts, "dòng-001");
        let r4 = row(&texts, "dòng-004");

        // Kéo từ đầu "dòng-001" tới giữa "dòng-004".
        let start = r1.left_center() + vec2(1.0, 0.0);
        frame(&ctx, &mut s, mouse(start, None));
        frame(&ctx, &mut s, mouse(start, Some(true)));
        frame(&ctx, &mut s, mouse(r4.center(), None));
        frame(&ctx, &mut s, mouse(r4.center(), Some(false)));
        let sel = body_view(&s).selection().expect("phải có vùng bôi đen");
        let text = body_view(&s).body[sel.0..sel.1].to_string();
        assert!(
            text.starts_with("dòng-001\n") && text.contains("dòng-003\n"),
            "{text:?}"
        );

        // Cuộn xuống xa (dòng neo ra khỏi màn hình) rồi cuộn lại: vẫn bôi đen như cũ.
        for dy in [-3000.0, 3000.0] {
            frame(
                &ctx,
                &mut s,
                vec![
                    Event::PointerMoved(r4.center()),
                    Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, dy),
                        modifiers: Default::default(),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                    },
                ],
            );
            frame(&ctx, &mut s, vec![]);
            assert_eq!(body_view(&s).selection(), Some(sel), "cuộn {dy}");
        }

        // Ctrl+C chép đúng phần bôi đen.
        let (_, out) = body_texts(&ctx, &mut s, vec![Event::Copy]);
        let copied: Vec<_> = out
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        out.drop_without_applying_deltas();
        assert_eq!(copied, [text]);

        // Kéo ra dưới đáy khung (giữ chuột vài khung hình): khung tự cuộn, vùng chọn kéo dài xuống
        // những dòng lúc đầu chưa thấy. (Cuộn chuột có hiệu ứng trượt: chờ dừng hẳn rồi lấy lại
        // vị trí các dòng.)
        for _ in 0..60 {
            frame(&ctx, &mut s, vec![]);
        }
        let (texts, out) = body_texts(&ctx, &mut s, vec![]);
        out.drop_without_applying_deltas();
        let shown: Vec<(String, Rect)> = texts
            .into_iter()
            .filter(|(t, _)| t.starts_with("dòng-"))
            .collect();
        let (first, r) = shown[1].clone();
        let start = r.left_center() + vec2(1.0, 0.0);
        frame(&ctx, &mut s, mouse(start, None));
        frame(&ctx, &mut s, mouse(start, Some(true)));
        for _ in 0..30 {
            frame(&ctx, &mut s, mouse(pos2(r.center().x, 790.0), None));
        }
        frame(&ctx, &mut s, mouse(pos2(r.center().x, 790.0), Some(false)));
        let (a, b) = body_view(&s).selection().unwrap();
        let picked = &body_view(&s).body[a..b];
        assert!(picked.starts_with(first.as_str()), "{first} {picked:?}");
        let lines = picked.lines().count();
        assert!(
            lines > shown.len() + 5,
            "phải tự cuộn khi kéo ra ngoài: {lines} dòng, khung thấy {}",
            shown.len()
        );

        // Nhấn rồi thả tại chỗ: bỏ bôi đen.
        frame(&ctx, &mut s, mouse(start, None));
        frame(&ctx, &mut s, mouse(start, Some(true)));
        frame(&ctx, &mut s, mouse(start, Some(false)));
        assert_eq!(body_view(&s).selection(), None);
    }

    #[test]
    fn body_rows_are_as_tall_as_one_text_line() {
        let ctx = egui::Context::default();
        theme::apply(&ctx, false);
        let mut heights = (0.0, 0.0, 0.0);
        ctx.run_ui(Default::default(), |ui| {
            let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
            let loose = ui.horizontal(|ui| ui.monospace("x")).response.rect.height();
            ui.scope(|ui| {
                tight_lines(ui, row_h);
                let a = ui.horizontal(|ui| ui.monospace("1")).response.rect;
                let b = ui.horizontal(|ui| ui.monospace("2")).response.rect;
                heights = (loose, a.height(), b.top() - a.top());
            });
            assert!(row_h > 0.0);
            heights.0 = loose - row_h;
        })
        .drop_without_applying_deltas();
        let (extra_loose, h, step) = heights;
        assert!(extra_loose > 5.0, "theme mặc định thưa hơn một dòng chữ");
        assert!(step - h <= BODY_LINE_GAP + 0.01, "khoảng cách {step} - {h}");
        assert!(h < 20.0, "mỗi dòng body cao {h} px");
    }

    #[test]
    fn folded_json_renders_and_search_inside_fold_reveals_it() {
        let ctx = egui::Context::default();
        let mut s = sample();
        s.editor.url = "http://h".into();
        s.send();
        let (job, _) = s.outbox.remove(0);
        s.receive(
            job,
            Ok(ResponseData {
                status: 200,
                headers: vec![Header::new("content-type", "application/json")],
                body: r#"{"a":{"ẩn":"giá trị cần tìm"},"b":2}"#.into(),
                size_bytes: 10,
                elapsed_ms: 1,
                image: None,
            }),
        );
        frame(&ctx, &mut s, vec![]);
        s.toggle_fold(1);
        let ResponseState::Done(v) = &s.response else {
            panic!("chưa có response")
        };
        assert_eq!(v.folded_end(1), Some(3));
        frame(&ctx, &mut s, vec![]);

        s.search.open = true;
        s.search.query = "cần tìm".into();
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![]);
        let ResponseState::Done(v) = &s.response else {
            panic!("chưa có response")
        };
        assert!(
            v.folds.is_empty(),
            "chỗ khớp trong khối thu gọn phải mở khối ra"
        );
        assert!(!s.search.scroll_pending, "đã cuộn tới chỗ khớp");
    }

    #[test]
    fn ctrl_f_searches_response_body() {
        let ctx = egui::Context::default();
        let mut s = sample();
        s.editor.url = "http://h".into();
        s.send();
        let (job, _) = s.outbox.remove(0);
        s.receive(
            job,
            Ok(ResponseData {
                status: 200,
                headers: vec![Header::new("content-type", "application/json")],
                body: r#"[{"tên":"Hà Nội"},{"tên":"HÀ NỘI"},{"tên":"Huế"}]"#.into(),
                size_bytes: 10,
                elapsed_ms: 1,
                image: None,
            }),
        );
        frame(&ctx, &mut s, vec![]);
        assert!(!s.search.open);

        frame(&ctx, &mut s, vec![key(Key::F, egui::Modifiers::COMMAND)]);
        assert!(s.search.open, "Ctrl+F phải mở thanh tìm kiếm");
        frame(&ctx, &mut s, vec![]);
        assert!(
            ctx.memory(|m| m.has_focus(Id::unique(SEARCH_ID))),
            "ô tìm phải có focus"
        );

        frame(&ctx, &mut s, vec![Event::Text("hà nội".into())]);
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.search.query, "hà nội");
        assert_eq!(s.search.matches.len(), 2, "không phân biệt hoa thường");
        assert_eq!(s.search.current, 0);

        frame(&ctx, &mut s, vec![key(Key::Enter, egui::Modifiers::NONE)]);
        assert_eq!(s.search.current, 1, "Enter sang kết quả kế");
        frame(&ctx, &mut s, vec![]);
        assert!(
            ctx.memory(|m| m.has_focus(Id::unique(SEARCH_ID))),
            "sau Enter vẫn giữ focus để nhấn tiếp"
        );
        frame(&ctx, &mut s, vec![key(Key::Enter, egui::Modifiers::SHIFT)]);
        assert_eq!(s.search.current, 0, "Shift+Enter về kết quả trước");

        frame(&ctx, &mut s, vec![key(Key::Escape, egui::Modifiers::NONE)]);
        frame(&ctx, &mut s, vec![]);
        assert!(!s.search.open, "Esc đóng thanh tìm kiếm");
    }

    /// Màu của đoạn văn bản chứa byte `at` trong job.
    fn color_at(job: &LayoutJob, at: usize) -> (Color32, Color32) {
        let s = job
            .sections
            .iter()
            .find(|s| s.byte_range.start.0 <= at && at < s.byte_range.end.0)
            .expect("có đoạn chứa vị trí");
        (s.format.color, s.format.background)
    }

    /// Task 025: URL dài xuống dòng trong body JSON: phần xuống dòng vẫn màu chuỗi (như phần đầu).
    #[test]
    fn wrapped_string_keeps_string_color() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx, false);
        let mut s = sample();
        let url = format!("https://img.example.vn/{}c7_640_360.jpg", "a".repeat(400));
        with_body(
            &mut s,
            format!("{{\"coverImage\":\"{url}\",\"n\":null}}"),
            "application/json",
        );
        frame(&ctx, &mut s, vec![]);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| draw(ui, &mut s));
        let str_color = crate::theme::LIGHT.json(crate::json::Kind::Str);
        let mut tails = Vec::new();
        fn go(sh: &egui::epaint::Shape, out: &mut Vec<(String, Color32)>) {
            match sh {
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| go(s, out)),
                egui::epaint::Shape::Text(t) => {
                    if let Some(sec) = t.galley.job.sections.first() {
                        out.push((t.galley.text().to_string(), sec.format.color));
                    }
                }
                _ => {}
            }
        }
        out.shapes.iter().for_each(|c| go(&c.shape, &mut tails));
        out.drop_without_applying_deltas();
        let wrapped: Vec<_> = tails
            .iter()
            .filter(|(t, _)| t.starts_with("aaaa") || t.ends_with("c7_640_360.jpg\","))
            .collect();
        assert!(!wrapped.is_empty(), "URL phải xuống dòng: {tails:?}");
        for (t, c) in wrapped {
            assert_eq!(*c, str_color, "phần xuống dòng {t:?} mất màu chuỗi");
        }
    }

    #[test]
    fn code_job_colors_json_keys_and_keeps_search_marks() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx, false);
        let text = "{\n  \"tên\": \"Hà Nội\",\n  \"n\": 3\n}";
        let key = text.find("\"tên\"").unwrap();
        let val = text.find("\"Hà Nội\"").unwrap();
        let num = text.find('3').unwrap();
        let p = crate::theme::LIGHT;
        let mark = (val + 1, val + 1 + "Hà".len());
        let mut checked = false;
        ctx.run_ui(RawInput::default(), |ui| {
            let job = code_job(ui, text, 500.0, true, &[mark], 0, &[]);
            assert_eq!(job.text, text, "không đổi nội dung");
            assert_eq!(color_at(&job, key).0, p.json(crate::json::Kind::Key));
            assert_eq!(color_at(&job, val).0, p.json(crate::json::Kind::Str));
            assert_eq!(color_at(&job, num).0, p.json(crate::json::Kind::Num));
            // Chỗ khớp tìm kiếm: vẫn màu chuỗi, thêm nền tô sáng.
            let (fg, bg) = color_at(&job, mark.0);
            assert_eq!(fg, p.json(crate::json::Kind::Str));
            assert_ne!(bg, Color32::TRANSPARENT);
            assert_eq!(color_at(&job, val).1, Color32::TRANSPARENT);

            let plain = code_job(ui, text, 500.0, false, &[], 0, &[]);
            assert_eq!(plain.sections.len(), 1, "không phải JSON thì không tô màu");
            checked = true;
        })
        .drop_without_applying_deltas();
        assert!(checked);
    }

    fn open_body_tab(ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(Id::unique("editor-tab"), EditorTab::Body));
        ctx.memory_mut(|m| m.request_focus(Id::unique(BODY_ID)));
    }

    /// Ô body JSON giãn hết chiều cao trống phía trên khung response (không cố định 10 dòng), và co
    /// lại khi kéo khung response lên cao.
    #[test]
    fn body_editor_fills_free_height() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.body_kind = BodyKind::Json;
        s.editor.body = "{}".into();
        open_body_tab(&ctx);
        // Cửa sổ cao như màn hình 1080p (frame() mặc định chỉ 800 px: chỗ trống vừa đủ 10 dòng).
        for _ in 0..2 {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 1000.0))),
                ..Default::default()
            };
            ctx.run_ui(input, |ui| draw(ui, &mut s))
                .drop_without_applying_deltas();
        }
        let body = ctx.read_response(Id::unique(BODY_ID)).unwrap().rect;
        let font = egui::TextStyle::Monospace.resolve(&ctx.global_style());
        let row_h = ctx.fonts_mut(|f| f.row_height(&font));
        // Response mặc định 380 px ở dưới; ô body phải giãn tới sát nó (không dừng ở 10 dòng).
        assert!(
            body.height() > row_h * 10.0 + 100.0,
            "ô body chỉ cao {} (10 dòng = {})",
            body.height(),
            row_h * 10.0
        );
        assert!(
            body.bottom() <= 1000.0 - 380.0,
            "không đè lên khung response: {body:?}"
        );
        assert!(
            body.bottom() > 1000.0 - 380.0 - 40.0,
            "chạm gần khung response: {body:?}"
        );
    }

    fn click_at(ctx: &egui::Context, s: &mut AppState, p: egui::Pos2) {
        let press = |pressed| Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(ctx, s, vec![Event::PointerMoved(p)]);
        frame(ctx, s, vec![press(true)]);
        frame(ctx, s, vec![press(false)]);
    }

    /// Nút "Chọn…" chỉ có ở dòng file của multipart; bấm thì xếp yêu cầu mở hộp thoại cho đúng dòng,
    /// và bị khoá khi đang có hộp thoại mở.
    #[test]
    fn pick_button_on_file_row_requests_dialog() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.body_kind = BodyKind::Multipart;
        s.editor.form = vec![
            FormRow {
                enabled: true,
                name: "note".into(),
                value: "hi".into(),
                file: false,
            },
            FormRow {
                enabled: true,
                name: "avatar".into(),
                value: String::new(),
                file: true,
            },
        ];
        ctx.data_mut(|d| d.insert_temp(Id::unique("editor-tab"), EditorTab::Body));
        frame(&ctx, &mut s, vec![]);

        let rect_of = |i: usize| ctx.data(|d| d.get_temp::<Rect>(Id::unique(("pick-button", i))));
        assert!(rect_of(0).is_none(), "dòng text không có nút Chọn…");
        let rect = rect_of(1).expect("dòng file có nút Chọn…");

        click_at(&ctx, &mut s, rect.center());
        assert_eq!(s.pick_requests, [PickTarget::FormRow(1)]);
        assert_eq!(s.picking, Some(PickTarget::FormRow(1)));

        // Đang mở hộp thoại: bấm lần nữa không xếp thêm.
        s.pick_requests.clear();
        click_at(&ctx, &mut s, rect.center());
        assert!(s.pick_requests.is_empty());

        // Có kết quả: đường dẫn vào dòng và hiển thị lại được.
        s.apply_pick(PickTarget::FormRow(1), Some(PathBuf::from("C:\\a.png")));
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.editor.form[1].value, "C:\\a.png");
    }

    #[test]
    fn pasting_json_into_body_formats_it() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.body_kind = BodyKind::Json; // người dùng chọn JSON trong tab Body
        open_body_tab(&ctx);
        frame(&ctx, &mut s, vec![]);
        frame(
            &ctx,
            &mut s,
            vec![Event::Paste(r#"{"b":1,"a":[true]}"#.into())],
        );
        assert_eq!(
            s.editor.body,
            "{\n  \"b\": 1,\n  \"a\": [\n    true\n  ]\n}"
        );
        assert_eq!(
            s.collection.request(id).unwrap().spec.body.as_deref(),
            Some(s.editor.body.as_str()),
            "đã ghi vào collection"
        );
    }

    #[test]
    fn typing_json_is_formatted_only_after_leaving_the_field() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.body_kind = BodyKind::Json; // người dùng chọn JSON trong tab Body
        open_body_tab(&ctx);
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![Event::Text(r#"{"x":1}"#.into())]);
        assert_eq!(s.editor.body, r#"{"x":1}"#, "đang gõ thì chưa định dạng");
        ctx.memory_mut(|m| m.surrender_focus(Id::unique(BODY_ID)));
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.editor.body, "{\n  \"x\": 1\n}", "rời ô thì định dạng");
    }

    /// Task 026: Ctrl+/ trong body JSON comment dòng đang có con trỏ (lưu vào collection, còn comment),
    /// bản gửi đi không có dòng đó; bấm lần nữa thì bỏ comment.
    #[test]
    fn ctrl_slash_toggles_line_comment_in_json_body() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.body_kind = BodyKind::Json;
        let body = "{\n  \"a\": 1,\n  \"b\": 2\n}";
        s.editor.body = body.into();
        open_body_tab(&ctx);
        ctx.memory_mut(|m| m.request_focus(Id::unique(BODY_ID)));
        frame(&ctx, &mut s, vec![]);
        // Đặt con trỏ ở dòng "b".
        let at = body.find("\"b\"").unwrap();
        let mut st = egui::text_edit::TextEditState::load(&ctx, Id::unique(BODY_ID)).unwrap();
        st.cursor
            .set_char_range(Some(egui::text::CCursorRange::one(CCursor::new(at))));
        st.store(&ctx, Id::unique(BODY_ID));

        let ctrl_slash = || vec![key(Key::Slash, egui::Modifiers::COMMAND)];
        frame(&ctx, &mut s, ctrl_slash());
        let commented = "{\n  \"a\": 1,\n  // \"b\": 2\n}";
        assert_eq!(s.editor.body, commented);
        let spec = &s.collection.request(id).unwrap().spec;
        assert_eq!(spec.body.as_deref(), Some(commented), "lưu cả comment");
        assert_eq!(
            rest_tool_core::prepare::payload(spec),
            rest_tool_core::prepare::Payload::Raw("{\n  \"a\": 1\n  \n}".into()),
            "gửi đi không có dòng comment, không thừa dấu phẩy"
        );
        // Rời ô: không tự định dạng (sẽ làm mất comment).
        ctx.memory_mut(|m| m.surrender_focus(Id::unique(BODY_ID)));
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.editor.body, commented);

        // Quay lại ô, con trỏ vẫn ở dòng "b": bấm lần nữa bỏ comment.
        ctx.memory_mut(|m| m.request_focus(Id::unique(BODY_ID)));
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, ctrl_slash());
        assert_eq!(s.editor.body, body);
    }

    /// Task 026: nút + trên thanh tab tạo request mới ở gốc (tên không trùng), mở tab, focus ô URL.
    /// Chưa mở tab nào thì thanh tab vẫn có nút +.
    #[test]
    fn plus_button_on_tab_bar_adds_and_opens_request() {
        let ctx = egui::Context::default();
        let mut s = sample();
        assert!(s.tabs.is_empty());
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![]);
        let plus = ctx.read_response(Id::unique(TAB_ADD_ID)).unwrap().rect;
        click_at(&ctx, &mut s, plus.center());
        let first = s.collection.find_by_path(&["Request mới"]).unwrap();
        assert_eq!(s.selected, Some(first));
        assert_eq!(s.tabs, [first]);
        assert!(s.dirty);
        frame(&ctx, &mut s, vec![]);
        assert!(
            ctx.memory(|m| m.has_focus(Id::unique(URL_ID))),
            "gõ URL ngay"
        );

        let plus = ctx.read_response(Id::unique(TAB_ADD_ID)).unwrap().rect;
        click_at(&ctx, &mut s, plus.center());
        let second = s.collection.find_by_path(&["Request mới 2"]).unwrap();
        assert_eq!(s.tabs, [first, second]);
        assert_eq!(s.selected, Some(second));
    }

    fn open_tab(ctx: &egui::Context, tab: EditorTab) {
        ctx.data_mut(|d| d.insert_temp(Id::unique("editor-tab"), tab));
    }

    #[test]
    fn typing_bearer_token_in_auth_tab_saves_auth() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.auth = AuthMode::Bearer;
        open_tab(&ctx, EditorTab::Auth);
        ctx.memory_mut(|m| m.request_focus(Id::unique(TOKEN_ID)));
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![Event::Text("eyJ.abc.def".into())]);
        assert_eq!(
            s.collection.request(id).unwrap().spec.auth,
            Some(rest_tool_core::Auth::Bearer {
                token: "eyJ.abc.def".into()
            })
        );
        assert!(s.dirty);
        // Tab Headers hiện header tự động.
        open_tab(&ctx, EditorTab::Headers);
        frame(&ctx, &mut s, vec![]);
        assert_eq!(
            s.editor.auto_headers(),
            vec![Header::new("Authorization", "Bearer eyJ.abc.def")]
        );
    }

    #[test]
    fn params_tab_renders_on_and_off_rows_without_changing_request() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.url = "http://h/p?a=1&id={{id}}#f".into();
        s.commit_editor();
        s.dirty = false;
        s.editor.off_params = vec![crate::query::Off {
            pos: 1,
            param: crate::query::Param {
                name: "b".into(),
                value: "2".into(),
                eq: true,
            },
        }];
        open_tab(&ctx, EditorTab::Params);
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![]);
        // Vẽ không làm đổi URL / param tắt, không đánh dấu collection đã sửa.
        assert_eq!(s.editor.url, "http://h/p?a=1&id={{id}}#f");
        assert_eq!(s.editor.off_params.len(), 1);
        assert_eq!(
            s.collection.request(id).unwrap().spec.url,
            "http://h/p?a=1&id={{id}}#f"
        );
        assert!(!s.dirty);
    }

    #[test]
    fn every_body_kind_and_auth_mode_renders() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(id);
        s.editor.form = vec![
            FormRow {
                enabled: true,
                name: "a".into(),
                value: "1".into(),
                file: false,
            },
            FormRow {
                enabled: true,
                name: "f".into(),
                value: "C:/x.png".into(),
                file: true,
            },
        ];
        s.editor.headers.push(HeaderRow {
            enabled: true,
            name: "Authorization".into(),
            value: "Basic x".into(),
        });
        for mode in [AuthMode::None, AuthMode::Bearer] {
            s.editor.auth = mode;
            open_tab(&ctx, EditorTab::Auth);
            frame(&ctx, &mut s, vec![]);
        }
        for kind in BodyKind::ALL {
            s.editor.body_kind = kind;
            for tab in [EditorTab::Body, EditorTab::Headers] {
                open_tab(&ctx, tab);
                frame(&ctx, &mut s, vec![]);
            }
        }
    }

    #[test]
    fn ctrl_f_without_response_does_nothing() {
        let ctx = egui::Context::default();
        let mut s = sample();
        frame(&ctx, &mut s, vec![key(Key::F, egui::Modifiers::COMMAND)]);
        assert!(!s.search.open);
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
        assert_eq!(
            s.editor.body, "{\n  \"a\": 1\n}",
            "body JSON được định dạng tự động"
        );
        assert_eq!(s.collection.request(id).unwrap().spec.url, "http://h/new");
    }

    fn missing_glyphs(ctx: &egui::Context, family: FontFamily) -> String {
        let font = FontId::new(14.0, family);
        crate::fonts::VIETNAMESE_SAMPLE
            .chars()
            .filter(|c| !c.is_whitespace() && !ctx.fonts_mut(|f| f.has_glyph(&font, *c)))
            .collect()
    }

    #[test]
    fn clicking_settings_icon_opens_dialog_with_current_settings() {
        let ctx = egui::Context::default();
        let mut s = sample();
        s.settings.proxy = ProxySettings::custom("http://p:8080");
        frame(&ctx, &mut s, vec![]);
        // Nút bánh răng nằm trên thanh trên cùng, góc phải; bấm vào giữa nút.
        let rect = ctx
            .read_response(Id::unique(SETTINGS_BUTTON_ID))
            .expect("không thấy nút cài đặt")
            .rect;
        assert!(rect.min.y < 40.0 && rect.max.x > 1100.0, "{rect:?}");
        let pos = rect.center();
        let press = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &mut s, vec![Event::PointerMoved(pos)]);
        frame(&ctx, &mut s, vec![press(true), press(false)]);
        assert_eq!(s.dialog, Some(Dialog::Settings(s.settings.clone())));

        // Mỗi chế độ vẽ được, hộp thoại còn mở khi chưa bấm OK.
        for mode in [ProxyMode::Off, ProxyMode::Custom, ProxyMode::Auto] {
            let mut d = s.settings.clone();
            d.proxy.mode = mode;
            s.dialog = Some(Dialog::Settings(d.clone()));
            frame(&ctx, &mut s, vec![]);
            assert_eq!(s.dialog, Some(Dialog::Settings(d)));
        }
    }

    /// Vẽ một khung, trả về (chữ, khung) của mọi đoạn chữ đã vẽ.
    fn frame_texts(
        ctx: &egui::Context,
        s: &mut AppState,
        events: Vec<Event>,
    ) -> Vec<(String, Rect)> {
        fn walk(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
            match shape {
                egui::Shape::Text(t) => {
                    out.push((t.galley.text().to_string(), t.visual_bounding_rect()))
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| draw(ui, s));
        let mut texts = Vec::new();
        for c in &out.shapes {
            walk(&c.shape, &mut texts);
        }
        out.drop_without_applying_deltas();
        texts
    }

    /// Task 027: ô "Bỏ qua" và ô tick đi thẳng host nội bộ có ở cả Tự phát hiện lẫn Tuỳ chỉnh;
    /// bấm ô tick thì bản nháp đổi `direct_internal`.
    #[test]
    fn proxy_settings_show_bypass_and_direct_internal_toggle() {
        let ctx = egui::Context::default();
        let mut s = sample();
        for mode in [ProxyMode::Auto, ProxyMode::Custom] {
            let mut d = s.settings.clone();
            d.proxy.mode = mode;
            d.proxy.direct_internal = true;
            s.dialog = Some(Dialog::Settings(d));
            frame_texts(&ctx, &mut s, vec![]);
            let texts = frame_texts(&ctx, &mut s, vec![]);
            assert!(texts.iter().any(|(t, _)| t == "Bỏ qua"), "{mode:?}");
            let (_, rect) = texts
                .iter()
                .find(|(t, _)| t == PROXY_DIRECT_LABEL)
                .unwrap_or_else(|| panic!("{mode:?}: không thấy ô tick"))
                .clone();
            let pos = rect.center();
            let press = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame_texts(&ctx, &mut s, vec![Event::PointerMoved(pos)]);
            frame_texts(&ctx, &mut s, vec![press(true), press(false)]);
            let Some(Dialog::Settings(d)) = &s.dialog else {
                panic!("hộp thoại phải còn mở")
            };
            assert!(!d.proxy.direct_internal, "{mode:?}: bấm ô tick phải tắt");
        }
        // Chế độ Tắt không có ô tick.
        let mut d = s.settings.clone();
        d.proxy.mode = ProxyMode::Off;
        s.dialog = Some(Dialog::Settings(d));
        let texts = frame_texts(&ctx, &mut s, vec![]);
        assert!(!texts.iter().any(|(t, _)| t == PROXY_DIRECT_LABEL));
    }

    /// Import/Export/cURL nằm trong Cài đặt: chọn thì Cài đặt nhường chỗ cho hộp thoại tương ứng.
    /// (Không thử đổi giao diện ở đây vì nó ghi file cấu hình thật của người dùng.)
    #[test]
    fn settings_dialog_opens_import_export_and_curl() {
        let ctx = egui::Context::default();
        let mut s = sample();
        for dark in [false, true] {
            s.dark_mode = dark;
            s.dialog = Some(Dialog::Settings(s.settings.clone()));
            frame(&ctx, &mut s, vec![]);
            assert!(
                matches!(s.dialog, Some(Dialog::Settings(_))),
                "vẽ được, còn mở"
            );
        }
        assert_eq!(
            settings_action(&ctx, &mut s, SettingsAction::Import),
            Some(Dialog::ImportCollection {
                path: String::new(),
                format: None
            })
        );
        assert!(matches!(
            settings_action(&ctx, &mut s, SettingsAction::Export),
            Some(Dialog::ExportCollection {
                format: Format::Xml,
                ..
            })
        ));
        assert_eq!(
            settings_action(&ctx, &mut s, SettingsAction::ImportCurl),
            Some(Dialog::ImportCurl {
                text: String::new()
            })
        );
    }

    /// Không lặp thông tin: không vẽ tên app (đã có trên thanh tiêu đề cửa sổ) và tên file; tên
    /// collection chỉ hiện một lần (đầu cột trái); không có nhãn "chưa lưu" (nút Lưu đổi màu).
    #[test]
    fn no_duplicate_app_or_collection_name() {
        let ctx = egui::Context::default();
        let mut s = sample();
        s.dirty = true;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| draw(ui, &mut s));
        fn texts(sh: &egui::epaint::Shape, out: &mut Vec<String>) {
            match sh {
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
                _ => {}
            }
        }
        let mut all = Vec::new();
        out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        out.drop_without_applying_deltas();
        let count = |needle: &str| all.iter().filter(|t| t.contains(needle)).count();
        assert_eq!(count("rest-tool"), 0, "{all:?}");
        assert_eq!(count("x.json"), 0, "tên file chỉ trong tooltip");
        assert_eq!(count("● chưa lưu"), 0);
        assert_eq!(
            count("MẪU"),
            1,
            "tên collection một lần, đầu cột trái: {all:?}"
        );
    }

    /// Chữ đã vẽ trong một khung hình, kèm vị trí (góc trên trái) của từng chữ.
    fn drawn_texts(ctx: &egui::Context, s: &mut AppState) -> Vec<(String, egui::Pos2)> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| draw(ui, s));
        fn go(sh: &egui::epaint::Shape, out: &mut Vec<(String, egui::Pos2)>) {
            match sh {
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| go(s, out)),
                egui::epaint::Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos)),
                _ => {}
            }
        }
        let mut all = Vec::new();
        out.shapes.iter().for_each(|c| go(&c.shape, &mut all));
        out.drop_without_applying_deltas();
        all
    }

    /// Task 023: thanh tab hiện các request đã mở; bấm tab thì chuyển và kết quả cũ còn nguyên;
    /// bấm × thì đóng tab. Chưa mở request nào thì không có thanh tab.
    #[test]
    fn tab_bar_switches_keeps_result_and_closes() {
        let ctx = egui::Context::default();
        let mut s = sample();
        assert!(
            !drawn_texts(&ctx, &mut s).iter().any(|(t, _)| t == "×"),
            "chưa có tab"
        );
        let list = s
            .collection
            .find_by_path(&["Người dùng", "Danh sách"])
            .unwrap();
        let ping = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(list);
        s.send();
        let (job, _) = s.outbox.remove(0);
        s.receive(
            job,
            Ok(ResponseData {
                status: 200,
                headers: vec![],
                body: "xin chào".into(),
                size_bytes: 9,
                elapsed_ms: 1,
                image: None,
            }),
        );
        s.select(ping);
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.tabs, [list, ping]);

        // Bấm vào tên tab "Danh sách" trên thanh tab (ngay bên trái nút × của nó).
        let close_list = ctx.read_response(tab_close_id(list)).unwrap().rect;
        click_at(&ctx, &mut s, close_list.left_center() - vec2(30.0, 0.0));
        assert_eq!(s.selected, Some(list));
        let ResponseState::Done(v) = &s.response else {
            panic!("mất kết quả khi quay lại tab: {:?}", s.response)
        };
        assert_eq!(v.body, "xin chào");

        // Bấm × của tab Ping: đóng, tab đang xem không đổi.
        frame(&ctx, &mut s, vec![]);
        let close_ping = ctx.read_response(tab_close_id(ping)).unwrap().rect;
        click_at(&ctx, &mut s, close_ping.center());
        assert_eq!(s.tabs, [list]);
        assert_eq!(s.selected, Some(list));
    }

    /// Task 023 (góp ý): nhiều tab thì không có thanh trượt mà có nút mũi tên ở cuối thanh, nằm trọn
    /// trong cửa sổ; menu của nó liệt kê mọi tab (bấm để chuyển) và đóng được tất cả tab.
    #[test]
    fn tab_menu_arrow_lists_tabs_and_closes_all() {
        let ctx = egui::Context::default();
        let mut s = sample();
        for i in 0..crate::state::MAX_TABS {
            let id = s
                .collection
                .add_request(
                    None,
                    format!("Request có tên khá dài số {i}"),
                    RequestSpec::get(format!("http://h/{i}")),
                )
                .unwrap();
            s.select(id);
        }
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![]);
        let arrow = ctx.read_response(Id::unique(TAB_MENU_ID)).unwrap().rect;
        assert!(arrow.max.x <= 1200.0 && arrow.min.y < 80.0, "{arrow:?}");

        // Mở menu, chọn tab đầu (đã bị cuộn khỏi tầm nhìn).
        click_at(&ctx, &mut s, arrow.center());
        let first = s.tabs[0];
        let texts = drawn_texts(&ctx, &mut s);
        let (_, at) = texts
            .iter()
            .find(|(t, _)| t.ends_with("Request có tên khá dài số 0"))
            .expect("menu phải liệt kê tab");
        click_at(&ctx, &mut s, *at + vec2(4.0, 6.0));
        assert_eq!(s.selected, Some(first));

        // Mở lại menu, đóng tất cả.
        click_at(&ctx, &mut s, arrow.center());
        let texts = drawn_texts(&ctx, &mut s);
        let (_, at) = texts
            .iter()
            .find(|(t, _)| t == "Đóng tất cả tab")
            .expect("thiếu Đóng tất cả tab");
        click_at(&ctx, &mut s, *at + vec2(4.0, 6.0));
        assert!(s.tabs.is_empty());
        assert_eq!(s.selected, None);
        let texts = drawn_texts(&ctx, &mut s);
        let n = texts
            .iter()
            .filter(|(t, _)| t == "Request có tên khá dài số 9")
            .count();
        assert_eq!(n, 1, "chỉ còn trong cây, không còn tab: {texts:?}");
    }

    /// Task 023: gõ vào ô tìm thì cột trái chỉ còn request có URL khớp (kèm URL); bấm để mở.
    #[test]
    fn request_filter_lists_matching_urls_and_opens_on_click() {
        let ctx = egui::Context::default();
        let mut s = sample();
        let texts = drawn_texts(&ctx, &mut s);
        assert!(texts.iter().any(|(t, _)| t == "Người dùng"), "cây thư mục");

        s.request_filter = "H/P".into();
        let texts = drawn_texts(&ctx, &mut s);
        assert!(
            !texts.iter().any(|(t, _)| t == "Người dùng"),
            "cây bị thay bằng kết quả: {texts:?}"
        );
        let (_, at) = texts
            .iter()
            .find(|(t, _)| t == "Ping")
            .expect("thiếu request khớp");
        assert!(texts.iter().any(|(t, _)| t == "http://h/p"), "{texts:?}");
        click_at(&ctx, &mut s, *at + vec2(4.0, 6.0));
        let ping = s.collection.find_by_path(&["Ping"]).unwrap();
        assert_eq!(s.selected, Some(ping));

        s.request_filter = "không-có".into();
        let texts = drawn_texts(&ctx, &mut s);
        assert!(texts.iter().any(|(t, _)| t.starts_with("Không có request")));
    }

    /// Thanh trên cùng gọn: ở cửa sổ hẹp (900 px) các nút vẫn nằm trọn trong cửa sổ và không đè lên
    /// tên collection.
    #[test]
    fn top_bar_fits_narrow_window() {
        let ctx = egui::Context::default();
        let mut s = sample();
        s.dirty = true;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
            ..Default::default()
        };
        ctx.run_ui(input, |ui| draw(ui, &mut s))
            .drop_without_applying_deltas();
        let gear = ctx
            .read_response(Id::unique(SETTINGS_BUTTON_ID))
            .expect("không thấy nút cài đặt")
            .rect;
        assert!(gear.max.x <= 900.0 && gear.min.y < 40.0, "{gear:?}");
    }

    #[test]
    fn confirm_invalid_custom_proxy_keeps_dialog_open() {
        let mut s = sample();
        let before = s.settings.clone();
        let d = crate::state::Settings {
            proxy: ProxySettings::custom(""),
        };
        let kept = confirm(&mut s, Dialog::Settings(d.clone()));
        assert_eq!(kept, Some(Dialog::Settings(d)));
        assert_eq!(s.settings, before, "không áp dụng cấu hình sai");
        assert!(s.status.as_ref().is_some_and(|st| st.is_error));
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

    #[test]
    fn socketio_request_shows_its_tab_connects_with_ctrl_enter_and_renders_log() {
        use rest_tool_core::{SOCKET_IO, SioCommand, SioEvent, SocketIoSpec};

        let ctx = egui::Context::default();
        let mut s = sample();
        let id = s
            .collection
            .add_request(
                None,
                "Chat",
                RequestSpec {
                    method: SOCKET_IO.into(),
                    url: "http://h:1".into(),
                    socketio: Some(Box::new(SocketIoSpec {
                        event: "say".into(),
                        auth: "[sai]".into(),
                        ..Default::default()
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
        s.select(id);
        frame(&ctx, &mut s, vec![]);
        let tab = ctx.data(|d| d.get_temp::<EditorTab>(Id::unique(SIO_TAB_ID)));
        assert_eq!(tab, Some(EditorTab::SocketIo));

        frame(
            &ctx,
            &mut s,
            vec![key(Key::Enter, egui::Modifiers::COMMAND)],
        );
        let Some(SioOut::Connect(conn, _)) = s.sio_outbox.pop() else {
            panic!("Ctrl+Enter phải kết nối: {:?}", s.sio_outbox)
        };
        assert!(s.outbox.is_empty(), "không gửi HTTP");
        frame(&ctx, &mut s, vec![]);

        s.receive_sio(
            conn,
            SioEvent::Connected {
                namespace: "/".into(),
                sid: "x".into(),
            },
        );
        s.receive_sio(
            conn,
            SioEvent::Event {
                name: "news".into(),
                args: vec![r#"{"a":[1,2]}"#.into(), "\"chữ\"".into()],
                ack_id: Some(3),
            },
        );
        s.receive_sio(conn, SioEvent::Notice("bỏ qua packet binary".into()));
        frame(&ctx, &mut s, vec![]);

        // Mở rộng một dòng, lọc, tìm; vẽ mọi tab của Socket.IO (Arg JSON sai, danh sách event).
        s.sio.log.back_mut().unwrap().expanded = true;
        let news = s.sio.log.iter().position(|l| l.title == "news").unwrap();
        s.sio.log[news].expanded = true;
        frame(&ctx, &mut s, vec![]);
        s.sio.filter = crate::state::SioFilter::Sent;
        frame(&ctx, &mut s, vec![]);
        s.sio.filter = crate::state::SioFilter::All;
        s.sio.search = "chữ".into();
        frame(&ctx, &mut s, vec![]);
        s.sio.search.clear();
        s.editor.sio.args = vec![SioArg::json("{sai"), SioArg::text("x")];
        s.editor.sio.listen = vec![SioListen::new("news")];
        for t in [
            EditorTab::SocketIo,
            EditorTab::Headers,
            EditorTab::Auth,
            EditorTab::SioSettings,
            EditorTab::SioEvents,
        ] {
            ctx.data_mut(|d| d.insert_temp(Id::unique(SIO_TAB_ID), t));
            frame(&ctx, &mut s, vec![]);
        }
        ctx.data_mut(|d| d.insert_temp(Id::unique(SIO_TAB_ID), EditorTab::SocketIo));
        s.editor.sio.args.clear();
        frame(&ctx, &mut s, vec![]);

        // Đã kết nối: Ctrl+Enter emit.
        frame(
            &ctx,
            &mut s,
            vec![key(Key::Enter, egui::Modifiers::COMMAND)],
        );
        assert_eq!(
            s.sio_outbox.pop(),
            Some(SioOut::Command(
                conn,
                SioCommand::Emit {
                    event: "say".into(),
                    args: vec![],
                    ack: false
                }
            ))
        );
        s.receive_sio(conn, SioEvent::Closed("server ngắt namespace".into()));
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.sio.conn, None);

        // Tab của HTTP không bị ảnh hưởng: chọn request HTTP vẫn vẽ bình thường.
        let ping = s.collection.find_by_path(&["Ping"]).unwrap();
        s.select(ping);
        frame(&ctx, &mut s, vec![]);
    }
}
