//! Biến `{{tên}}` trong ô nhập: tô màu + gạch chân (có giá trị: màu nhấn, thiếu: đỏ),
//! và giữ Ctrl + rê chuột lên biến để mở popup xem/sửa giá trị.
//!
//! RAM: chỉ dùng layouter riêng khi ô có `{{`; vị trí biến tính lại lúc vẽ (không lưu),
//! biến được mượn từ collection, không sao chép.

use eframe::egui::{
    self, Color32, CursorIcon, Frame, Id, Key, Margin, Order, Pos2, RichText, Stroke, TextEdit, Ui,
    text::{CCursor, LayoutJob, TextFormat},
    text_edit::TextEditOutput,
};
use rest_tool_core::{Variable, env};

use crate::state::{AppState, Dialog, EnvDraft, VarPopup};
use crate::theme::Palette;

/// Một chỗ dùng biến trong văn bản (vị trí byte, gồm cả ngoặc).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VarSpan {
    pub start: usize,
    pub end: usize,
    /// Môi trường đang dùng có biến này (đang bật).
    pub defined: bool,
}

pub fn spans(text: &str, vars: &[Variable]) -> Vec<VarSpan> {
    let mut out = Vec::new();
    if text.contains("{{") {
        env::for_each_ref(text, |start, end, name| {
            out.push(VarSpan {
                start,
                end,
                defined: env::lookup(vars, name).is_some(),
            });
        });
    }
    out
}

/// Màu biến: có giá trị → màu nhấn, thiếu → màu lỗi.
pub fn color(p: &Palette, defined: bool) -> Color32 {
    if defined { p.accent } else { p.error }
}

/// Ghi `text[s..e]` vào `job` với định dạng `base`; phần nằm trong biến đổi màu và gạch chân.
/// `spans` sắp theo vị trí; gọi nhiều lần với các đoạn tăng dần.
pub fn append(
    job: &mut LayoutJob,
    text: &str,
    s: usize,
    e: usize,
    base: &TextFormat,
    spans: &[VarSpan],
    p: &Palette,
) {
    let mut pos = s;
    let first = spans.partition_point(|v| v.end <= s);
    for v in &spans[first..] {
        if v.start >= e || pos >= e {
            break;
        }
        if v.start > pos {
            job.append(&text[pos..v.start], 0.0, base.clone());
            pos = v.start;
        }
        let end = v.end.min(e);
        let c = color(p, v.defined);
        let f = TextFormat {
            color: c,
            underline: Stroke::new(1.0, c),
            ..base.clone()
        };
        job.append(&text[pos..end], 0.0, f);
        pos = end;
    }
    if pos < e {
        job.append(&text[pos..e], 0.0, base.clone());
    }
}

/// Layout cho ô nhập thường có biến. Màu chữ `PLACEHOLDER`: TextEdit tự thay bằng màu mặc định
/// của nó, nên ô trông y như cũ ngoài phần biến.
fn job(
    ui: &Ui,
    text: &str,
    wrap: f32,
    multiline: bool,
    mono: bool,
    vars: &[Variable],
) -> LayoutJob {
    let style = if mono {
        egui::TextStyle::Monospace
    } else {
        egui::TextStyle::Body
    };
    let base = TextFormat::simple(style.resolve(ui.style()), Color32::PLACEHOLDER);
    let mut job = LayoutJob::default();
    if multiline {
        job.wrap.max_width = wrap;
    } else {
        job.break_on_newline = false;
    }
    job.keep_trailing_whitespace = true;
    let sp = spans(text, vars);
    append(&mut job, text, 0, text.len(), &base, &sp, &Palette::of(ui));
    job
}

/// Biến đang được Ctrl + rê chuột.
#[derive(Debug, Clone, PartialEq)]
pub struct VarHit {
    pub name: String,
    /// Góc dưới-trái của biến trên màn hình (chỗ đặt popup).
    pub anchor: Pos2,
}

/// Cấu hình ô nhập cho [`show`].
pub struct Field<'h> {
    pub id: Option<Id>,
    pub hint: &'h str,
    pub width: f32,
    pub margin: Option<Margin>,
    /// 0 = một dòng; > 0 = nhiều dòng với số dòng tối thiểu này.
    pub rows: usize,
    pub mono: bool,
}

impl<'h> Field<'h> {
    pub fn line(hint: &'h str, width: f32) -> Self {
        Self {
            id: None,
            hint,
            width,
            margin: None,
            rows: 0,
            mono: false,
        }
    }
}

