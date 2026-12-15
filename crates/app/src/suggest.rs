//! Gợi ý biến khi gõ (task 028): con trỏ đứng sau `{{` + vài ký tự tên thì hiện danh sách biến của
//! môi trường đang dùng, lọc theo phần đã gõ, cập nhật mỗi phím. ↑/↓ chọn, Enter/Tab chèn `{{tên}}`,
//! Esc đóng, bấm chuột vào dòng để chèn.
//!
//! RAM: danh sách lọc tính lại mỗi khung hình khi popup mở (chỉ số, tối đa `MAX` phần tử), không lưu;
//! giữa các khung hình chỉ giữ `State` (vài số) trong bộ nhớ tạm của egui.

use eframe::egui::{
    self, Frame, Id, Key, Modifiers, Order, RichText, Ui,
    text::{CCursor, CCursorRange},
    text_edit::{TextEditOutput, TextEditState},
};
use rest_tool_core::Variable;

use crate::theme::Palette;

/// Số dòng gợi ý tối đa.
pub const MAX: usize = 10;
/// Id vùng popup (test dùng để tìm vị trí).
pub const POPUP_ID: &str = "var-suggest-popup";
const STATE_ID: &str = "var-suggest";

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '$')
}

/// Con trỏ ở byte `cursor` đang gõ tên biến? Trả vị trí `{{` và phần tên đã gõ (có thể rỗng).
pub fn partial(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let open = before.rfind("{{")?;
    let q = before[open + 2..].trim_start_matches(' ');
    (q.len() <= 64 && q.chars().all(name_char)).then_some((open, q))
}

/// Chỉ số các biến khớp `q` (không phân biệt hoa thường): khớp đầu tên trước, rồi chứa `q`.
/// Tên trùng chỉ lấy một. Tối đa `MAX`.
pub fn matches(vars: &[Variable], q: &str) -> Vec<usize> {
    let q = q.to_lowercase();
    let mut prefix = Vec::new();
    let mut inside = Vec::new();
    for (i, v) in vars.iter().enumerate() {
        if v.name.is_empty() || vars[..i].iter().any(|o| o.name == v.name) {
            continue;
        }
        let n = v.name.to_lowercase();
        if n.starts_with(&q) {
            prefix.push(i);
        } else if n.contains(&q) {
            inside.push(i);
        }
    }
    prefix.extend(inside);
    prefix.truncate(MAX);
    prefix
}

/// Thay `{{phần-đã-gõ` (từ `open` tới con trỏ `cursor`; nếu ngay sau là phần còn lại của tên rồi `}}`
/// thì thay luôn phần đó) bằng `{{name}}`. Trả vị trí con trỏ mới (chỉ số ký tự, sau `}}`).
pub fn insert(text: &mut String, open: usize, cursor: usize, name: &str) -> usize {
    let rest = &text[cursor..];
    let n = rest.len() - rest.trim_start_matches(|c| name_char(c) || c == ' ').len();
    let end = if rest[n..].starts_with("}}") {
        cursor + n + 2
    } else {
        cursor
    };
    let new = format!("{{{{{name}}}}}");
    text.replace_range(open..end, &new);
    text[..open + new.len()].chars().count()
}

#[derive(Clone, Copy, Default)]
struct State {
    /// Ô đang hiện popup (khung hình trước).
    field: Option<Id>,
    sel: usize,
    /// `{{` và độ dài phần đã gõ lúc trước: đổi thì chọn lại dòng đầu.
    open: usize,
    qlen: usize,
    /// Esc đã đóng popup cho `{{` ở vị trí này: không mở lại tới khi gõ ở `{{` khác.
    dismissed: Option<usize>,
}

fn load(ui: &Ui) -> State {
    ui.data(|d| d.get_temp(Id::unique(STATE_ID)))
        .unwrap_or_default()
}

fn store(ui: &Ui, st: State) {
    ui.data_mut(|d| d.insert_temp(Id::unique(STATE_ID), st));
}

/// Phím điều khiển popup, đã lấy khỏi hàng đợi trước khi ô text nhận.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Up,
    Down,
    Accept,
    Close,
}

/// Gọi TRƯỚC khi vẽ ô `id`: popup đang mở cho ô này thì lấy ↑/↓/Enter/Tab/Esc (ô text không nhận).
pub fn before(ui: &mut Ui, id: Id) -> Option<Nav> {
    if load(ui).field != Some(id) || !ui.memory(|m| m.has_focus(id)) {
        return None;
    }
    ui.input_mut(|i| {
        let mut take = |k| i.consume_key(Modifiers::NONE, k);
        if take(Key::ArrowDown) {
            Some(Nav::Down)
        } else if take(Key::ArrowUp) {
            Some(Nav::Up)
        } else if take(Key::Enter) || take(Key::Tab) {
            Some(Nav::Accept)
        } else if take(Key::Escape) {
            Some(Nav::Close)
        } else {
            None
        }
    })
}