/// Vẽ ô nhập có tô biến. Ctrl + rê chuột lên biến thì ghi vào `hit`.
/// Ô không có `{{` dùng layout mặc định của egui (không tốn thêm gì).
pub fn show(
    ui: &mut Ui,
    text: &mut String,
    f: Field,
    vars: &[Variable],
    hit: &mut Option<VarHit>,
) -> egui::Response {
    let multiline = f.rows > 0;
    let mono = f.mono;
    let has_vars = text.contains("{{");
    let mut layouter = move |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        ui.painter()
            .layout_job(job(ui, buf.as_str(), wrap, multiline, mono, vars))
    };
    let mut te = if multiline {
        TextEdit::multiline(text).desired_rows(f.rows)
    } else {
        TextEdit::singleline(text)
    }
    .hint_text(f.hint)
    .desired_width(f.width);
    // Id cố định trước khi vẽ để gợi ý biến (task 028) lấy phím ↑/↓/Enter trước ô text.
    let id = f.id.unwrap_or_else(|| ui.next_auto_id());
    te = te.id(id);
    if let Some(m) = f.margin {
        te = te.margin(m);
    }
    if mono {
        te = te.font(egui::TextStyle::Monospace);
    }
    if has_vars {
        te = te.layouter(&mut layouter);
    }
    let nav = crate::suggest::before(ui, id);
    let focused_before = ui.memory(|m| m.has_focus(id));
    let out = te.show(ui);
    if has_vars && let Some(h) = hit_test(ui, &out) {
        *hit = Some(h);
    }
    let mut response = out.response.response.clone();
    if crate::suggest::after(ui, id, &out, text, vars, nav, focused_before) {
        response.mark_changed();
    }
    response
}

/// Ctrl đang giữ và chuột nằm trên một biến của ô này?
pub fn hit_test(ui: &Ui, out: &TextEditOutput) -> Option<VarHit> {
    let response = &out.response.response;
    if !response.hovered() || !ui.input(|i| i.modifiers.command) {
        return None;
    }
    let pointer = ui.input(|i| i.pointer.hover_pos())?;
    let hit = find_at(&out.galley, out.galley_pos, pointer)?;
    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    Some(hit)
}

/// Tìm biến dưới điểm `pointer` trong `galley` vẽ tại `origin`.
pub fn find_at(galley: &egui::Galley, origin: Pos2, pointer: Pos2) -> Option<VarHit> {
    let text = galley.text();
    let mut found = None;
    env::for_each_ref(text, |start, end, name| {
        if found.is_some() {
            return;
        }
        let c0 = CCursor::new(text[..start].chars().count());
        let c1 = CCursor::new(c0.index + text[start..end].chars().count());
        let rect = galley
            .pos_from_cursor(c0)
            .union(galley.pos_from_cursor(c1))
            .translate(origin.to_vec2());
        // Biến bị ngắt dòng: hai đầu khác hàng, dùng vị trí ký tự thay cho hình chữ nhật.
        let same_row =
            (galley.pos_from_cursor(c0).min.y - galley.pos_from_cursor(c1).min.y).abs() < 1.0;
        let inside = if same_row {
            rect.contains(pointer)
        } else {
            let at = galley.cursor_from_pos(pointer - origin).index;
            (c0.index..c1.index).contains(&at)
        };
        if inside {
            found = Some(VarHit {
                name: name.to_string(),
                anchor: rect.left_bottom(),
            });
        }
    });
    found
}

/// Mở (hoặc chuyển) popup cho biến vừa Ctrl + rê chuột.
pub fn open_popup(s: &mut AppState, hit: Option<VarHit>) {
    if let Some(h) = hit {
        let pos = (h.anchor.x, h.anchor.y + 4.0);
        if s.var_popup.as_ref().is_none_or(|p| p.name != h.name) {
            s.var_popup = Some(VarPopup { name: h.name, pos });
        }
    }
}

pub const POPUP_VALUE_ID: &str = "var-popup-value";

/// Popup xem/sửa biến. Đóng bằng Esc, nút ×, hoặc bấm ra ngoài.
pub fn popup(ctx: &egui::Context, s: &mut AppState) {
    let Some(VarPopup { name, pos }) = s.var_popup.clone() else {
        return;
    };
    let mut close = false;
    let area = egui::Area::new(Id::unique("var-popup"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(pos.0, pos.1))
        .show(ctx, |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                let p = Palette::of(ui);
                ui.set_max_width(380.0);
                ui.horizontal(|ui| {
                    let defined = env::lookup(s.collection.variables(), &name).is_some();
                    ui.label(
                        RichText::new(format!("{{{{{name}}}}}"))
                            .monospace()
                            .strong()
                            .color(color(&p, defined)),
                    );
                    if ui.small_button("×").on_hover_text("Đóng (Esc)").clicked() {
                        close = true;
                    }
                });
                let Some(env_name) = s.collection.active_environment().map(|e| e.name.clone())
                else {
                    ui.label(RichText::new("Chưa chọn môi trường.").color(p.warn));
                    if ui.button("Mở Biến…").clicked() {
                        s.dialog = Some(Dialog::Environments(EnvDraft::of(&s.collection)));
                        close = true;
                    }
                    return;
                };
                ui.label(
                    RichText::new(format!("Môi trường: {env_name}"))
                        .color(p.weak)
                        .small(),
                );
                match s.active_variable_mut(&name) {
                    Some(var) => {
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(
                                    TextEdit::singleline(&mut var.value)
                                        .id(Id::unique(POPUP_VALUE_ID))
                                        .hint_text("Giá trị")
                                        .desired_width(300.0),
                                )
                                .changed();
                        });
                        if !var.enabled {
                            ui.label(
                                RichText::new("Biến đang tắt: request sẽ coi như thiếu biến.")
                                    .color(p.warn)
                                    .small(),
                            );
                            changed |= ui.checkbox(&mut var.enabled, "Bật biến").changed();
                        }
                        if changed {
                            s.dirty = true;
                        }
                    }
                    None => {
                        ui.label(
                            RichText::new(format!("Môi trường {env_name} chưa có biến này."))
                                .color(p.error),
                        );
                        if ui.button("Thêm biến").clicked() {
                            s.add_active_variable(&name);
                            ui.memory_mut(|m| m.request_focus(Id::unique(POPUP_VALUE_ID)));
                        }
                    }
                }
                ui.label(
                    RichText::new("Esc hoặc bấm ra ngoài để đóng")
                        .color(p.weak)
                        .small(),
                );
            });
        });
    // Ctrl + bấm (lên biến khác) là "mở", không đóng popup.
    let ctrl = ctx.input(|i| i.modifiers.command);
    if close
        || ctx.input(|i| i.key_pressed(Key::Escape))
        || (area.response.clicked_elsewhere() && !ctrl)
    {
        s.var_popup = None;
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::FontId;

    use super::*;
    use crate::theme::LIGHT;

    fn vars() -> Vec<Variable> {
        vec![Variable::new("host", "http://h")]
    }

    #[test]
    fn spans_mark_defined_and_missing_variables() {
        let sp = spans("{{host}}/a/{{ id }}", &vars());
        assert_eq!(
            sp,
            [
                VarSpan {
                    start: 0,
                    end: 8,
                    defined: true
                },
                VarSpan {
                    start: 11,
                    end: 19,
                    defined: false
                },
            ]
        );
        assert!(spans("không có biến", &vars()).is_empty());
    }

    #[test]
    fn append_colors_and_underlines_only_variable_parts() {
        let text = "{{host}}/a/{{id}}";
        let sp = spans(text, &vars());
        let base = TextFormat::simple(FontId::monospace(12.0), Color32::PLACEHOLDER);
        let mut job = LayoutJob::default();
        // Gọi theo hai đoạn cắt ngang giữa biến thứ nhất, như code_job làm với token JSON.
        append(&mut job, text, 0, 4, &base, &sp, &LIGHT);
        append(&mut job, text, 4, text.len(), &base, &sp, &LIGHT);
        let parts: Vec<(&str, Color32, bool)> = job
            .sections
            .iter()
            .map(|s| {
                (
                    &job.text[s.byte_range.start.0..s.byte_range.end.0],
                    s.format.color,
                    s.format.underline.width > 0.0,
                )
            })
            .collect();
        assert_eq!(
            parts,
            [
                // Hai nửa cùng định dạng được LayoutJob gộp lại.
                ("{{host}}", LIGHT.accent, true),
                ("/a/", Color32::PLACEHOLDER, false),
                ("{{id}}", LIGHT.error, true),
            ]
        );
    }
}