/// Gọi SAU khi vẽ ô `id` (`focused_before`: ô có focus trước khi vẽ — bấm chuột vào popup làm ô mất
/// focus ngay trong khung hình đó). Vẽ popup, xử lý chọn; trả true nếu đã chèn biến vào `text`.
pub fn after(
    ui: &mut Ui,
    id: Id,
    out: &TextEditOutput,
    text: &mut String,
    vars: &[Variable],
    nav: Option<Nav>,
    focused_before: bool,
) -> bool {
    let mut st = load(ui);
    let close = |ui: &Ui, mut st: State| {
        if st.field == Some(id) {
            st.field = None;
            store(ui, st);
        }
    };
    let focused = out.response.response.has_focus();
    // Đang bấm chuột (có thể vào popup): ô vừa mất focus nhưng popup phải còn để nhận cú bấm.
    let clicking =
        st.field == Some(id) && ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
    let range = out.cursor_range.or_else(|| out.state.cursor.char_range());
    let Some(range) = range.filter(|_| focused || focused_before || clicking) else {
        close(ui, st);
        return false;
    };
    let c = range.primary.index.0;
    let cursor = text.char_indices().nth(c).map_or(text.len(), |(i, _)| i);
    let Some((open, q)) = partial(text, cursor).filter(|_| range.primary == range.secondary) else {
        close(ui, st);
        return false;
    };
    if st.dismissed.is_some_and(|d| d != open) {
        st.dismissed = None;
    }
    let found = matches(vars, q);
    if found.is_empty() || st.dismissed == Some(open) {
        close(ui, st);
        return false;
    }
    if st.field != Some(id) || st.open != open || st.qlen != q.len() {
        st.sel = 0;
    }
    (st.open, st.qlen) = (open, q.len());
    let n = found.len();
    let mut pick = None;
    match nav {
        Some(Nav::Down) => st.sel = (st.sel + 1) % n,
        Some(Nav::Up) => st.sel = (st.sel + n - 1) % n,
        Some(Nav::Accept) => pick = Some(found[st.sel.min(n - 1)]),
        Some(Nav::Close) => {
            st.dismissed = Some(open);
            close(ui, st);
            return false;
        }
        None => {}
    }

    if pick.is_none() {
        let at = out.galley.pos_from_cursor(CCursor::new(c)).left_bottom();
        let pos = out.galley_pos + at.to_vec2() + egui::vec2(0.0, 4.0);
        let sel = st.sel;
        egui::Area::new(Id::unique(POPUP_ID))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    let p = Palette::of(ui);
                    ui.set_max_width(360.0);
                    for (k, &i) in found.iter().enumerate() {
                        let v = &vars[i];
                        let mut value: String = v.value.chars().take(40).collect();
                        if !v.enabled {
                            value = format!("(tắt) {value}");
                        }
                        let r = ui.horizontal(|ui| {
                            let name = RichText::new(&v.name).monospace().color(p.accent);
                            let r = ui.selectable_label(k == sel, name);
                            ui.label(RichText::new(value).small().color(p.weak));
                            r
                        });
                        if r.inner.clicked() {
                            pick = Some(i);
                        }
                    }
                    ui.label(
                        RichText::new("↑↓ chọn · Enter/Tab chèn · Esc đóng")
                            .small()
                            .color(p.weak),
                    );
                });
            });
    }

    if let Some(i) = pick {
        let new_c = insert(text, open, cursor, &vars[i].name);
        let mut ts = TextEditState::load(ui.ctx(), id).unwrap_or_default();
        ts.cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(new_c))));
        ts.store(ui.ctx(), id);
        ui.memory_mut(|m| m.request_focus(id));
        close(ui, st);
        return true;
    }
    st.field = Some(id);
    store(ui, st);
    // egui xử lý Tab/mũi tên/Esc (chuyển hoặc bỏ focus) ở đầu khung hình sau, trước mọi widget:
    // khoá lại để các phím này tới được `before`.
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            },
        )
    });
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vec<Variable> {
        vec![
            Variable::new("base_url", "http://h"),
            Variable::new("token", "abc"),
            Variable::new("user_id", "7"),
            Variable::new("URL_PHU", "x"),
            Variable::new("token", "trùng"),
        ]
    }

    #[test]
    fn partial_finds_name_being_typed() {
        assert_eq!(partial("{{ba", 4), Some((0, "ba")));
        assert_eq!(partial("x/{{", 4), Some((2, "")));
        assert_eq!(
            partial("{{ tok", 6),
            Some((0, "tok")),
            "cho phép cách sau {{"
        );
        assert_eq!(partial("{{a}}/b", 7), None, "đã đóng");
        assert_eq!(partial("{{a b", 5), None, "dấu cách giữa tên");
        assert_eq!(partial("abc", 3), None);
        assert_eq!(partial("{{x}}{{y", 8), Some((5, "y")));
        assert_eq!(partial("{{tên", "{{tên".len()), Some((0, "tên")));
    }

    #[test]
    fn matches_prefix_first_case_insensitive_without_duplicates() {
        let v = vars();
        let names = |q| -> Vec<&str> {
            matches(&v, q)
                .into_iter()
                .map(|i| v[i].name.as_str())
                .collect()
        };
        assert_eq!(names("url"), ["URL_PHU", "base_url"], "khớp đầu tên trước");
        assert_eq!(
            names("TO"),
            ["token"],
            "không phân biệt hoa thường, bỏ trùng"
        );
        assert_eq!(names("").len(), 4, "chưa gõ gì: mọi biến");
        assert!(names("zzz").is_empty());
        let many: Vec<_> = (0..30)
            .map(|i| Variable::new(format!("v{i}"), ""))
            .collect();
        assert_eq!(matches(&many, "v").len(), MAX);
    }

    #[test]
    fn insert_replaces_typed_part_and_existing_rest() {
        let mut t = String::from("{{ba/x");
        let c = insert(&mut t, 0, 4, "base_url");
        assert_eq!(t, "{{base_url}}/x");
        assert_eq!(c, 12);
        // Sửa giữa tên đã có: thay cả phần còn lại và }}.
        let mut t = String::from("a{{token}}b");
        assert_eq!(insert(&mut t, 1, 5, "user_id"), 12);
        assert_eq!(t, "a{{user_id}}b");
        // Ký tự sau con trỏ không phải phần của biến: giữ nguyên.
        let mut t = String::from("{{tô abc");
        insert(&mut t, 0, "{{tô".len(), "token");
        assert_eq!(t, "{{token}} abc");
    }
}
