//! Trạng thái và hành động của giao diện, không phụ thuộc egui để test được không cần màn hình.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use rest_tool_core::{
    Auth, BodyKind, Collection, CollectionError, Disabled, DisabledRow, Environment, FormField,
    Header, Item, ItemId, RequestSpec, ResponseData, SOCKET_IO, SavedRequest, SioArg, SioCommand,
    SioEvent, SocketIoSpec, Variable, parse_curl, prepare, to_curl,
};

use rest_tool_core::exchange::{self, Format};

pub use crate::config::Settings;

/// Thông báo kèm cảnh báo (tối đa 3, phần còn lại chỉ đếm) để vừa một dòng trạng thái.
fn with_warnings(msg: String, warnings: &[String]) -> String {
    if warnings.is_empty() {
        return msg;
    }
    let shown: Vec<&str> = warnings.iter().take(3).map(String::as_str).collect();
    let more = warnings.len().saturating_sub(shown.len());
    let mut out = format!("{msg} — cảnh báo: {}", shown.join("; "));
    if more > 0 {
        out.push_str(&format!(" (+{more})"));
    }
    out
}

/// Body lớn hơn mức này chỉ hiển thị phần đầu, để giao diện không giữ và vẽ chuỗi khổng lồ.
pub const MAX_BODY_DISPLAY: usize = 512 * 1024;
/// Chỉ format đẹp JSON khi body nhỏ hơn mức này (parse JSON tốn RAM tạm thời).
pub const MAX_PRETTY_JSON: usize = 2 * 1024 * 1024;

pub const METHODS: [&str; 8] = [
    "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", SOCKET_IO,
];

/// Log Socket.IO giữ tối đa chừng này dòng (dòng cũ nhất bị bỏ).
pub const MAX_SIO_LINES: usize = 200;
/// Nội dung một dòng log dài hơn mức này chỉ giữ phần đầu.
pub const MAX_SIO_TEXT: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HeaderRow {
    pub enabled: bool,
    pub name: String,
    pub value: String,
}

/// Kiểu xác thực chọn trong tab Auth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuthMode {
    #[default]
    None,
    /// Bearer token (JWT).
    Bearer,
}

/// Một dòng của body form-urlencoded / multipart.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormRow {
    pub enabled: bool,
    pub name: String,
    pub value: String,
    /// Multipart: giá trị là đường dẫn file.
    pub file: bool,
}

/// Bản đang sửa của request được chọn (hoặc request nháp khi chưa chọn gì).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editor {
    pub name: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<HeaderRow>,
    /// Param query đang bỏ tích (không nằm trong URL). Như header tắt: chỉ sống trong editor,
    /// không ghi vào collection. Param đang bật nằm trong `url`.
    pub off_params: Vec<crate::query::Off>,
    pub body: String,
    pub timeout_ms: Option<u64>,
    pub auth: AuthMode,
    /// Token của Bearer; giữ lại khi đổi sang "Không có" để đổi lại không mất.
    pub token: String,
    pub body_kind: BodyKind,
    pub form: Vec<FormRow>,
    /// Cấu hình Socket.IO (dùng khi method là SOCKET.IO).
    pub sio: SocketIoSpec,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            name: "Request nháp".into(),
            method: "GET".into(),
            url: String::new(),
            headers: Vec::new(),
            off_params: Vec::new(),
            body: String::new(),
            timeout_ms: None,
            auth: AuthMode::None,
            token: String::new(),
            body_kind: BodyKind::None,
            form: Vec::new(),
            sio: SocketIoSpec::default(),
        }
    }
}

impl Editor {
    pub fn from_spec(name: &str, spec: &RequestSpec) -> Self {
        let (auth, token) = match &spec.auth {
            Some(Auth::Bearer { token }) => (AuthMode::Bearer, token.clone()),
            None => (AuthMode::None, String::new()),
        };
        let mut headers: Vec<HeaderRow> = spec
            .headers
            .iter()
            .map(|h| HeaderRow {
                enabled: true,
                name: h.name.clone(),
                value: h.value.clone(),
            })
            .collect();
        let mut off_params = Vec::new();
        if let Some(d) = spec.disabled.as_deref() {
            // `pos` tăng dần (xem `to_spec`), chèn lần lượt là về đúng chỗ.
            for r in &d.headers {
                let row = HeaderRow {
                    enabled: false,
                    name: r.name.clone(),
                    value: r.value.clone(),
                };
                headers.insert(r.pos.min(headers.len()), row);
            }
            off_params = d
                .params
                .iter()
                .map(|r| crate::query::Off {
                    pos: r.pos,
                    param: crate::query::Param {
                        name: r.name.clone(),
                        value: r.value.clone(),
                        eq: true,
                    },
                })
                .collect();
        }
        Self {
            name: name.to_string(),
            method: spec.method.clone(),
            url: spec.url.clone(),
            headers,
            off_params,
            body: spec.body.clone().unwrap_or_default(),
            timeout_ms: spec.timeout_ms,
            auth,
            token,
            // File cũ chưa có body_kind: hiện kiểu tự nhận diện được.
            body_kind: prepare::effective_kind(spec),
            form: spec
                .form
                .iter()
                .map(|f| FormRow {
                    enabled: f.enabled,
                    name: f.name.clone(),
                    value: f.value.clone(),
                    file: f.file,
                })
                .collect(),
            sio: spec.socketio.as_deref().cloned().unwrap_or_default(),
        }
    }

    pub fn is_socketio(&self) -> bool {
        self.method.eq_ignore_ascii_case(SOCKET_IO)
    }

    /// Header không có tên bị bỏ; header / param bỏ tích vào `disabled` (lưu nhưng không gửi);
    /// body rỗng nghĩa là không có body.
    pub fn to_spec(&self) -> RequestSpec {
        let mut headers = Vec::new();
        let mut off = Disabled::default();
        for h in &self.headers {
            let name = h.name.trim();
            // Vị trí tính trên các dòng được lưu, để dòng tắt hiện lại đúng chỗ.
            let pos = headers.len() + off.headers.len();
            if !h.enabled && !(name.is_empty() && h.value.is_empty()) {
                off.headers.push(DisabledRow {
                    pos,
                    name: name.to_string(),
                    value: h.value.clone(),
                });
            } else if h.enabled && !name.is_empty() {
                headers.push(Header::new(name, h.value.clone()));
            }
        }
        off.params = self
            .off_params
            .iter()
            .map(|o| DisabledRow {
                pos: o.pos,
                name: o.param.name.clone(),
                value: o.param.value.clone(),
            })
            .collect();
        RequestSpec {
            method: self.method.clone(),
            url: self.url.trim().to_string(),
            headers,
            disabled: (!off.is_empty()).then(|| Box::new(off)),
            body: (!self.body.is_empty()).then(|| self.body.clone()),
            timeout_ms: self.timeout_ms,
            auth: match self.auth {
                AuthMode::None => None,
                AuthMode::Bearer => Some(Auth::Bearer {
                    token: self.token.clone(),
                }),
            },
            body_kind: Some(self.body_kind),
            form: self
                .form
                .iter()
                .filter(|f| !f.name.trim().is_empty())
                .map(|f| FormField {
                    name: f.name.trim().to_string(),
                    value: f.value.clone(),
                    file: f.file,
                    enabled: f.enabled,
                })
                .collect(),
            socketio: self.is_socketio().then(|| Box::new(self.sio.clone())),
        }
    }

    fn has_header(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|h| h.enabled && h.name.trim().eq_ignore_ascii_case(name))
    }

    /// Header sẽ được thêm tự động khi gửi, để hiện (mờ) trong tab Headers.
    /// Tính trực tiếp từ editor, không sao chép body (gọi mỗi khung hình).
    pub fn auto_headers(&self) -> Vec<Header> {
        let mut out = Vec::new();
        if self.auth == AuthMode::Bearer
            && !self.token.trim().is_empty()
            && !self.has_header("authorization")
        {
            out.push(Header::new(
                "Authorization",
                format!("Bearer {}", self.token.trim()),
            ));
        }
        if !self.has_header("content-type") {
            let has_body = match self.body_kind {
                BodyKind::None => false,
                k if k.is_raw() => !self.body.is_empty(),
                _ => true,
            };
            if has_body {
                match prepare::content_type_for(self.body_kind) {
                    Some(ct) => out.push(Header::new("Content-Type", ct)),
                    None if self.body_kind == BodyKind::Multipart => out.push(Header::new(
                        "Content-Type",
                        "multipart/form-data; boundary=…",
                    )),
                    None => {}
                }
            }
        }
        out
    }

    /// Có header Authorization tự đặt trong khi tab Auth đang bật (header tự đặt sẽ được dùng).
    pub fn auth_overridden_by_header(&self) -> bool {
        self.auth != AuthMode::None && self.has_header("authorization")
    }

    /// Body là JSON object/array hợp lệ và chưa đẹp thì định dạng lại. Trả về true nếu đã đổi.
    /// Giữ nguyên thứ tự key và giá trị; chỉ đổi khoảng trắng.
    pub fn format_body_json(&mut self) -> bool {
        match crate::json::pretty(&self.body) {
            Some(pretty) if pretty != self.body => {
                self.body = pretty;
                true
            }
            _ => false,
        }
    }
}

/// Response đã chuẩn bị sẵn để hiển thị (chỉ giữ một bản body).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseView {
    pub status: u16,
    pub elapsed_ms: u64,
    pub size_bytes: usize,
    pub headers: Vec<Header>,
    pub body: String,
    pub truncated: bool,
    /// Body là JSON: hiển thị có tô màu key/giá trị.
    pub is_json: bool,
    /// Byte đầu của từng dòng hiển thị (xem `display_rows`). Giao diện chỉ dựng chữ cho các dòng
    /// đang thấy trên màn hình thay vì cả body (dựng cả body 512 KB tốn hơn 100 MB).
    pub rows: Vec<u32>,
    /// Chỉ số các dòng hiển thị là phần cắt tiếp của một dòng dài (không có số dòng riêng).
    /// Thường rỗng; dùng để tính số dòng thật mà không lưu số cho từng dòng.
    pub cont: Vec<u32>,
    /// Các dòng cắt tiếp bắt đầu giữa một chuỗi JSON (tô màu tiếp chuỗi). Chỉ có sau `rewrap`.
    pub str_cont: Vec<u32>,
    /// Body đã được định dạng đẹp (`{`/`[` mở khối luôn ở cuối dòng): cho phép thu gọn.
    pub pretty: bool,
    /// Khối JSON đang thu gọn: (dòng mở, dòng đóng), sắp theo dòng mở.
    pub folds: Vec<(u32, u32)>,
    /// Các dòng còn hiện khi có khối thu gọn (rỗng = hiện tất cả, không tốn gì).
    pub visible: Vec<u32>,
    /// Bề rộng (px) đã dùng để xuống dòng; 0 = chưa xuống dòng theo khung (cắt theo `MAX_ROW_BYTES`).
    pub wrap_px: u32,
    /// Vùng bôi đen: (byte neo, byte đầu con trỏ), theo body nên không mất khi cuộn.
    pub sel: Option<(usize, usize)>,
    /// Bytes gốc khi response là ảnh (body rỗng). Giao diện giải mã khi hiển thị.
    pub image: Option<Vec<u8>>,
}

/// Dòng dài hơn mức này được cắt thành nhiều dòng hiển thị (JSON/HTML viết liền một dòng).
pub const MAX_ROW_BYTES: usize = 1024;

/// Byte đầu của từng dòng hiển thị: tách theo `\n`, dòng dài cắt mỗi `MAX_ROW_BYTES` (đúng ranh giới
/// ký tự). Trả về (byte đầu từng dòng hiển thị, chỉ số các dòng là phần cắt tiếp).
pub fn display_rows(body: &str) -> (Vec<u32>, Vec<u32>) {
    let mut rows = vec![0u32];
    let mut cont = Vec::new();
    let mut start = 0;
    for line in body.split_inclusive('\n') {
        let end = start + line.len();
        let mut s = start;
        while end - s > MAX_ROW_BYTES + 1 {
            let mut cut = s + MAX_ROW_BYTES;
            while !body.is_char_boundary(cut) {
                cut -= 1;
            }
            cont.push(rows.len() as u32);
            rows.push(cut as u32);
            s = cut;
        }
        if end < body.len() {
            rows.push(end as u32);
        }
        start = end;
    }
    rows.shrink_to_fit();
    cont.shrink_to_fit();
    (rows, cont)
}

/// Như `display_rows` nhưng xuống dòng theo bề rộng: một dòng hiển thị không rộng quá `max_w`
/// (theo `width` của từng ký tự; luôn có ít nhất một ký tự). Dùng để body vừa khung, không cuộn ngang.
pub fn wrap_rows(body: &str, max_w: f32, mut width: impl FnMut(char) -> f32) -> Wrapped {
    let mut rows = vec![0u32];
    let mut cont = Vec::new();
    let mut str_cont = Vec::new();
    let mut start = 0;
    for line in body.split_inclusive('\n') {
        let end = start + line.len();
        let mut x = 0.0;
        // Đang ở trong chuỗi "…" (theo cú pháp JSON; chuỗi JSON không chứa xuống dòng thật nên mỗi
        // dòng bắt đầu ở ngoài chuỗi), và ký tự trước là `\` trong chuỗi.
        let (mut in_str, mut esc) = (false, false);
        let mut prev = (0usize, 0.0f32);
        for (i, c) in line.char_indices() {
            if c == '\n' || c == '\r' {
                continue;
            }
            let w = width(c);
            if x > 0.0 && x + w > max_w {
                // Không tách `\` khỏi ký tự nó thoát: cắt trước `\` (trừ khi `\` đứng đầu dòng).
                let (at, carry) = if esc && x > prev.1 {
                    (prev.0, prev.1)
                } else {
                    (i, 0.0)
                };
                cont.push(rows.len() as u32);
                if in_str {
                    str_cont.push(rows.len() as u32);
                }
                rows.push((start + at) as u32);
                x = carry;
            }
            x += w;
            if esc {
                esc = false;
            } else if in_str && c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = !in_str;
            }
            prev = (i, w);
        }
        if end < body.len() {
            rows.push(end as u32);
        }
        start = end;
    }
    rows.shrink_to_fit();
    cont.shrink_to_fit();
    str_cont.shrink_to_fit();
    Wrapped {
        rows,
        cont,
        str_cont,
    }
}

/// Kết quả `wrap_rows`.
pub struct Wrapped {
    pub rows: Vec<u32>,
    pub cont: Vec<u32>,
    /// Dòng cắt tiếp bắt đầu ở giữa một chuỗi "…" (để tô màu tiếp chuỗi).
    pub str_cont: Vec<u32>,
}

/// Từ chứa byte `at` (nháy đúp để chọn): dừng ở khoảng trắng, nháy kép và dấu câu của JSON.
pub fn word_at(body: &str, at: usize) -> (usize, usize) {
    let stop = |c: char| c.is_whitespace() || matches!(c, '"' | ',' | ':' | '{' | '}' | '[' | ']');
    let at = at.min(body.len());
    let start = body[..at]
        .char_indices()
        .rev()
        .find(|&(_, c)| stop(c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    let end = body[at..]
        .char_indices()
        .find(|&(_, c)| stop(c))
        .map_or(body.len(), |(i, _)| at + i);
    (start, end)
}

/// Vị trí dấu đóng khớp với `{`/`[` ở byte `open` (bỏ qua ngoặc trong chuỗi). None nếu body bị cắt.
fn matching_close(body: &str, open: usize) -> Option<usize> {
    let b = body.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for (i, &c) in b.iter().enumerate().skip(open) {
        if in_str {
            match c {
                _ if esc => esc = false,
                b'\\' => esc = true,
                b'"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

impl ResponseView {
    /// Dòng hiển thị `i` là phần cắt tiếp của dòng dài.
    pub fn is_cont(&self, i: usize) -> bool {
        self.cont.binary_search(&(i as u32)).is_ok()
    }

    /// Số dòng thật (đếm từ 1) của dòng hiển thị `i`; None với phần cắt tiếp.
    pub fn line_no(&self, i: usize) -> Option<usize> {
        if self.is_cont(i) {
            return None;
        }
        Some(i + 1 - self.cont.partition_point(|&c| (c as usize) < i))
    }

    /// Tổng số dòng thật (để tính bề rộng cột số dòng).
    pub fn line_count(&self) -> usize {
        self.rows.len() - self.cont.len()
    }

    /// Dòng `i` mở một khối thu gọn được: trả về dòng đóng của khối.
    /// Chỉ tìm dấu đóng khi cần (bấm thu gọn), không lưu sẵn.
    pub fn fold_end(&self, i: usize) -> Option<usize> {
        let open = self.fold_opener(i)?;
        let end = match matching_close(&self.body, open) {
            Some(close) => self.row_of(close),
            // Body bị cắt giữa chừng: thu gọn tới hết.
            None => self.rows.len() - 1,
        };
        (end > i).then_some(end)
    }

    /// Byte của `{`/`[` ở cuối dòng `i` nếu dòng đó mở khối (chỉ với JSON đã định dạng đẹp).
    pub fn fold_opener(&self, i: usize) -> Option<usize> {
        if !self.pretty || self.is_cont(i) || self.is_cont(i + 1) {
            return None;
        }
        let (s, e) = self.row(i);
        let t = self.body[s..e].trim_end();
        matches!(t.as_bytes().last(), Some(b'{' | b'[')).then(|| s + t.len() - 1)
    }

    /// Dòng đóng nếu dòng `i` đang được thu gọn.
    pub fn folded_end(&self, i: usize) -> Option<usize> {
        let k = self.folds.binary_search_by_key(&(i as u32), |f| f.0).ok()?;
        Some(self.folds[k].1 as usize)
    }

    /// Bấm nút thu gọn ở dòng `i`: đang thu gọn thì mở, đang mở thì thu gọn (nếu được).
    pub fn toggle_fold(&mut self, i: usize) {
        match self.folds.binary_search_by_key(&(i as u32), |f| f.0) {
            Ok(k) => {
                self.folds.remove(k);
            }
            Err(k) => match self.fold_end(i) {
                Some(end) => self.folds.insert(k, (i as u32, end as u32)),
                None => return,
            },
        }
        self.rebuild_visible();
    }

    /// Mở mọi khối đang che dòng `row` (tìm kiếm nhảy tới chỗ khớp nằm trong khối thu gọn).
    pub fn reveal(&mut self, row: usize) {
        let before = self.folds.len();
        let r = row as u32;
        self.folds.retain(|&(s, e)| !(s < r && r <= e));
        if self.folds.len() != before {
            self.rebuild_visible();
        }
    }

    fn rebuild_visible(&mut self) {
        self.visible = Vec::new();
        if self.folds.is_empty() {
            return;
        }
        let mut hide_until: Option<u32> = None;
        let mut k = 0;
        for i in 0..self.rows.len() as u32 {
            while k < self.folds.len() && self.folds[k].0 < i {
                k += 1;
            }
            if hide_until.is_some_and(|h| i <= h) {
                continue;
            }
            self.visible.push(i);
            if let Some(&(s, e)) = self.folds.get(k)
                && s == i
            {
                hide_until = Some(e);
            }
        }
        self.visible.shrink_to_fit();
    }

    /// Số dòng đang hiện.
    pub fn visible_len(&self) -> usize {
        if self.folds.is_empty() {
            self.rows.len()
        } else {
            self.visible.len()
        }
    }

    /// Dòng hiển thị thứ `k` trong số các dòng đang hiện.
    pub fn visible_row(&self, k: usize) -> usize {
        if self.folds.is_empty() {
            k
        } else {
            self.visible[k] as usize
        }
    }

    /// Vị trí của dòng `row` trong số các dòng đang hiện (để cuộn tới).
    pub fn visible_index(&self, row: usize) -> usize {
        if self.folds.is_empty() {
            row
        } else {
            self.visible.partition_point(|&r| (r as usize) < row)
        }
    }
}

impl ResponseView {
    /// Khoảng byte [đầu, cuối) của dòng hiển thị `i`, không gồm `\r\n` ở cuối.
    pub fn row(&self, i: usize) -> (usize, usize) {
        let s = self.rows[i] as usize;
        let mut e = self
            .rows
            .get(i + 1)
            .map_or(self.body.len(), |&n| n as usize);
        let b = self.body.as_bytes();
        if e > s && b[e - 1] == b'\n' {
            e -= 1;
            if e > s && b[e - 1] == b'\r' {
                e -= 1;
            }
        }
        (s, e)
    }

    /// Xuống dòng lại theo bề rộng `max_w` px (đổi cỡ khung). Khối thu gọn được giữ (đổi qua byte rồi
    /// về dòng mới). Không làm gì nếu bề rộng không đổi.
    pub fn rewrap(&mut self, max_w: f32, width: impl FnMut(char) -> f32) {
        let px = max_w.max(1.0) as u32;
        if px == self.wrap_px {
            return;
        }
        let folds: Vec<(usize, usize)> = self
            .folds
            .iter()
            .map(|&(s, e)| {
                (
                    self.rows[s as usize] as usize,
                    self.rows[e as usize] as usize,
                )
            })
            .collect();
        let w = wrap_rows(&self.body, px as f32, width);
        (self.rows, self.cont, self.str_cont) = (w.rows, w.cont, w.str_cont);
        self.wrap_px = px;
        self.folds = folds
            .into_iter()
            .map(|(s, e)| (self.row_of(s) as u32, self.row_of(e) as u32))
            .collect();
        self.rebuild_visible();
    }

    /// Dòng hiển thị `i` là phần cắt tiếp bắt đầu ở giữa một chuỗi "…".
    pub fn starts_in_string(&self, i: usize) -> bool {
        self.str_cont.binary_search(&(i as u32)).is_ok()
    }

    /// Vùng bôi đen đã sắp (đầu, cuối); None nếu không có hoặc rỗng.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let (a, b) = self.sel?;
        let (s, e) = (a.min(b), a.max(b).min(self.body.len()));
        (s < e).then_some((s, e))
    }

    /// Dòng hiển thị chứa byte `at`.
    pub fn row_of(&self, at: usize) -> usize {
        self.rows
            .partition_point(|&s| s as usize <= at)
            .saturating_sub(1)
    }
}

impl ResponseView {
    pub fn from_data(data: ResponseData) -> Self {
        let looks_json = data
            .headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("content-type") && h.value.contains("json"))
            || matches!(data.body.trim_start().as_bytes().first(), Some(b'{' | b'['));

        let mut body = data.body;
        let mut is_json = false;
        let mut pretty = false;
        if looks_json && body.len() <= MAX_PRETTY_JSON {
            // json::pretty giữ nguyên thứ tự key và giá trị số (serde_json::Value thì không).
            if let Some(p) = crate::json::pretty(&body) {
                body = p;
                is_json = true;
                pretty = true;
            }
        } else if looks_json {
            // Quá lớn để định dạng: vẫn tô màu theo token (tokenizer chịu được JSON bị cắt).
            is_json = true;
        }

        let truncated = body.len() > MAX_BODY_DISPLAY;
        if truncated {
            let mut cut = MAX_BODY_DISPLAY;
            while !body.is_char_boundary(cut) {
                cut -= 1;
            }
            body.truncate(cut);
            body.shrink_to_fit();
        }
        let (rows, cont) = display_rows(&body);
        Self {
            status: data.status,
            elapsed_ms: data.elapsed_ms,
            size_bytes: data.size_bytes,
            headers: data.headers,
            rows,
            cont,
            str_cont: Vec::new(),
            body,
            truncated,
            is_json,
            pretty,
            folds: Vec::new(),
            visible: Vec::new(),
            wrap_px: 0,
            sel: None,
            image: data.image,
        }
    }
}

/// Số chỗ khớp tối đa được ghi nhận (đủ dùng, và giữ RAM nhỏ với body lớn).
pub const MAX_MATCHES: usize = 10_000;

/// Tìm mọi vị trí (byte đầu, byte cuối) của `query` trong `text`, không chồng lấn.
/// Không phân biệt hoa thường thì so từng ký tự đã hạ chữ thường, không tạo bản sao của `text`.
pub fn find_matches(text: &str, query: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    if case_sensitive {
        for (start, m) in text.match_indices(query) {
            out.push((start, start + m.len()));
            if out.len() >= MAX_MATCHES {
                break;
            }
        }
        return out;
    }

    let fold = |c: char| c.to_lowercase().next().unwrap_or(c);
    let q: Vec<char> = query.chars().map(fold).collect();
    let mut skip_until = 0;
    for (start, first) in text.char_indices() {
        if start < skip_until || fold(first) != q[0] {
            continue;
        }
        let mut end = start;
        let mut ok = true;
        let mut chars = text[start..].char_indices();
        for want in &q {
            match chars.next() {
                Some((off, c)) if fold(c) == *want => end = start + off + c.len_utf8(),
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            out.push((start, end));
            skip_until = end;
            if out.len() >= MAX_MATCHES {
                break;
            }
        }
    }
    out
}

/// Thanh tìm kiếm trong response body (Ctrl+F).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Search {
    pub open: bool,
    pub query: String,
    pub case_sensitive: bool,
    pub matches: Vec<(usize, usize)>,
    /// Chỉ số chỗ khớp đang chọn trong `matches`.
    pub current: usize,
    /// Cần cuộn tới chỗ khớp hiện tại ở khung hình kế tiếp.
    pub scroll_pending: bool,
    /// Kết quả hiện tại được tính cho (query, case_sensitive, response_gen) nào.
    computed_for: Option<(String, bool, u64)>,
}

impl Search {
    pub fn next(&mut self) {
        if !self.matches.is_empty() {
            self.current = (self.current + 1) % self.matches.len();
            self.scroll_pending = true;
        }
    }

    pub fn prev(&mut self) {
        if !self.matches.is_empty() {
            self.current = (self.current + self.matches.len() - 1) % self.matches.len();
            self.scroll_pending = true;
        }
    }

    /// Tính lại chỗ khớp nếu query, tuỳ chọn hoặc response đã đổi.
    pub fn refresh(&mut self, body: &str, response_gen: u64) {
        let key = (self.query.clone(), self.case_sensitive, response_gen);
        if self.computed_for.as_ref() == Some(&key) {
            return;
        }
        self.matches = find_matches(body, &self.query, self.case_sensitive);
        self.matches.shrink_to_fit();
        self.current = 0;
        self.scroll_pending = !self.matches.is_empty();
        self.computed_for = Some(key);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.matches = Vec::new();
        self.computed_for = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseState {
    None,
    Waiting,
    /// Người dùng huỷ khi đang chờ.
    Cancelled,
    /// Box: ResponseView lớn (~240 byte), các biến thể khác nhỏ; mỗi tab giữ một ResponseState.
    Done(Box<ResponseView>),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub text: String,
    pub is_error: bool,
}

/// Ô sẽ nhận đường dẫn từ hộp thoại chọn file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickTarget {
    /// Dòng thứ i của bảng multipart.
    FormRow(usize),
    /// Ô đường dẫn trong hộp thoại "Mở collection".
    Collection,
    /// Ô đường dẫn trong hộp thoại "Import".
    Import,
}

/// Hộp thoại đang mở.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    NewFolder {
        parent: Option<ItemId>,
        name: String,
    },
    NewRequest {
        parent: Option<ItemId>,
        name: String,
    },
    Rename {
        id: ItemId,
        name: String,
    },
    ImportCurl {
        text: String,
    },
    OpenCollection {
        path: String,
    },
    /// Nhập file JSON/XML/Postman vào collection đang mở (thành thư mục mới).
    /// `format` = None: tự nhận diện.
    ImportCollection {
        path: String,
        format: Option<Format>,
    },
    /// Xuất collection đang mở (kể cả thay đổi chưa lưu) ra file.
    ExportCollection {
        path: String,
        format: Format,
    },
    ConfirmDelete {
        id: ItemId,
        label: String,
    },
    /// Sửa môi trường trên bản nháp; bấm OK mới ghi vào collection.
    Environments(EnvDraft),
    /// Cài đặt app (proxy…), sửa trên bản nháp; bấm OK mới áp dụng và lưu.
    Settings(Settings),
}

/// Popup xem/sửa một biến (mở bằng Ctrl + rê chuột lên `{{tên}}`).
#[derive(Debug, Clone, PartialEq)]
pub struct VarPopup {
    pub name: String,
    /// Vị trí trên màn hình (x, y).
    pub pos: (f32, f32),
}

/// Bản nháp của hộp thoại "Môi trường".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EnvDraft {
    pub envs: Vec<Environment>,
    /// Môi trường đang xem trong hộp thoại.
    pub current: usize,
    /// Môi trường đang dùng (theo vị trí, để đổi tên không mất lựa chọn).
    pub active: Option<usize>,
    /// Ô nhập tên môi trường mới.
    pub new_name: String,
}

impl EnvDraft {
    pub fn of(c: &Collection) -> Self {
        let active = c
            .active_env
            .as_deref()
            .and_then(|n| c.environments.iter().position(|e| e.name == n));
        Self {
            envs: c.environments.clone(),
            current: active.unwrap_or(0),
            active,
            new_name: String::new(),
        }
    }

    pub fn add(&mut self) {
        let name = self.new_name.trim();
        if name.is_empty() || self.envs.iter().any(|e| e.name == name) {
            return;
        }
        self.envs.push(Environment::new(name));
        self.current = self.envs.len() - 1;
        self.new_name.clear();
    }

    pub fn remove_current(&mut self) {
        if self.current >= self.envs.len() {
            return;
        }
        let i = self.current;
        self.envs.remove(i);
        self.active = match self.active {
            Some(a) if a == i => None,
            Some(a) if a > i => Some(a - 1),
            other => other,
        };
        self.current = i.min(self.envs.len().saturating_sub(1));
    }

    /// Kiểm tra và chuẩn hoá: tên trim, không trống, không trùng; bỏ biến không tên.
    pub fn validate(&mut self) -> Result<(), String> {
        for (i, e) in self.envs.iter_mut().enumerate() {
            e.name = e.name.trim().to_string();
            if e.name.is_empty() {
                self.current = i;
                return Err("Tên môi trường trống".into());
            }
            e.variables.retain(|v| !v.name.trim().is_empty());
            for v in &mut e.variables {
                v.name = v.name.trim().to_string();
            }
        }
        for (i, e) in self.envs.iter().enumerate() {
            if self.envs[..i].iter().any(|o| o.name == e.name) {
                self.current = i;
                return Err(format!("Môi trường \"{}\" bị trùng tên", e.name));
            }
        }
        Ok(())
    }
}

/// Loại dòng trong log Socket.IO.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SioDir {
    /// Server gửi tới (event, ack).
    In,
    /// Đã gửi đi (emit).
    Out,
    /// Trạng thái kết nối, thông tin.
    Info,
    Error,
}

/// Lọc log theo hướng (như Postman: All / Sent / Received).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SioFilter {
    #[default]
    All,
    Sent,
    Received,
}

/// Preview một dòng dài tối đa chừng này ký tự.
pub const SIO_PREVIEW_CHARS: usize = 160;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SioLine {
    /// Giờ nhận/gửi `HH:MM:SS` (giờ máy).
    pub time: String,
    pub dir: SioDir,
    /// Tên event, hoặc nội dung trạng thái.
    pub title: String,
    /// Nhãn phụ: `ack #0`, `chờ ack #1`, namespace...
    pub note: String,
    /// Một dòng tóm tắt các tham số (gọn, đã cắt).
    pub preview: String,
    /// Từng tham số đã định dạng để xem khi mở rộng (chuỗi JSON hiện không có ngoặc kép).
    pub args: Vec<String>,
    /// Đang mở rộng trong khung Response.
    pub expanded: bool,
}

impl SioLine {
    fn matches(&self, query: &str) -> bool {
        let q = query.to_lowercase();
        self.title.to_lowercase().contains(&q)
            || self.note.to_lowercase().contains(&q)
            || self.args.iter().any(|a| a.to_lowercase().contains(&q))
    }
}

/// Chuỗi JSON → nội dung chữ; giá trị khác → JSON định dạng đẹp. Quá dài thì cắt.
fn arg_display(raw: &str) -> String {
    if raw.len() > MAX_SIO_TEXT {
        let cut = raw.floor_char_boundary(MAX_SIO_TEXT);
        return format!("{}… (cắt, tổng {} byte)", &raw[..cut], raw.len());
    }
    if raw.starts_with('"')
        && let Ok(s) = serde_json::from_str::<String>(raw)
    {
        return s;
    }
    crate::json::pretty(raw).unwrap_or_else(|| raw.to_string())
}

/// Một dòng tóm tắt: tham số nối bằng `, `, khoảng trắng thừa gộp lại, cắt ở `SIO_PREVIEW_CHARS`.
fn preview(args: &[String]) -> String {
    let mut out = String::new();
    let mut space = false;
    'outer: for (i, a) in args.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        for ch in a.chars() {
            if ch.is_whitespace() {
                space = true;
                continue;
            }
            if space
                && !out.is_empty()
                && !out.ends_with(['{', '[', ' '])
                && !matches!(ch, '}' | ']')
            {
                out.push(' ');
            }
            space = false;
            if out.chars().count() >= SIO_PREVIEW_CHARS {
                out.push('…');
                break 'outer;
            }
            out.push(ch);
        }
    }
    out
}

/// Giờ máy hiện tại `HH:MM:SS`.
pub fn clock() -> String {
    #[cfg(windows)]
    {
        // SAFETY: GetLocalTime chỉ ghi vào struct được truyền vào.
        let t = unsafe {
            let mut t = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            t
        };
        format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(not(windows))]
    {
        // Không có thư viện múi giờ: dùng giờ UTC.
        let s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60)
    }
}

/// Kết nối Socket.IO của giao diện (một kết nối một lúc) và log của nó.
#[derive(Debug, Default)]
pub struct SioState {
    /// Id kết nối đang mở hoặc đang mở dở; sự kiện của id khác bị bỏ qua.
    pub conn: Option<u64>,
    /// Đã vào namespace (emit được).
    pub connected: bool,
    /// Request sở hữu kết nối (None = request nháp).
    pub owner: Option<ItemId>,
    /// URL đang kết nối (đã thay biến), để hiện trong log.
    pub url: String,
    pub log: VecDeque<SioLine>,
    /// Số dòng đã bị bỏ vì vượt `MAX_SIO_LINES`.
    pub dropped: usize,
    /// Số event server gửi nhưng không nằm trong danh sách lắng nghe (không lưu).
    pub hidden: usize,
    pub filter: SioFilter,
    pub search: String,
    /// Emit đang chờ ack: id → tên event, để dòng ack hiện đúng tên.
    pending_acks: Vec<(u64, String)>,
}

impl SioState {
    pub fn push(
        &mut self,
        dir: SioDir,
        title: impl Into<String>,
        note: impl Into<String>,
        raw_args: &[String],
    ) {
        let mut args: Vec<String> = raw_args.iter().map(|a| arg_display(a)).collect();
        for a in &mut args {
            a.shrink_to_fit();
        }
        if self.log.len() >= MAX_SIO_LINES {
            self.log.pop_front();
            self.dropped += 1;
        }
        self.log.push_back(SioLine {
            time: clock(),
            dir,
            title: title.into(),
            note: note.into(),
            preview: preview(&args),
            args,
            expanded: false,
        });
    }

    /// Chỉ số các dòng đang hiện theo bộ lọc hướng và ô tìm.
    pub fn visible(&self) -> Vec<usize> {
        let q = self.search.trim();
        self.log
            .iter()
            .enumerate()
            .filter(|(_, l)| match self.filter {
                SioFilter::All => true,
                SioFilter::Sent => l.dir == SioDir::Out,
                SioFilter::Received => l.dir == SioDir::In,
            })
            .filter(|(_, l)| q.is_empty() || l.matches(q))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn clear(&mut self) {
        self.log = VecDeque::new();
        self.dropped = 0;
        self.hidden = 0;
    }
}

/// Việc Socket.IO chờ App chuyển cho worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SioOut {
    Connect(u64, RequestSpec),
    Command(u64, SioCommand),
}

pub struct AppState {
    pub collection_path: PathBuf,
    pub collection: Collection,
    /// Collection có thay đổi chưa lưu ra file.
    pub dirty: bool,
    /// Request đang mở trong editor (None = request nháp).
    pub selected: Option<ItemId>,
    pub editor: Editor,
    pub response: ResponseState,
    pub curl_warnings: Vec<String>,
    pub status: Option<Status>,
    pub dialog: Option<Dialog>,
    /// Popup biến đang mở.
    pub var_popup: Option<VarPopup>,
    /// Request đang chờ gửi đi; App lấy ra và chuyển cho worker.
    pub outbox: Vec<(u64, RequestSpec)>,
    /// Job HTTP vừa bị huỷ khi đã chuyển cho worker; App báo worker dừng chúng.
    pub cancel: Vec<u64>,
    /// Giao diện tối (mặc định sáng).
    pub dark_mode: bool,
    /// Cài đặt app (proxy). App gửi proxy cho worker khi khác lần gửi trước.
    pub settings: Settings,
    /// Tìm kiếm trong response body.
    pub search: Search,
    /// Tăng mỗi khi có response mới, để tìm kiếm biết phải tính lại.
    pub response_gen: u64,
    /// Yêu cầu mở hộp thoại chọn file đang chờ App xử lý (App có egui::Context để mở và đánh thức).
    pub pick_requests: Vec<PickTarget>,
    /// Hộp thoại chọn file đang mở cho mục nào (chỉ mở một hộp thoại một lúc).
    pub picking: Option<PickTarget>,
    /// Kết nối Socket.IO và log.
    pub sio: SioState,
    /// Việc Socket.IO chờ App chuyển cho worker.
    pub sio_outbox: Vec<SioOut>,
    /// Request HTTP đang chạy: (request đã gửi nó, job). Mỗi request tối đa một job; các request
    /// khác nhau chạy song song.
    jobs: Vec<(Option<ItemId>, u64)>,
    /// Kết quả của các tab không đang xem, hiện lại khi quay về tab đó (một bản mỗi request, bị lấy
    /// ra — không chép — khi chọn lại). Cờ `unseen`: kết quả về lúc đang ở request khác, chưa xem.
    parked: Vec<Parked>,
    /// Request đang mở thành tab (thứ tự mở). Kết quả chỉ được giữ cho tab đang mở.
    pub tabs: Vec<ItemId>,
    /// Ô tìm request theo URL ở cột trái.
    pub request_filter: String,
    next_job: u64,
}

/// Số tab tối đa: giới hạn số kết quả được giữ trong RAM. Mở thêm thì tab cũ nhất (không đang
/// chạy, không đang xem) bị đóng.
pub const MAX_TABS: usize = 10;

struct Parked {
    id: ItemId,
    state: ResponseState,
    unseen: bool,
}

/// Dấu cạnh request trong cây.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    /// Đang gửi.
    Running,
    /// Đã có kết quả, chưa xem.
    Ready,
}

impl AppState {
    pub fn new(collection_path: PathBuf, collection: Collection) -> Self {
        Self {
            collection_path,
            collection,
            dirty: false,
            selected: None,
            editor: Editor::default(),
            response: ResponseState::None,
            curl_warnings: Vec::new(),
            status: None,
            dialog: None,
            var_popup: None,
            outbox: Vec::new(),
            cancel: Vec::new(),
            dark_mode: false,
            settings: Settings::default(),
            search: Search::default(),
            response_gen: 0,
            pick_requests: Vec::new(),
            picking: None,
            sio: SioState::default(),
            sio_outbox: Vec::new(),
            jobs: Vec::new(),
            parked: Vec::new(),
            tabs: Vec::new(),
            request_filter: String::new(),
            next_job: 1,
        }
    }

    /// Mở collection; file chưa tồn tại thì tạo collection rỗng (lưu khi bấm Lưu).
    pub fn open(path: PathBuf) -> Self {
        if path.exists() {
            match Collection::load(&path) {
                Ok(c) => Self::new(path, c),
                Err(e) => {
                    let mut s = Self::new(path, Collection::new("Collection"));
                    s.error(format!("Không mở được collection: {e}"));
                    s
                }
            }
        } else {
            let mut s = Self::new(path.clone(), Collection::new("Collection"));
            s.info(format!("File mới: {}", path.display()));
            s
        }
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            is_error: false,
        });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            is_error: true,
        });
    }

    // --- File ------------------------------------------------------------------

    pub fn save(&mut self) -> bool {
        match self.collection.save(&self.collection_path) {
            Ok(()) => {
                self.dirty = false;
                self.info(format!("Đã lưu {}", self.collection_path.display()));
                true
            }
            Err(e) => {
                self.error(format!("Lưu thất bại: {e}"));
                false
            }
        }
    }

    /// Chuyển sang collection khác. Collection hiện tại có thay đổi thì lưu trước.
    pub fn switch_collection(&mut self, path: &Path) -> bool {
        if self.dirty && !self.save() {
            return false;
        }
        if path.exists() {
            match Collection::load(path) {
                Ok(c) => self.collection = c,
                Err(e) => {
                    self.error(format!("Không mở được: {e}"));
                    return false;
                }
            }
            self.info(format!("Đã mở {}", path.display()));
        } else {
            self.collection = Collection::new("Collection");
            self.info(format!("File mới: {}", path.display()));
        }
        self.collection_path = path.to_path_buf();
        self.dirty = false;
        self.drop_orphans(true);
        self.clear_selection();
        true
    }

    // --- Chọn và sửa ----------------------------------------------------------------

    /// Mở request `id` (thành tab nếu chưa có). Kết quả đang hiện của request cũ được cất lại để
    /// hiện khi quay về tab đó. Bấm lại request đang mở thì không đổi gì.
    pub fn select(&mut self, id: ItemId) {
        if self.selected == Some(id) || self.collection.request(id).is_none() {
            return;
        }
        if self.sio.owner != Some(id) {
            self.sio_stop();
        }
        self.park_current();
        self.open_tab(id);
        if let Some(r) = self.collection.request(id) {
            self.editor = Editor::from_spec(&r.name, &r.spec);
            self.selected = Some(id);
            // Request cũ (nếu đang gửi) chạy tiếp; request này đang gửi thì hiện chờ, có kết quả
            // (đã xem hoặc về lúc đang ở request khác) thì hiện kết quả đó.
            self.response = if self.is_sending() {
                ResponseState::Waiting
            } else if let Some(pos) = self.parked.iter().position(|p| p.id == id) {
                self.response_gen += 1;
                self.parked.swap_remove(pos).state
            } else {
                ResponseState::None
            };
            self.curl_warnings.clear();
            // Body JSON viết liền (ví dụ từ file cũ): định dạng để dễ đọc. Chỉ đổi khoảng trắng nên
            // không đánh dấu "chưa lưu"; bản đẹp được ghi ra file ở lần lưu kế tiếp.
            if self.editor.body_kind == BodyKind::Json
                && self.editor.format_body_json()
                && let Some(r) = self.collection.request_mut(id)
            {
                r.spec.body = Some(self.editor.body.clone());
            }
        }
    }

    /// Cất kết quả (thành công hoặc lỗi) của request đang xem trước khi rời nó. Chuyển (move) chứ
    /// không chép, nên không tốn thêm RAM.
    fn park_current(&mut self) {
        let Some(cur) = self.selected else { return };
        let state = std::mem::replace(&mut self.response, ResponseState::None);
        if matches!(state, ResponseState::Done(_) | ResponseState::Failed(_))
            && self.tabs.contains(&cur)
        {
            self.parked.retain(|p| p.id != cur);
            self.parked.push(Parked {
                id: cur,
                state,
                unseen: false,
            });
        }
    }

    /// Thêm tab cho `id`; quá `MAX_TABS` thì đóng tab cũ nhất không đang chạy (bỏ kết quả của nó).
    fn open_tab(&mut self, id: ItemId) {
        if self.tabs.contains(&id) {
            return;
        }
        self.tabs.push(id);
        while self.tabs.len() > MAX_TABS {
            let Some(pos) = self
                .tabs
                .iter()
                .position(|&t| t != id && self.job_of(Some(t)).is_none())
            else {
                break;
            };
            let t = self.tabs.remove(pos);
            self.parked.retain(|p| p.id != t);
        }
    }

    /// Đóng tab: huỷ request đang chạy của nó và bỏ kết quả đang giữ. Đóng tab đang xem thì chuyển
    /// sang tab bên phải (hoặc bên trái); hết tab thì về request nháp.
    pub fn close_tab(&mut self, id: ItemId) {
        let Some(pos) = self.tabs.iter().position(|&t| t == id) else {
            return;
        };
        self.tabs.remove(pos);
        self.parked.retain(|p| p.id != id);
        if let Some(j) = self.jobs.iter().position(|(i, _)| *i == Some(id)) {
            self.abort_job(j);
        }
        if self.selected == Some(id) {
            let next = self
                .tabs
                .get(pos)
                .or_else(|| self.tabs.get(pos.wrapping_sub(1)))
                .copied();
            self.response = ResponseState::None;
            match next {
                Some(n) => {
                    self.selected = None;
                    self.select(n);
                }
                None => self.clear_selection(),
            }
        }
    }

    /// Đóng mọi tab trừ `keep` (None = đóng hết, về request nháp).
    pub fn close_other_tabs(&mut self, keep: Option<ItemId>) {
        let others: Vec<ItemId> = self
            .tabs
            .iter()
            .copied()
            .filter(|&t| Some(t) != keep)
            .collect();
        for t in others {
            self.close_tab(t);
        }
    }

    /// Request có URL chứa `query` (không phân biệt hoa thường, so với URL thô chưa thay biến),
    /// theo thứ tự trong cây.
    pub fn find_requests(&self, query: &str) -> Vec<&SavedRequest> {
        let q = query.trim();
        let mut out = Vec::new();
        if q.is_empty() {
            return out;
        }
        let lower = q.to_lowercase();
        let mut ids = Vec::new();
        self.collection.walk(|_, item| {
            if let Item::Request(r) = item
                && contains_ci(&r.spec.url, q, &lower)
            {
                ids.push(r.id);
            }
        });
        out.extend(ids.into_iter().filter_map(|id| self.collection.request(id)));
        out
    }

    fn clear_selection(&mut self) {
        self.sio_stop();
        self.var_popup = None;
        self.selected = None;
        self.editor = Editor::default();
        self.response = ResponseState::None;
        self.curl_warnings.clear();
    }

    /// Bấm nút thu gọn/mở ở dòng `row` của body response.
    pub fn toggle_fold(&mut self, row: usize) {
        if let ResponseState::Done(v) = &mut self.response {
            v.toggle_fold(row);
        }
    }

    /// Chỗ khớp tìm kiếm cần cuộn tới nằm trong khối đang thu gọn: mở khối đó ra.
    pub fn reveal_search_target(&mut self) {
        if !(self.search.open && self.search.scroll_pending) {
            return;
        }
        if let (ResponseState::Done(v), Some(&(start, _))) = (
            &mut self.response,
            self.search.matches.get(self.search.current),
        ) {
            let row = v.row_of(start);
            v.reveal(row);
        }
    }

    /// Ghi nội dung editor vào request đang chọn (gọi sau mỗi lần sửa).
    pub fn commit_editor(&mut self) {
        let Some(id) = self.selected else { return };
        let spec = self.editor.to_spec();
        if let Some(r) = self.collection.request_mut(id)
            && r.spec != spec
        {
            r.spec = spec;
            self.dirty = true;
        }
    }

    /// Lưu request nháp thành request mới trong collection.
    pub fn save_draft_as(&mut self, parent: Option<ItemId>, name: String) {
        let spec = self.editor.to_spec();
        if let Some(id) = report(
            &mut self.status,
            self.collection.add_request(parent, name.clone(), spec),
        ) {
            self.dirty = true;
            self.open_tab(id);
            self.selected = Some(id);
            self.editor.name = name;
            // Kết nối của request nháp đi theo request vừa lưu.
            if self.sio.conn.is_some() && self.sio.owner.is_none() {
                self.sio.owner = Some(id);
            }
        }
    }

    // --- Chọn file -----------------------------------------------------------------------

    /// Xin mở hộp thoại chọn file cho `target`. Bỏ qua nếu đang có hộp thoại khác mở.
    pub fn request_pick(&mut self, target: PickTarget) {
        if self.picking.is_none() {
            self.picking = Some(target);
            self.pick_requests.push(target);
        }
    }

    /// Nhận kết quả hộp thoại. `None` = huỷ: không đổi gì.
    pub fn apply_pick(&mut self, target: PickTarget, path: Option<PathBuf>) {
        if self.picking != Some(target) {
            return;
        }
        self.picking = None;
        let Some(path) = path else { return };
        let text = path.to_string_lossy().into_owned();
        match target {
            PickTarget::FormRow(i) => {
                if let Some(row) = self.editor.form.get_mut(i) {
                    row.value = text;
                    row.file = true;
                    self.commit_editor();
                }
            }
            PickTarget::Collection => {
                if let Some(Dialog::OpenCollection { path }) = &mut self.dialog {
                    *path = text;
                }
            }
            PickTarget::Import => {
                if let Some(Dialog::ImportCollection { path, .. }) = &mut self.dialog {
                    *path = text;
                }
            }
        }
    }

    // --- Export / import (task 013) ------------------------------------------------------

    /// Đường dẫn gợi ý khi export: cạnh file collection, đổi đuôi theo định dạng.
    pub fn export_path(&self, format: Format) -> String {
        let p = &self.collection_path;
        let stem = p
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "collection".into());
        let stem = stem.strip_suffix(".postman_collection").unwrap_or(&stem);
        p.with_file_name(format!("{stem}{}", format.extension()))
            .display()
            .to_string()
    }

    pub fn export_to(&mut self, path: &Path, format: Format) -> bool {
        match exchange::export_to_file(&self.collection, format, path) {
            Ok(warnings) => {
                self.info(with_warnings(
                    format!("Đã xuất {} ({})", path.display(), format.label()),
                    &warnings,
                ));
                true
            }
            Err(e) => {
                self.error(format!("Xuất thất bại: {e}"));
                false
            }
        }
    }

    /// Nhập file vào collection đang mở thành một thư mục mới ở gốc và chọn thư mục đó.
    pub fn import_from(&mut self, path: &Path, format: Option<Format>) -> bool {
        let imported = match exchange::import_file(path, format) {
            Ok(i) => i,
            Err(e) => {
                self.error(format!("Không nhập được {}: {e}", path.display()));
                return false;
            }
        };
        let name = imported.collection.name.clone();
        let requests = imported.collection.request_count();
        match self.collection.merge(imported.collection, None) {
            Ok(_) => {
                self.dirty = true;
                self.info(with_warnings(
                    format!("Đã nhập \"{name}\" ({requests} request) thành thư mục mới"),
                    &imported.warnings,
                ));
                true
            }
            Err(e) => {
                self.error(format!("Không nhập được: {e}"));
                false
            }
        }
    }

    // --- curl -------------------------------------------------------------------------

    /// Lệnh curl của request đang sửa, đã thay biến của môi trường đang dùng.
    pub fn copy_as_curl(&self) -> String {
        to_curl(&self.collection.resolve(self.editor.to_spec()).0)
    }

    /// Đọc lệnh curl và điền vào editor (giữ tên request). Trả về false nếu không phải curl.
    pub fn import_curl(&mut self, text: &str) -> bool {
        match parse_curl(text) {
            Ok(parsed) => {
                let name = std::mem::take(&mut self.editor.name);
                self.editor = Editor::from_spec(&name, &parsed.spec);
                if self.editor.body_kind == BodyKind::Json {
                    self.editor.format_body_json();
                }
                self.curl_warnings = parsed.warnings;
                self.commit_editor();
                self.info("Đã nhập lệnh curl");
                true
            }
            Err(e) => {
                self.error(format!("Không đọc được lệnh curl: {e}"));
                false
            }
        }
    }

    /// Text dán vào ô URL có phải lệnh curl không.
    pub fn looks_like_curl(text: &str) -> bool {
        let t = text.trim_start();
        let first = t.split_whitespace().next().unwrap_or("");
        first.eq_ignore_ascii_case("curl") || first.eq_ignore_ascii_case("curl.exe")
    }

    // --- Gửi ---------------------------------------------------------------------------

    /// Request đang chọn có đang gửi không (request khác có thể đang chạy song song).
    pub fn is_sending(&self) -> bool {
        self.job_of(self.selected).is_some()
    }

    fn job_of(&self, item: Option<ItemId>) -> Option<u64> {
        self.jobs.iter().find(|(i, _)| *i == item).map(|&(_, j)| j)
    }

    /// Dấu hiện cạnh request trong cây: đang chạy, hoặc có kết quả chưa xem.
    pub fn mark(&self, id: ItemId) -> Mark {
        if self.job_of(Some(id)).is_some() {
            Mark::Running
        } else if self.parked.iter().any(|p| p.id == id && p.unseen) {
            Mark::Ready
        } else {
            Mark::None
        }
    }

    pub fn send(&mut self) {
        // Socket.IO: Ctrl+Enter kết nối, đã kết nối thì emit.
        if self.editor.is_socketio() {
            if self.sio.connected {
                self.sio_emit();
            } else if self.sio.conn.is_none() {
                self.sio_connect();
            }
            return;
        }
        if self.is_sending() {
            return;
        }
        let spec = self.editor.to_spec();
        if spec.url.is_empty() {
            self.error("Chưa nhập URL");
            return;
        }
        // Thiếu biến vẫn gửi (giống Postman), nhưng báo để người dùng biết.
        let (spec, missing) = self.collection.resolve(spec);
        if !missing.is_empty() {
            let env = self.collection.active_env.as_deref().unwrap_or("chưa chọn");
            self.error(format!(
                "Thiếu biến: {} (môi trường: {env})",
                missing.join(", ")
            ));
        }
        let job = self.next_job;
        self.next_job += 1;
        self.jobs.push((self.selected, job));
        self.response = ResponseState::Waiting;
        self.outbox.push((job, spec));
    }

    /// Huỷ request HTTP đang gửi của request đang chọn (nút Huỷ, Esc). Không gửi gì thì thôi.
    pub fn cancel_send(&mut self) {
        if let Some(pos) = self.jobs.iter().position(|(i, _)| *i == self.selected) {
            self.abort_job(pos);
            self.response = ResponseState::Cancelled;
        }
    }

    /// Bỏ job thứ `pos`: chưa tới worker thì rút khỏi outbox, đã tới thì nhờ App báo worker dừng.
    /// Kết quả đến muộn bị `receive` bỏ qua vì job không còn trong `jobs`.
    fn abort_job(&mut self, pos: usize) {
        let (_, job) = self.jobs.swap_remove(pos);
        let queued = self.outbox.len();
        self.outbox.retain(|(id, _)| *id != job);
        if self.outbox.len() == queued {
            self.cancel.push(job);
        }
    }

    /// Huỷ job và bỏ kết quả chờ xem của những request không còn trong collection
    /// (`all`: bỏ hết, khi đổi file collection vì id của file mới có thể trùng id cũ).
    fn drop_orphans(&mut self, all: bool) {
        let mut pos = self.jobs.len();
        while pos > 0 {
            pos -= 1;
            let alive = |i: Option<ItemId>| i.is_some_and(|i| self.collection.request(i).is_some());
            if all || !alive(self.jobs[pos].0) {
                self.abort_job(pos);
            }
        }
        if all {
            self.parked = Vec::new();
            self.tabs = Vec::new();
        } else {
            let col = &self.collection;
            self.parked.retain(|p| col.request(p.id).is_some());
            self.tabs.retain(|&t| col.request(t).is_some());
        }
    }

    /// Nhận kết quả từ worker. Kết quả của job đã huỷ bị bỏ qua. Kết quả của request không đang
    /// chọn được giữ lại (một bản mỗi request) để hiện khi quay lại request đó.
    pub fn receive(&mut self, job: u64, result: Result<ResponseData, String>) {
        let Some(pos) = self.jobs.iter().position(|&(_, j)| j == job) else {
            return;
        };
        let (item, _) = self.jobs.swap_remove(pos);
        let state = match result {
            Ok(data) => ResponseState::Done(Box::new(ResponseView::from_data(data))),
            Err(e) => ResponseState::Failed(e),
        };
        if item != self.selected {
            if let Some(id) = item
                && self.tabs.contains(&id)
            {
                self.parked.retain(|p| p.id != id);
                self.parked.push(Parked {
                    id,
                    state,
                    unseen: true,
                });
            }
            return;
        }
        self.response_gen += 1;
        self.response = state;
    }

    // --- Socket.IO ----------------------------------------------------------------------

    /// Mở kết nối Socket.IO theo request đang sửa (kết nối cũ, nếu có, bị thay).
    pub fn sio_connect(&mut self) {
        let spec = self.editor.to_spec();
        if spec.url.is_empty() {
            self.error("Chưa nhập URL");
            return;
        }
        let (spec, missing) = self.collection.resolve(spec);
        if !missing.is_empty() {
            let env = self.collection.active_env.as_deref().unwrap_or("chưa chọn");
            self.error(format!(
                "Thiếu biến: {} (môi trường: {env})",
                missing.join(", ")
            ));
        }
        let id = self.next_job;
        self.next_job += 1;
        self.sio.clear();
        self.sio.pending_acks.clear();
        self.sio.conn = Some(id);
        self.sio.connected = false;
        self.sio.owner = self.selected;
        self.sio.url = spec.url.clone();
        self.sio
            .push(SioDir::Info, format!("Đang kết nối {}", spec.url), "", &[]);
        self.sio_outbox.push(SioOut::Connect(id, spec));
    }

    /// Xin ngắt kết nối; trạng thái đổi khi worker báo đã đóng.
    pub fn sio_disconnect(&mut self) {
        if let Some(id) = self.sio.conn {
            self.sio_outbox
                .push(SioOut::Command(id, SioCommand::Disconnect));
        }
    }

    /// Ngắt ngay (đổi sang request khác): không chờ worker, bỏ log.
    fn sio_stop(&mut self) {
        self.sio_disconnect();
        self.sio.conn = None;
        self.sio.connected = false;
        self.sio.owner = None;
        self.sio.clear();
    }

    /// Emit event đang soạn với mọi Arg (biến `{{...}}` được thay lúc gửi).
    /// Arg kiểu JSON sai thì báo lỗi, không gửi.
    pub fn sio_emit(&mut self) {
        let Some(id) = self.sio.conn.filter(|_| self.sio.connected) else {
            self.error("Chưa kết nối Socket.IO");
            return;
        };
        let mut missing = Vec::new();
        let vars = self.collection.variables();
        let sub =
            |t: &str, m: &mut Vec<String>| rest_tool_core::env::substitute(t, vars, m).into_owned();
        let event = sub(self.editor.sio.event.trim(), &mut missing);
        let args: Vec<SioArg> = self
            .editor
            .sio
            .args
            .iter()
            .map(|a| SioArg {
                kind: a.kind,
                value: sub(&a.value, &mut missing),
            })
            .collect();
        if event.is_empty() {
            self.error("Chưa nhập tên event");
            return;
        }
        if let Err(e) = rest_tool_core::socketio::args_json(&args) {
            self.error(e);
            return;
        }
        if !missing.is_empty() {
            self.error(format!("Thiếu biến: {}", missing.join(", ")));
        }
        self.sio_outbox.push(SioOut::Command(
            id,
            SioCommand::Emit {
                event,
                args,
                ack: self.editor.sio.ack,
            },
        ));
    }

    /// Nhận sự kiện từ worker. Sự kiện của kết nối cũ bị bỏ qua.
    pub fn receive_sio(&mut self, id: u64, event: SioEvent) {
        if self.sio.conn != Some(id) {
            return;
        }
        let log = &mut self.sio;
        match event {
            SioEvent::Connected { namespace, sid } => {
                log.connected = true;
                let title = format!("Đã kết nối {}", log.url);
                let sid = serde_json::Value::String(format!("sid {sid}")).to_string();
                log.push(
                    SioDir::Info,
                    title,
                    format!("namespace {namespace}"),
                    &[sid],
                );
            }
            SioEvent::ConnectError(e) => {
                let e = serde_json::Value::String(e).to_string();
                log.push(
                    SioDir::Error,
                    "Server từ chối kết nối",
                    "connect_error",
                    &[e],
                );
            }
            SioEvent::Event { name, args, ack_id } => {
                // Không nằm trong danh sách lắng nghe (tab Events): chỉ đếm, không giữ.
                if !self.editor.sio.listens_to(&name) {
                    log.hidden += 1;
                    return;
                }
                let note = ack_id.map_or(String::new(), |a| format!("server chờ ack #{a}"));
                log.push(SioDir::In, name, note, &args);
            }
            SioEvent::Ack { id, args } => {
                let name = match log.pending_acks.iter().position(|(i, _)| *i == id) {
                    Some(p) => log.pending_acks.swap_remove(p).1,
                    None => "ack".into(),
                };
                log.push(SioDir::In, name, format!("ack #{id}"), &args);
            }
            SioEvent::Sent { name, args, ack_id } => {
                let note = match ack_id {
                    Some(a) => {
                        log.pending_acks.push((a, name.clone()));
                        format!("chờ ack #{a}")
                    }
                    None => String::new(),
                };
                log.push(SioDir::Out, name, note, &args);
            }
            SioEvent::Notice(n) => log.push(SioDir::Info, n, "", &[]),
            SioEvent::Closed(reason) => {
                let dir = if log.connected || reason == "đã ngắt kết nối" {
                    SioDir::Info
                } else {
                    SioDir::Error
                };
                let reason = serde_json::Value::String(reason).to_string();
                log.push(dir, "Đã ngắt kết nối", "", &[reason]);
                log.conn = None;
                log.connected = false;
                log.pending_acks.clear();
            }
        }
    }

    // --- Môi trường -------------------------------------------------------------------

    /// Chọn môi trường đang dùng (None = không dùng).
    pub fn use_environment(&mut self, name: Option<&str>) {
        if self.collection.active_env.as_deref() == name {
            return;
        }
        if report(&mut self.status, self.collection.set_active_env(name)).is_some() {
            self.dirty = true;
            self.info(match name {
                Some(n) => format!("Đang dùng môi trường {n}"),
                None => "Không dùng môi trường".into(),
            });
        }
    }

    /// Biến tên `name` (đầu tiên, kể cả đang tắt) của môi trường đang dùng.
    pub fn active_variable_mut(&mut self, name: &str) -> Option<&mut Variable> {
        let env = self.collection.active_env.clone()?;
        self.collection
            .environment_mut(&env)
            .ok()?
            .variables
            .iter_mut()
            .find(|v| v.name == name)
    }

    /// Thêm biến rỗng `name` vào môi trường đang dùng (từ popup biến).
    pub fn add_active_variable(&mut self, name: &str) {
        let Some(env) = self.collection.active_env.clone() else {
            return;
        };
        if let Ok(e) = self.collection.environment_mut(&env) {
            e.set(name, "");
            self.dirty = true;
        }
    }

    /// Ghi bản nháp của hộp thoại Môi trường vào collection. Lỗi thì trả lại bản nháp.
    pub fn apply_environments(&mut self, mut draft: EnvDraft) -> Result<(), EnvDraft> {
        if let Err(e) = draft.validate() {
            self.error(e);
            return Err(draft);
        }
        let active = draft
            .active
            .and_then(|i| draft.envs.get(i))
            .map(|e| e.name.clone());
        if self.collection.environments != draft.envs || self.collection.active_env != active {
            self.collection.environments = draft.envs;
            self.collection.active_env = active;
            self.dirty = true;
            self.info("Đã cập nhật môi trường");
        }
        Ok(())
    }

    /// Áp dụng bản nháp hộp thoại Cài đặt. Lỗi thì trả lại bản nháp (hộp thoại còn mở).
    /// `Ok(true)` khi có thay đổi (người gọi lưu ra file; worker nhận proxy mới ở request sau).
    pub fn apply_settings(&mut self, draft: Settings) -> Result<bool, Settings> {
        if let Err(e) = draft.proxy.validate() {
            self.error(e);
            return Err(draft);
        }
        let mut draft = draft;
        draft.proxy.url = draft.proxy.url.trim().to_string();
        draft.proxy.bypass = draft.proxy.bypass.trim().to_string();
        if draft == self.settings {
            return Ok(false);
        }
        self.settings = draft;
        self.info("Đã lưu cài đặt");
        Ok(true)
    }

    // --- Cây collection --------------------------------------------------------------

    pub fn new_folder(&mut self, parent: Option<ItemId>, name: String) {
        if report(&mut self.status, self.collection.add_folder(parent, name)).is_some() {
            self.dirty = true;
        }
    }

    pub fn new_request(&mut self, parent: Option<ItemId>, name: String) {
        let spec = RequestSpec::get("");
        if let Some(id) = report(
            &mut self.status,
            self.collection.add_request(parent, name, spec),
        ) {
            self.dirty = true;
            self.select(id);
        }
    }

    /// Nút + trên thanh tab (task 026): request GET trống ở gốc collection, tên "Request mới" (thêm số
    /// nếu trùng tên ở gốc), mở trong tab mới.
    pub fn new_tab_request(&mut self) {
        let taken = |name: &str| self.collection.items.iter().any(|i| i.name() == name);
        let mut name = "Request mới".to_string();
        let mut n = 2;
        while taken(&name) {
            name = format!("Request mới {n}");
            n += 1;
        }
        self.new_request(None, name);
    }

    pub fn rename(&mut self, id: ItemId, name: String) {
        if report(&mut self.status, self.collection.rename(id, name.clone())).is_some() {
            self.dirty = true;
            if self.selected == Some(id) {
                self.editor.name = name;
            }
        }
    }

    pub fn delete(&mut self, id: ItemId) {
        let selected_inside = self
            .selected
            .is_some_and(|sel| sel == id || is_descendant(&self.collection, id, sel));
        if report(&mut self.status, self.collection.remove(id)).is_some() {
            self.dirty = true;
            self.drop_orphans(false);
            if selected_inside {
                self.clear_selection();
            }
        }
    }

    /// Đổi vị trí trong cùng thư mục: `delta` = -1 lên, +1 xuống.
    pub fn shift(&mut self, id: ItemId, delta: isize) {
        let Some((parent, index)) = self.collection.locate(id) else {
            return;
        };
        let Some(new_index) = index.checked_add_signed(delta) else {
            return;
        };
        if report(
            &mut self.status,
            self.collection.move_item(id, parent, Some(new_index)),
        )
        .is_some()
        {
            self.dirty = true;
        }
    }

    pub fn move_into(&mut self, id: ItemId, folder: Option<ItemId>) {
        if report(
            &mut self.status,
            self.collection.move_item(id, folder, None),
        )
        .is_some()
        {
            self.dirty = true;
        }
    }

    /// Các thư mục có thể chuyển `id` vào (không gồm chính nó và con của nó), kèm đường dẫn.
    pub fn move_targets(&self, id: ItemId) -> Vec<(Option<ItemId>, String)> {
        let mut out = vec![(None, "/ (gốc)".to_string())];
        self.collection.walk(|_, item| {
            if let Item::Folder(f) = item
                && f.id != id
                && !is_descendant(&self.collection, id, f.id)
            {
                let path = self
                    .collection
                    .path_of(f.id)
                    .map(|p| p.join(" / "))
                    .unwrap_or_default();
                out.push((Some(f.id), path));
            }
        });
        out
    }
}

/// Lỗi thao tác collection thì hiện lên thanh trạng thái.
fn report<T>(status: &mut Option<Status>, r: Result<T, CollectionError>) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(e) => {
            *status = Some(Status {
                text: e.to_string(),
                is_error: true,
            });
            None
        }
    }
}

/// `hay` có chứa `needle` không, không phân biệt hoa thường. `lower` = `needle` viết thường.
/// Chuỗi tìm toàn ASCII (thường gặp với URL) thì so từng byte, không cấp phát.
fn contains_ci(hay: &str, needle: &str, lower: &str) -> bool {
    if needle.is_ascii() {
        let n = needle.as_bytes();
        hay.as_bytes()
            .windows(n.len())
            .any(|w| w.eq_ignore_ascii_case(n))
    } else {
        hay.to_lowercase().contains(lower)
    }
}

/// `node` có nằm bên trong thư mục `ancestor` không.
fn is_descendant(col: &Collection, ancestor: ItemId, node: ItemId) -> bool {
    let mut cur = col.locate(node).and_then(|(p, _)| p);
    while let Some(p) = cur {
        if p == ancestor {
            return true;
        }
        cur = col.locate(p).and_then(|(pp, _)| pp);
    }
    false
}

#[cfg(test)]
mod tests {
    use rest_tool_core::{SioListen, Variable};

    use super::*;

    fn state() -> (AppState, ItemId, ItemId, ItemId) {
        let mut c = Collection::new("T");
        let users = c.add_folder(None, "Users").unwrap();
        let mut spec = RequestSpec::get("http://h/users");
        spec.headers.push(Header::new("Accept", "application/json"));
        let list = c.add_request(Some(users), "List", spec).unwrap();
        let ping = c
            .add_request(None, "Ping", RequestSpec::get("http://h/ping"))
            .unwrap();
        (AppState::new(PathBuf::from("t.json"), c), users, list, ping)
    }

    fn data(body: &str, ct: &str) -> ResponseData {
        ResponseData {
            status: 200,
            headers: vec![Header::new("content-type", ct)],
            body: body.into(),
            size_bytes: body.len(),
            elapsed_ms: 3,
            image: None,
        }
    }

    #[test]
    fn select_loads_editor_and_edits_commit_to_collection() {
        let (mut s, _, list, _) = state();
        s.select(list);
        assert_eq!(s.editor.name, "List");
        assert_eq!(s.editor.url, "http://h/users");
        assert!(!s.dirty);

        s.editor.method = "POST".into();
        s.editor.body = "x=1".into();
        s.commit_editor();
        assert!(s.dirty);
        let r = s.collection.request(list).unwrap();
        assert_eq!(r.spec.method, "POST");
        assert_eq!(r.spec.body.as_deref(), Some("x=1"));
    }

    #[test]
    fn disabled_or_nameless_headers_are_not_sent() {
        let e = Editor {
            url: " http://h ".into(),
            headers: vec![
                HeaderRow {
                    enabled: true,
                    name: "A".into(),
                    value: "1".into(),
                },
                HeaderRow {
                    enabled: false,
                    name: "B".into(),
                    value: "2".into(),
                },
                HeaderRow {
                    enabled: true,
                    name: "  ".into(),
                    value: "3".into(),
                },
            ],
            ..Default::default()
        };
        let spec = e.to_spec();
        assert_eq!(spec.url, "http://h");
        assert_eq!(spec.headers, vec![Header::new("A", "1")]);
        assert_eq!(spec.body, None);
    }

    #[test]
    fn unchecked_header_and_param_survive_switching_request_and_are_not_sent() {
        let (mut s, _, list, ping) = state();
        s.select(list);
        s.editor.url = "http://h/users?a=1&b=2".into();
        s.editor.headers.insert(
            0,
            HeaderRow {
                enabled: true,
                name: "X-Off".into(),
                value: "1".into(),
            },
        );
        // Bỏ tích header X-Off và param b (như bấm checkbox).
        s.editor.headers[0].enabled = false;
        let mut rows = crate::query::rows(&s.editor.url, &s.editor.off_params);
        rows[1].enabled = false;
        let e = &mut s.editor;
        crate::query::store(&mut e.url, &mut e.off_params, &rows);
        s.commit_editor();
        assert!(s.dirty);

        s.select(ping);
        s.select(list);
        let names: Vec<_> = s
            .editor
            .headers
            .iter()
            .map(|h| (h.name.as_str(), h.enabled))
            .collect();
        assert_eq!(names, [("X-Off", false), ("Accept", true)]);
        let rows = crate::query::rows(&s.editor.url, &s.editor.off_params);
        let ps: Vec<_> = rows
            .iter()
            .map(|r| (r.param.name.as_str(), r.enabled))
            .collect();
        assert_eq!(ps, [("a", true), ("b", false)]);

        // Không gửi: header và URL của spec không có dòng tắt; curl cũng không.
        let spec = &s.collection.request(list).unwrap().spec;
        assert_eq!(spec.url, "http://h/users?a=1");
        assert_eq!(
            spec.headers,
            vec![Header::new("Accept", "application/json")]
        );
        let curl = s.copy_as_curl();
        assert!(!curl.contains("X-Off") && !curl.contains("b=2"), "{curl}");
    }

    #[test]
    fn import_curl_fills_selected_request_and_keeps_name() {
        let (mut s, _, list, _) = state();
        s.select(list);
        assert!(s.import_curl("curl -X PUT http://h/x -H 'X-A: 1' -d b=2 -k"));
        assert_eq!(s.editor.name, "List");
        assert_eq!(s.editor.method, "PUT");
        assert_eq!(s.curl_warnings.len(), 1);
        assert_eq!(s.collection.request(list).unwrap().spec.url, "http://h/x");
        assert!(s.dirty);

        assert!(!s.import_curl("wget http://h"));
        assert!(s.status.as_ref().unwrap().is_error);
    }

    #[test]
    fn copy_as_curl_round_trips_through_import() {
        let (mut s, _, list, _) = state();
        s.select(list);
        let cmd = s.copy_as_curl();
        assert_eq!(cmd, "curl 'http://h/users' -H 'Accept: application/json'");
        let before = s.editor.to_spec();
        assert!(s.import_curl(&cmd));
        assert_eq!(s.editor.to_spec(), before);
    }

    #[test]
    fn detects_curl_paste() {
        assert!(AppState::looks_like_curl("  curl 'http://x'"));
        assert!(AppState::looks_like_curl("CURL.EXE http://x"));
        assert!(!AppState::looks_like_curl("http://curl.se"));
        assert!(!AppState::looks_like_curl("curling"));
    }

    /// Collection mẫu có môi trường Dev (base_url, token) và request dùng biến.
    fn state_with_env() -> (AppState, ItemId) {
        let (mut s, _, _, ping) = state();
        let c = &mut s.collection;
        c.add_environment("Dev").unwrap();
        let dev = c.environment_mut("Dev").unwrap();
        dev.set("base_url", "http://dev:1");
        dev.set("token", "t1");
        c.set_active_env(Some("Dev")).unwrap();
        let spec = c.request_mut(ping).unwrap();
        spec.spec.url = "{{base_url}}/ping".into();
        spec.spec.auth = Some(Auth::Bearer {
            token: "{{token}}".into(),
        });
        s.select(ping);
        (s, ping)
    }

    #[test]
    fn send_and_copy_curl_use_active_environment_without_changing_saved_request() {
        let (mut s, ping) = state_with_env();
        assert!(s.copy_as_curl().contains("'http://dev:1/ping'"));
        assert!(s.copy_as_curl().contains("Bearer t1"));
        s.send();
        let (_, spec) = s.outbox.remove(0);
        assert_eq!(spec.url, "http://dev:1/ping");
        assert_eq!(s.status, None, "đủ biến thì không báo gì");
        assert_eq!(
            s.collection.request(ping).unwrap().spec.url,
            "{{base_url}}/ping",
            "request đã lưu giữ nguyên biến"
        );
        assert!(!s.dirty);
    }

    #[test]
    fn missing_variables_are_reported_but_request_is_still_sent() {
        let (mut s, _) = state_with_env();
        s.use_environment(None);
        assert!(s.dirty, "đổi môi trường đang dùng được lưu vào file");
        s.send();
        assert_eq!(s.outbox.len(), 1);
        let st = s.status.clone().unwrap();
        assert!(st.is_error);
        assert_eq!(
            st.text,
            "Thiếu biến: base_url, token (môi trường: chưa chọn)"
        );
    }

    #[test]
    fn environments_dialog_draft_applies_only_on_ok_and_keeps_active_on_rename() {
        let (mut s, _) = state_with_env();
        let mut d = EnvDraft::of(&s.collection);
        assert_eq!((d.current, d.active), (0, Some(0)));
        d.envs[0].name = "  Phát triển ".into();
        d.envs[0]
            .variables
            .push(Variable::new("  ", "bỏ vì không tên"));
        d.new_name = "Prod".into();
        d.add();
        d.add(); // tên trống sau khi thêm: không làm gì
        assert_eq!(d.envs.len(), 2);
        assert_eq!(d.current, 1);
        assert!(!s.dirty, "chưa bấm OK thì collection chưa đổi");

        s.apply_environments(d).unwrap();
        assert!(s.dirty);
        assert_eq!(s.collection.active_env.as_deref(), Some("Phát triển"));
        assert_eq!(s.collection.environments[0].variables.len(), 2);
        assert!(s.copy_as_curl().contains("http://dev:1/ping"));

        // Tên trùng: báo lỗi, giữ hộp thoại (trả lại bản nháp), collection không đổi.
        let mut d = EnvDraft::of(&s.collection);
        d.envs[1].name = "Phát triển".into();
        let back = s.apply_environments(d).unwrap_err();
        assert_eq!(back.current, 1);
        assert!(s.status.as_ref().unwrap().text.contains("trùng"));
        assert_eq!(s.collection.environments[1].name, "Prod");

        // Xoá môi trường đang dùng: bỏ chọn.
        let mut d = EnvDraft::of(&s.collection);
        d.remove_current();
        assert_eq!((d.active, d.current), (None, 0));
        s.apply_environments(d).unwrap();
        assert_eq!(s.collection.active_env, None);
        assert_eq!(s.collection.environments.len(), 1);
    }

    #[test]
    fn send_queues_one_job_and_ignores_stale_results() {
        let (mut s, _, list, _) = state();
        s.select(list);
        s.send();
        s.send(); // đang gửi thì không gửi thêm
        assert_eq!(s.outbox.len(), 1);
        assert!(s.is_sending());
        let (job, spec) = s.outbox.remove(0);
        assert_eq!(spec.url, "http://h/users");

        s.receive(job + 100, Err("cũ".into()));
        assert_eq!(s.response, ResponseState::Waiting);

        s.receive(job, Ok(data("{\"a\":1}", "application/json")));
        assert!(!s.is_sending());
        let ResponseState::Done(v) = &s.response else {
            panic!("{:?}", s.response)
        };
        assert_eq!(v.body, "{\n  \"a\": 1\n}");
    }

    #[test]
    fn cancel_stops_waiting_and_ignores_late_result() {
        let (mut s, _, list, ping) = state();
        s.select(list);

        // Chưa tới worker: rút khỏi outbox, không cần báo worker.
        s.send();
        s.cancel_send();
        assert!(s.outbox.is_empty());
        assert!(s.cancel.is_empty());
        assert!(!s.is_sending());
        assert_eq!(s.response, ResponseState::Cancelled);

        // Đã tới worker: báo worker huỷ; kết quả đến muộn bị bỏ qua.
        s.send();
        let (job, _) = s.outbox.remove(0);
        s.cancel_send();
        assert_eq!(s.cancel, [job]);
        s.receive(job, Ok(data("{}", "application/json")));
        assert_eq!(s.response, ResponseState::Cancelled);
        assert_eq!(
            s.mark(list),
            Mark::None,
            "kết quả đã huỷ không được giữ lại"
        );

        // Không gửi gì thì Huỷ không làm gì; gửi lại được ngay.
        s.cancel.clear();
        s.cancel_send();
        assert!(s.cancel.is_empty());
        s.send();
        assert!(s.is_sending());

        // Chọn request khác khi đang gửi: request khác không bị chặn, huỷ ở đó không đụng job cũ.
        s.outbox.clear();
        s.select(ping);
        assert!(!s.is_sending());
        s.cancel_send();
        assert!(s.cancel.is_empty());
        assert_eq!(s.mark(list), Mark::Running);
    }

    /// Request A đang gửi thì chuyển sang B: B gửi được ngay, A chạy tiếp; kết quả A về lúc đang ở B
    /// được giữ và hiện khi quay lại A (một lần, lấy ra chứ không chép).
    #[test]
    fn requests_run_in_parallel_and_keep_result_until_viewed() {
        let (mut s, _, list, ping) = state();
        s.select(list);
        s.send();
        let (a, _) = s.outbox.remove(0);

        s.select(ping);
        assert_eq!(s.response, ResponseState::None);
        assert!(!s.is_sending(), "B không bị chặn bởi A");
        s.send();
        let (b, spec) = s.outbox.remove(0);
        assert_eq!(spec.url, "http://h/ping");
        assert_eq!(s.mark(list), Mark::Running);
        assert_eq!(s.mark(ping), Mark::Running);

        // A xong khi đang ở B: không hiện ở B, giữ lại cho A.
        let before = s.response_gen;
        s.receive(a, Ok(data("{\"a\":1}", "application/json")));
        assert_eq!(s.response, ResponseState::Waiting, "B vẫn đang chờ");
        assert_eq!(s.response_gen, before);
        assert_eq!(s.mark(list), Mark::Ready);

        // Quay lại A khi B còn chạy: thấy kết quả A; B vẫn chạy.
        s.select(list);
        let ResponseState::Done(v) = &s.response else {
            panic!("{:?}", s.response)
        };
        assert_eq!(v.body, "{\n  \"a\": 1\n}");
        assert_eq!(s.mark(list), Mark::None, "đã xem: không giữ bản thứ hai");
        assert!(!s.is_sending());

        // Lỗi của B cũng được giữ; quay lại B thì thấy, đang chờ thì hiện chờ.
        s.receive(b, Err("hết giờ".into()));
        assert_eq!(s.mark(ping), Mark::Ready);
        s.select(ping);
        assert_eq!(s.response, ResponseState::Failed("hết giờ".into()));

        // B đang gửi khi quay lại B: hiện "Đang gửi".
        s.send();
        s.select(list);
        s.select(ping);
        assert_eq!(s.response, ResponseState::Waiting);
        assert!(s.is_sending());
    }

    /// Task 023: kết quả đã xem vẫn còn khi sang request khác rồi quay lại (lỗi cũ: mất kết quả).
    #[test]
    fn result_survives_switching_tabs_and_back() {
        let (mut s, _, list, ping) = state();
        s.select(list);
        s.send();
        let (a, _) = s.outbox.remove(0);
        s.receive(a, Ok(data("{\"a\":1}", "application/json")));
        assert!(matches!(s.response, ResponseState::Done(_)));

        s.select(ping);
        assert_eq!(s.response, ResponseState::None);
        assert_eq!(s.mark(list), Mark::None, "đã xem rồi: không hiện chấm");
        s.select(list);
        let ResponseState::Done(v) = &s.response else {
            panic!("{:?}", s.response)
        };
        assert_eq!(v.body, "{\n  \"a\": 1\n}");

        // Lỗi cũng được giữ; bấm lại request đang mở không xoá kết quả.
        s.select(ping);
        s.send();
        let (b, _) = s.outbox.remove(0);
        s.receive(b, Err("hết giờ".into()));
        s.select(ping);
        assert_eq!(s.response, ResponseState::Failed("hết giờ".into()));
        s.select(list);
        s.select(ping);
        assert_eq!(s.response, ResponseState::Failed("hết giờ".into()));
        assert_eq!(s.tabs, [list, ping]);
    }

    /// Đóng tab: bỏ kết quả, huỷ job; đóng tab đang xem thì sang tab bên cạnh, hết tab thì về nháp.
    #[test]
    fn closing_tab_frees_result_cancels_job_and_selects_neighbour() {
        let (mut s, _, list, ping) = state();
        s.select(list);
        s.send();
        let (a, _) = s.outbox.remove(0);
        s.receive(a, Ok(data("{}", "application/json")));
        s.select(ping);
        s.send();
        let (b, _) = s.outbox.remove(0);

        // Đóng tab không đang xem: kết quả bị bỏ, mở lại thì trống.
        s.close_tab(list);
        assert_eq!(s.tabs, [ping]);
        assert_eq!(s.selected, Some(ping));
        s.select(list);
        assert_eq!(s.response, ResponseState::None);
        assert_eq!(s.tabs, [ping, list]);

        // Đóng tab đang chạy: job bị huỷ, kết quả đến muộn bị bỏ.
        s.close_tab(ping);
        assert_eq!(s.cancel, [b]);
        s.receive(b, Ok(data("{}", "application/json")));
        assert_eq!(s.mark(ping), Mark::None);
        assert_eq!(s.selected, Some(list));

        // Đóng tab cuối: về request nháp.
        s.close_tab(list);
        assert!(s.tabs.is_empty());
        assert_eq!(s.selected, None);
        assert_eq!(s.response, ResponseState::None);
    }

    /// Đóng tab khác giữ tab chỉ định (và chọn nó); đóng tất cả thì huỷ mọi job, về request nháp.
    #[test]
    fn close_other_and_all_tabs() {
        let (mut s, users, list, ping) = state();
        let third = s
            .collection
            .add_request(Some(users), "Third", RequestSpec::get("http://h/3"))
            .unwrap();
        s.select(list);
        s.send();
        let (a, _) = s.outbox.remove(0);
        s.select(ping);
        s.select(third);
        s.send();
        let (c, _) = s.outbox.remove(0);

        s.close_other_tabs(Some(ping));
        assert_eq!(s.tabs, [ping]);
        assert_eq!(s.selected, Some(ping));
        assert_eq!(s.editor.url, "http://h/ping");
        assert_eq!(s.cancel, [a, c]);

        s.select(list);
        s.close_other_tabs(None);
        assert!(s.tabs.is_empty());
        assert_eq!(s.selected, None);
        assert_eq!(s.response, ResponseState::None);
    }

    /// Đóng tab đang xem ở giữa: chọn tab bên phải, không có thì bên trái.
    #[test]
    fn closing_selected_tab_picks_right_then_left() {
        let (mut s, users, list, ping) = state();
        let third = s
            .collection
            .add_request(Some(users), "Third", RequestSpec::get("http://h/3"))
            .unwrap();
        s.select(list);
        s.select(ping);
        s.select(third);
        s.select(ping);
        s.close_tab(ping);
        assert_eq!(s.selected, Some(third));
        s.close_tab(third);
        assert_eq!(s.selected, Some(list));
        assert_eq!(s.editor.url, "http://h/users");
    }

    /// Quá MAX_TABS tab: tab cũ nhất không đang chạy bị đóng cùng kết quả của nó (giới hạn RAM).
    #[test]
    fn tabs_are_capped_and_oldest_idle_tab_is_dropped() {
        let (mut s, _, list, _) = state();
        s.select(list);
        s.send(); // list đang chạy: không bị đóng
        let ids: Vec<_> = (0..MAX_TABS)
            .map(|i| {
                s.collection
                    .add_request(
                        None,
                        format!("R{i}"),
                        RequestSpec::get(format!("http://h/{i}")),
                    )
                    .unwrap()
            })
            .collect();
        for &id in &ids {
            s.select(id);
        }
        assert_eq!(s.tabs.len(), MAX_TABS);
        assert!(s.tabs.contains(&list), "tab đang chạy được giữ");
        assert!(!s.tabs.contains(&ids[0]), "tab cũ nhất không chạy bị đóng");
        assert_eq!(s.tabs.last(), Some(&ids[MAX_TABS - 1]));
    }

    /// Xoá request thì tab của nó cũng đóng; đổi collection thì đóng hết tab.
    #[test]
    fn deleting_request_closes_its_tab() {
        let (mut s, _, list, ping) = state();
        s.select(list);
        s.select(ping);
        s.delete(list);
        assert_eq!(s.tabs, [ping]);
    }

    /// Tìm request theo URL: không phân biệt hoa thường, cả chữ có dấu, chuỗi rỗng thì không ra gì.
    #[test]
    fn find_requests_matches_url_case_insensitively() {
        let (mut s, _, list, ping) = state();
        let viet = s
            .collection
            .add_request(None, "Việt", RequestSpec::get("http://h/Tìm-Kiếm"))
            .unwrap();
        let ids = |s: &AppState, q: &str| -> Vec<ItemId> {
            s.find_requests(q).iter().map(|r| r.id).collect()
        };
        assert_eq!(ids(&s, "USERS"), [list]);
        assert_eq!(ids(&s, "http://h/"), [list, ping, viet]);
        assert_eq!(ids(&s, " ping "), [ping]);
        assert_eq!(ids(&s, "tìm-kiếm"), [viet]);
        assert!(ids(&s, "").is_empty());
        assert!(
            ids(&s, "List").is_empty(),
            "chỉ tìm theo URL, không theo tên"
        );
    }

    /// Xoá request đang chạy/đang giữ kết quả: huỷ job và bỏ kết quả. Đổi file collection: bỏ hết.
    #[test]
    fn deleting_or_switching_collection_drops_jobs_and_kept_results() {
        let (mut s, _, list, ping) = state();
        s.select(list);
        s.send();
        let (a, _) = s.outbox.remove(0);
        s.select(ping);
        s.send(); // chưa tới worker
        s.receive(a, Ok(data("{}", "application/json")));
        s.select(list);
        s.send();
        let (a2, _) = s.outbox.pop().unwrap();
        s.select(ping);

        s.delete(list);
        assert_eq!(s.cancel, [a2], "job của request bị xoá phải dừng");
        assert_eq!(s.mark(list), Mark::None);
        assert_eq!(
            s.mark(ping),
            Mark::Running,
            "request khác không bị ảnh hưởng"
        );

        let dir = std::env::temp_dir().join(format!("rt-019b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        s.dirty = false; // không ghi t.json ra thư mục làm việc
        assert!(s.switch_collection(&dir.join("moi.json")));
        assert!(s.outbox.is_empty(), "request chưa tới worker bị rút ra");
        assert_eq!(s.mark(ping), Mark::None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn send_without_url_is_an_error() {
        let (mut s, ..) = state();
        s.send();
        assert!(s.outbox.is_empty());
        assert!(s.status.unwrap().is_error);
    }

    #[test]
    fn display_rows_split_lines_and_chunk_long_ones() {
        let v = ResponseView::from_data(data("a\r\nbc\n\nd", "text/plain"));
        assert_eq!(v.rows, vec![0, 3, 6, 7]);
        assert!(v.cont.is_empty());
        let rows: Vec<_> = (0..v.rows.len())
            .map(|i| {
                let (s, e) = v.row(i);
                &v.body[s..e]
            })
            .collect();
        assert_eq!(rows, ["a", "bc", "", "d"]);
        assert_eq!(v.row_of(0), 0);
        assert_eq!(v.row_of(4), 1);
        assert_eq!(v.row_of(7), 3);

        // Một dòng rất dài (chữ 2 byte) cắt thành nhiều dòng ≤ MAX_ROW_BYTES, đúng ranh giới ký tự.
        let long = "é".repeat(MAX_ROW_BYTES * 2);
        let v = ResponseView::from_data(data(&long, "text/plain"));
        assert!(v.rows.len() >= 4, "{}", v.rows.len());
        let mut joined = String::new();
        for i in 0..v.rows.len() {
            let (s, e) = v.row(i);
            assert!(e - s <= MAX_ROW_BYTES);
            joined.push_str(&v.body[s..e]);
        }
        assert_eq!(joined, long);

        assert_eq!(
            ResponseView::from_data(data("", "text/plain")).rows,
            vec![0]
        );
    }

    /// Task 024: dòng dài xuống dòng theo bề rộng khung (ký tự rộng hẹp khác nhau), không mất chữ,
    /// phần xuống dòng không có số dòng riêng.
    #[test]
    fn long_lines_wrap_to_width() {
        let body = "{\n  \"token\": \"abcdefghijkl\",\n  \"tên\": \"Hà Nội\"\n}";
        let mut v = ResponseView::from_data(data(body, "application/json"));
        // Mỗi ký tự ASCII rộng 1, ký tự có dấu rộng 2; khung rộng 10.
        let w = |c: char| if c.is_ascii() { 1.0 } else { 2.0 };
        v.rewrap(10.0, w);
        let rows: Vec<_> = (0..v.rows.len())
            .map(|i| {
                let (s, e) = v.row(i);
                v.body[s..e].to_string()
            })
            .collect();
        for r in &rows {
            let width: f32 = r.chars().map(w).sum();
            assert!(width <= 10.0, "{r:?} rộng {width}: {rows:?}");
        }
        assert_eq!(rows.concat(), body.replace('\n', ""));
        assert_eq!(v.line_count(), 4, "số dòng thật không đổi");
        assert_eq!(v.line_no(1), Some(2));
        assert_eq!(v.line_no(2), None, "phần xuống dòng");
        assert_eq!(v.wrap_px, 10);

        // Khung hẹp hơn một ký tự: vẫn mỗi dòng ít nhất một ký tự, không lặp vô hạn.
        v.rewrap(1.0, |_| 5.0);
        assert_eq!(v.row(0), (0, 1));
    }

    /// Task 025: dòng cắt tiếp nào bắt đầu giữa chuỗi thì được đánh dấu; `\` không bị tách khỏi ký
    /// tự nó thoát.
    #[test]
    fn wrap_marks_rows_starting_inside_string() {
        let body = "{\n  \"url\": \"abcdefghij\",\n  \"k\": 1234567890123\n}";
        let mut v = ResponseView::from_data(data(body, "application/json"));
        v.rewrap(10.0, |_| 1.0);
        let row_text = |v: &ResponseView, i: usize| {
            let (s, e) = v.row(i);
            v.body[s..e].to_string()
        };
        for i in 0..v.rows.len() {
            // Đáp án tính riêng: số dấu " từ đầu dòng thật tới đầu dòng hiển thị là số lẻ.
            let start = v.rows[i] as usize;
            let line_start = v.body[..start].rfind('\n').map_or(0, |p| p + 1);
            let quotes = v.body[line_start..start].matches('"').count();
            let expect = v.is_cont(i) && quotes % 2 == 1;
            assert_eq!(
                v.starts_in_string(i),
                expect,
                "dòng {i} {:?}",
                row_text(&v, i)
            );
        }
        assert!(!v.str_cont.is_empty());
        // Số dài bị cắt nhưng không phải chuỗi.
        let num_rows: Vec<_> = (0..v.rows.len())
            .filter(|&i| v.is_cont(i) && row_text(&v, i).chars().all(|c| c.is_ascii_digit()))
            .collect();
        assert!(!num_rows.is_empty());
        assert!(num_rows.iter().all(|&i| !v.starts_in_string(i)));

        // Chuỗi có \" ngay chỗ cắt: \ và " cùng một dòng.
        let body = r#"{"a": "xxxxxx\"yy"}"#;
        let mut v = ResponseView::from_data(data(body, "application/json"));
        v.rewrap(13.0, |_| 1.0);
        for i in 0..v.rows.len() {
            let t = row_text(&v, i);
            assert!(!t.ends_with('\\'), "tách \\ khỏi ký tự nó thoát: {t:?}");
            assert!(t.chars().count() <= 13, "{t:?}");
        }
    }

    /// Thu gọn khối rồi đổi bề rộng khung: khối vẫn thu gọn đúng khối đó.
    #[test]
    fn rewrap_keeps_folds() {
        let body = r#"{"a":{"x":"rất dài rất dài rất dài","y":2},"b":1}"#;
        let mut v = ResponseView::from_data(data(body, "application/json"));
        v.toggle_fold(1); // "a": { ... }
        let hidden_before: Vec<_> = (0..v.visible_len())
            .map(|k| {
                let (s, e) = v.row(v.visible_row(k));
                v.body[s..e].trim().to_string()
            })
            .collect();
        v.rewrap(12.0, |_| 1.0);
        let opener = v.row_of(v.body.find("\"a\"").unwrap());
        assert!(v.folded_end(opener).is_some(), "{:?}", v.folds);
        let shown: String = (0..v.visible_len())
            .map(|k| {
                let (s, e) = v.row(v.visible_row(k));
                v.body[s..e].trim().to_string()
            })
            .collect();
        assert!(!shown.contains("rất dài"), "{shown}");
        assert_eq!(hidden_before.concat(), shown);
    }

    #[test]
    fn word_at_stops_at_json_punctuation_and_selection_is_ordered() {
        let body = r#"{"id": "a1-b2.c3", "n": 42}"#;
        let at = body.find("b2").unwrap();
        let (s, e) = word_at(body, at);
        assert_eq!(&body[s..e], "a1-b2.c3");
        let (s, e) = word_at(body, body.find("42").unwrap() + 1);
        assert_eq!(&body[s..e], "42");
        let (s, e) = word_at("Hà Nội", 1);
        assert_eq!(&"Hà Nội"[s..e], "Hà");

        let mut v = ResponseView::from_data(data(body, "text/plain"));
        assert_eq!(v.selection(), None);
        v.sel = Some((9, 3));
        assert_eq!(v.selection(), Some((3, 9)));
        v.sel = Some((5, 5));
        assert_eq!(v.selection(), None, "nhấn không kéo: không có vùng chọn");
    }

    #[test]
    fn line_numbers_skip_continuation_rows() {
        let long = "x".repeat(MAX_ROW_BYTES * 2 + 10);
        let v = ResponseView::from_data(data(&format!("a\n{long}\nb"), "text/plain"));
        // Dòng 1 "a", dòng 2 dài (3 dòng hiển thị), dòng 3 "b".
        let nums: Vec<_> = (0..v.rows.len()).map(|i| v.line_no(i)).collect();
        assert_eq!(nums, [Some(1), Some(2), None, None, Some(3)]);
        assert_eq!(v.line_count(), 3);
    }

    #[test]
    fn json_blocks_fold_and_unfold() {
        let body = r#"{"a":{"x":1,"y":[1,2]},"s":"{[ không phải khối","b":[]}"#;
        let mut v = ResponseView::from_data(data(body, "application/json"));
        let lines: Vec<_> = (0..v.rows.len())
            .map(|i| {
                let (s, e) = v.row(i);
                v.body[s..e].to_string()
            })
            .collect();
        // 0 {  1 "a": {  2 "x": 1,  3 "y": [  4 1,  5 2  6 ]  7 },  8 "s": ...,  9 "b": []  10 }
        assert_eq!(lines.len(), 11, "{lines:#?}");
        assert!(v.fold_opener(0).is_some() && v.fold_opener(1).is_some());
        assert!(v.fold_opener(3).is_some());
        assert!(
            v.fold_opener(8).is_none(),
            "ngoặc trong chuỗi không mở khối"
        );
        assert!(v.fold_opener(9).is_none(), "[] rỗng không thu gọn");
        assert_eq!(v.fold_end(1), Some(7));
        assert_eq!(v.fold_end(3), Some(6));
        assert_eq!(v.fold_end(0), Some(10));

        // Thu gọn khối trong rồi khối ngoài: các dòng bên trong ẩn, số dòng vẫn là số thật.
        v.toggle_fold(3);
        assert_eq!(v.visible_len(), 8);
        v.toggle_fold(1);
        assert_eq!(v.folded_end(1), Some(7));
        let shown: Vec<_> = (0..v.visible_len()).map(|k| v.visible_row(k)).collect();
        assert_eq!(shown, [0, 1, 8, 9, 10]);
        assert_eq!(v.line_no(8), Some(9));
        assert_eq!(v.visible_index(9), 3);

        // Tìm kiếm trúng dòng 4 (trong cả hai khối): mở cả hai ra.
        v.reveal(4);
        assert!(v.folds.is_empty());
        assert_eq!(v.visible_len(), 11);
        assert!(
            v.visible.capacity() == 0,
            "không còn khối thu gọn thì không giữ danh sách"
        );

        // Bấm lại để mở; dòng không phải khối thì bỏ qua.
        v.toggle_fold(1);
        v.toggle_fold(1);
        v.toggle_fold(2);
        assert!(v.folds.is_empty());
    }

    #[test]
    fn plain_text_and_truncated_json_folding() {
        // Văn bản thường có "{" cuối dòng: không thu gọn (không phải JSON đẹp).
        let v = ResponseView::from_data(data("function f() {\n}", "text/plain"));
        assert!(v.fold_opener(0).is_none());
        // Dấu đóng không tìm thấy thì khối kéo tới dòng cuối.
        let mut v = ResponseView::from_data(data(r#"{"a":[1,2]}"#, "application/json"));
        v.body.truncate(v.rows[3] as usize);
        let (rows, cont) = display_rows(&v.body);
        v.rows = rows;
        v.cont = cont;
        assert_eq!(v.fold_end(1), Some(v.rows.len() - 1));
    }

    #[test]
    fn huge_body_is_truncated_for_display() {
        let body = "é".repeat(MAX_BODY_DISPLAY); // 2 byte mỗi ký tự
        let v = ResponseView::from_data(data(&body, "text/plain"));
        assert!(v.truncated);
        assert!(v.body.len() <= MAX_BODY_DISPLAY);
        assert_eq!(v.size_bytes, body.len());
    }

    #[test]
    fn tree_actions_mark_dirty_and_delete_clears_selection() {
        let (mut s, users, list, ping) = state();
        s.new_folder(Some(users), "Admin".into());
        s.rename(ping, "Ping 2".into());
        s.shift(ping, -1);
        assert_eq!(s.collection.items[0].name(), "Ping 2");
        assert!(s.dirty);

        s.select(list);
        s.delete(users);
        assert_eq!(s.selected, None);
        assert_eq!(s.editor, Editor::default());
        assert!(s.collection.get(list).is_none());
    }

    #[test]
    fn move_targets_exclude_self_and_descendants() {
        let (mut s, users, _, ping) = state();
        s.new_folder(Some(users), "Admin".into());
        let names: Vec<String> = s.move_targets(users).into_iter().map(|(_, p)| p).collect();
        assert_eq!(names, ["/ (gốc)"]);
        let names: Vec<String> = s.move_targets(ping).into_iter().map(|(_, p)| p).collect();
        assert_eq!(names, ["/ (gốc)", "Users", "Users / Admin"]);
        s.move_into(ping, Some(users));
        assert_eq!(s.collection.locate(ping).unwrap().0, Some(users));
    }

    #[test]
    fn find_matches_case_sensitive_and_not() {
        let text = "Hà Nội, HÀ NỘI, hà nội; abcABC";
        assert_eq!(find_matches(text, "Hà", true), vec![(0, 3)]);
        let all = find_matches(text, "hà nội", false);
        assert_eq!(all.len(), 3);
        for (s, e) in &all {
            assert!(text[*s..*e].to_lowercase() == "hà nội", "{}", &text[*s..*e]);
        }
        assert_eq!(find_matches(text, "abc", false).len(), 2);
        assert_eq!(find_matches(text, "abc", true).len(), 1);
        assert!(find_matches(text, "", false).is_empty());
        assert!(find_matches(text, "không có", false).is_empty());
    }

    #[test]
    fn find_matches_does_not_overlap_and_is_capped() {
        assert_eq!(find_matches("aaaa", "aa", false), vec![(0, 2), (2, 4)]);
        assert_eq!(find_matches("aaaa", "aa", true), vec![(0, 2), (2, 4)]);
        let big = "x".repeat(MAX_MATCHES + 50);
        assert_eq!(find_matches(&big, "x", false).len(), MAX_MATCHES);
        assert_eq!(find_matches(&big, "X", false).len(), MAX_MATCHES);
    }

    #[test]
    fn search_navigation_wraps_and_recomputes_on_new_response() {
        let mut s = Search {
            query: "a".into(),
            ..Default::default()
        };
        s.refresh("a-b-a-a", 1);
        assert_eq!(s.matches.len(), 3);
        assert!(s.scroll_pending);
        s.prev();
        assert_eq!(s.current, 2);
        s.next();
        assert_eq!(s.current, 0);

        // Cùng query, cùng response: không tính lại (giữ vị trí hiện tại).
        s.next();
        s.refresh("a-b-a-a", 1);
        assert_eq!(s.current, 1);

        // Response mới: tính lại từ đầu.
        s.refresh("bbb a", 2);
        assert_eq!(s.matches, vec![(4, 5)]);
        assert_eq!(s.current, 0);

        s.close();
        assert!(!s.open && s.matches.is_empty());
    }

    #[test]
    fn response_json_keeps_server_key_order() {
        let v = ResponseView::from_data(data(r#"{"z":1,"a":2,"m":3}"#, "application/json"));
        assert!(v.is_json);
        assert_eq!(v.body, "{\n  \"z\": 1,\n  \"a\": 2,\n  \"m\": 3\n}");
        let v = ResponseView::from_data(data("xin chào", "text/plain"));
        assert!(!v.is_json);
        assert_eq!(v.body, "xin chào");
    }

    #[test]
    fn format_body_json_only_touches_valid_json() {
        let mut e = Editor {
            body: r#"{"b":1,"a":[true,null]}"#.into(),
            ..Default::default()
        };
        assert!(e.format_body_json());
        assert_eq!(
            e.body,
            "{\n  \"b\": 1,\n  \"a\": [\n    true,\n    null\n  ]\n}"
        );
        assert!(!e.format_body_json(), "đã đẹp thì không đổi");

        for raw in ["a=1&b=2", "{\"a\":", "", "nội dung thường"] {
            let mut e = Editor {
                body: raw.into(),
                ..Default::default()
            };
            assert!(!e.format_body_json());
            assert_eq!(e.body, raw);
        }
    }

    #[test]
    fn selecting_request_with_compact_json_body_formats_it() {
        let (mut s, _, list, _) = state();
        s.collection.request_mut(list).unwrap().spec.body = Some(r#"{"a":1}"#.into());
        s.select(list);
        assert_eq!(s.editor.body, "{\n  \"a\": 1\n}");
        assert!(!s.dirty, "chỉ đổi khoảng trắng, không đánh dấu chưa lưu");
        assert_eq!(
            s.collection.request(list).unwrap().spec.body.as_deref(),
            Some("{\n  \"a\": 1\n}")
        );
    }

    #[test]
    fn curl_with_bearer_fills_auth_tab_not_headers() {
        let (mut s, _, list, _) = state();
        s.select(list);
        assert!(s.import_curl("curl http://h -H 'Authorization: Bearer abc.def.ghi' -H 'X: 1'"));
        assert_eq!(s.editor.auth, AuthMode::Bearer);
        assert_eq!(s.editor.token, "abc.def.ghi");
        let names: Vec<_> = s.editor.headers.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(
            names,
            ["X"],
            "không giữ header Authorization trùng với tab Auth"
        );
        assert_eq!(
            s.collection.request(list).unwrap().spec.auth,
            Some(Auth::Bearer {
                token: "abc.def.ghi".into()
            })
        );
        // Copy as cURL vẫn gửi đúng token.
        assert!(
            s.copy_as_curl()
                .contains("-H 'Authorization: Bearer abc.def.ghi'")
        );
    }

    #[test]
    fn editor_round_trips_auth_kind_and_form() {
        let spec = RequestSpec {
            method: "POST".into(),
            url: "http://h".into(),
            auth: Some(Auth::Bearer { token: "t".into() }),
            body_kind: Some(BodyKind::Multipart),
            form: vec![
                FormField::text("a", "1"),
                FormField {
                    enabled: false,
                    ..FormField::file("f", "C:/a.png")
                },
            ],
            ..Default::default()
        };
        assert_eq!(Editor::from_spec("x", &spec).to_spec(), spec);
    }

    #[test]
    fn old_files_without_body_kind_show_inferred_kind() {
        let mut spec = RequestSpec::get("http://h");
        assert_eq!(Editor::from_spec("x", &spec).body_kind, BodyKind::None);
        spec.body = Some(r#"{"a":1}"#.into());
        assert_eq!(Editor::from_spec("x", &spec).body_kind, BodyKind::Json);
        spec.body = Some("<a/>".into());
        assert_eq!(Editor::from_spec("x", &spec).body_kind, BodyKind::Xml);
        spec.body = Some("chữ".into());
        assert_eq!(Editor::from_spec("x", &spec).body_kind, BodyKind::Text);
    }

    #[test]
    fn auto_headers_follow_kind_and_yield_to_user_headers() {
        let mut e = Editor {
            body: "x".into(),
            ..Default::default()
        };
        let ct = |e: &Editor| {
            e.auto_headers()
                .into_iter()
                .find(|h| h.name == "Content-Type")
                .map(|h| h.value)
        };
        assert_eq!(ct(&e), None, "kiểu Không có thì không có Content-Type");
        e.body_kind = BodyKind::Json;
        assert_eq!(ct(&e).as_deref(), Some("application/json"));
        e.body_kind = BodyKind::Xml;
        assert_eq!(ct(&e).as_deref(), Some("application/xml"));
        e.body_kind = BodyKind::Text;
        assert_eq!(ct(&e).as_deref(), Some("text/plain; charset=utf-8"));
        e.body_kind = BodyKind::Form;
        assert_eq!(ct(&e).as_deref(), Some("application/x-www-form-urlencoded"));
        e.body_kind = BodyKind::Multipart;
        assert!(ct(&e).unwrap().starts_with("multipart/form-data"));
        e.headers.push(HeaderRow {
            enabled: true,
            name: "content-type".into(),
            value: "application/vnd.x".into(),
        });
        assert_eq!(ct(&e), None, "header tự đặt thắng");

        e.auth = AuthMode::Bearer;
        e.token = "t".into();
        assert!(!e.auth_overridden_by_header());
        e.headers.push(HeaderRow {
            enabled: true,
            name: "Authorization".into(),
            value: "Basic x".into(),
        });
        assert!(e.auth_overridden_by_header());
        assert!(e.auto_headers().is_empty());
    }

    #[test]
    fn import_curl_formats_json_body_but_not_form_body() {
        let (mut s, _, list, _) = state();
        s.select(list);
        assert!(s.import_curl(r#"curl http://h --json '{"x":1}'"#));
        assert_eq!(s.editor.body, "{\n  \"x\": 1\n}");
        assert!(s.import_curl("curl http://h -d 'a=1&b=2'"));
        assert_eq!(s.editor.body, "a=1&b=2");
    }

    #[test]
    fn draft_can_be_saved_into_collection() {
        let (mut s, users, ..) = state();
        s.editor.url = "http://h/new".into();
        s.save_draft_as(Some(users), "Mới".into());
        let id = s.selected.unwrap();
        assert_eq!(s.collection.path_of(id).unwrap(), ["Users", "Mới"]);
        assert!(s.dirty);
    }

    fn multipart_state() -> (AppState, ItemId) {
        let (mut s, _, list, _) = state();
        s.select(list);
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
        s.commit_editor();
        s.dirty = false;
        (s, list)
    }

    #[test]
    fn picked_file_fills_form_row_and_commits() {
        let (mut s, list) = multipart_state();
        s.request_pick(PickTarget::FormRow(1));
        assert_eq!(s.pick_requests, [PickTarget::FormRow(1)]);
        assert_eq!(s.picking, Some(PickTarget::FormRow(1)));

        s.apply_pick(
            PickTarget::FormRow(1),
            Some(PathBuf::from("C:\\ảnh đại diện.png")),
        );
        assert_eq!(s.picking, None);
        assert_eq!(s.editor.form[1].value, "C:\\ảnh đại diện.png");
        assert!(s.editor.form[1].file);
        assert!(s.dirty);
        let spec = &s.collection.request(list).unwrap().spec;
        assert!(spec.form[1].file);
        assert_eq!(spec.form[1].value, "C:\\ảnh đại diện.png");
    }

    #[test]
    fn picking_turns_text_row_into_file_row() {
        let (mut s, _) = multipart_state();
        s.request_pick(PickTarget::FormRow(0));
        s.apply_pick(PickTarget::FormRow(0), Some(PathBuf::from("/tmp/a.txt")));
        assert!(s.editor.form[0].file);
        assert_eq!(s.editor.form[0].value, "/tmp/a.txt");
    }

    #[test]
    fn cancelled_pick_changes_nothing() {
        let (mut s, _) = multipart_state();
        s.request_pick(PickTarget::FormRow(0));
        s.apply_pick(PickTarget::FormRow(0), None);
        assert_eq!(s.picking, None);
        assert_eq!(s.editor.form[0].value, "hi");
        assert!(!s.editor.form[0].file);
        assert!(!s.dirty);
    }

    #[test]
    fn only_one_dialog_at_a_time_and_stale_results_ignored() {
        let (mut s, _) = multipart_state();
        s.request_pick(PickTarget::FormRow(1));
        s.request_pick(PickTarget::FormRow(0)); // đang mở hộp thoại: bỏ qua
        assert_eq!(s.pick_requests, [PickTarget::FormRow(1)]);

        // Kết quả không khớp hộp thoại đang mở: bỏ qua.
        s.apply_pick(PickTarget::FormRow(0), Some(PathBuf::from("x")));
        assert_eq!(s.editor.form[0].value, "hi");
        assert_eq!(s.picking, Some(PickTarget::FormRow(1)));

        // Dòng đã bị xoá trong lúc chọn: không panic, không đổi gì.
        s.editor.form.truncate(1);
        s.apply_pick(PickTarget::FormRow(1), Some(PathBuf::from("y")));
        assert_eq!(s.picking, None);
        assert_eq!(s.editor.form.len(), 1);
    }

    #[test]
    fn export_then_import_adds_folder_and_marks_dirty() {
        let (mut s, ..) = state();
        let dir = std::env::temp_dir().join(format!("rest_tool-gui-exch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        s.collection_path = dir.join("api.json");
        let before = s.collection.request_count();

        for f in Format::ALL {
            let path = s.export_path(f);
            assert!(path.ends_with(&format!("api{}", f.extension())), "{path}");
            assert!(s.export_to(Path::new(&path), f));
            assert!(!s.status.as_ref().unwrap().is_error);
            s.dirty = false;
            assert!(s.import_from(Path::new(&path), None));
            assert!(s.dirty);
            assert!(s.status.as_ref().unwrap().text.contains("Đã nhập"));
        }
        // Mỗi vòng xuất cả collection (kể cả phần đã nhập) rồi nhập lại: số request nhân đôi.
        assert_eq!(s.collection.request_count(), before * 8);

        // File hỏng: báo lỗi, collection không đổi.
        let bad = dir.join("hong.xml");
        std::fs::write(&bad, "<collection>").unwrap();
        s.dirty = false;
        assert!(!s.import_from(&bad, None));
        assert!(s.status.as_ref().unwrap().is_error);
        assert!(!s.dirty);
        assert_eq!(s.collection.request_count(), before * 8);

        // Picker điền đường dẫn vào hộp thoại Import.
        s.dialog = Some(Dialog::ImportCollection {
            path: String::new(),
            format: None,
        });
        s.request_pick(PickTarget::Import);
        s.apply_pick(PickTarget::Import, Some(bad.clone()));
        assert!(matches!(
            &s.dialog,
            Some(Dialog::ImportCollection { path, .. }) if Path::new(path) == bad
        ));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn warnings_are_shortened_for_status_line() {
        let w: Vec<String> = (1..=5).map(|i| format!("w{i}")).collect();
        assert_eq!(with_warnings("ok".into(), &[]), "ok");
        assert_eq!(
            with_warnings("ok".into(), &w),
            "ok — cảnh báo: w1; w2; w3 (+2)"
        );
    }

    #[test]
    fn picked_collection_path_goes_into_open_dialog() {
        let (mut s, ..) = state();
        s.dialog = Some(Dialog::OpenCollection {
            path: "cu.json".into(),
        });
        s.request_pick(PickTarget::Collection);
        s.apply_pick(
            PickTarget::Collection,
            Some(PathBuf::from("D:\\bộ sưu tập.json")),
        );
        assert!(matches!(
            &s.dialog,
            Some(Dialog::OpenCollection { path }) if path == "D:\\bộ sưu tập.json"
        ));

        // Hộp thoại "Mở collection" đã đóng: kết quả bị bỏ qua.
        s.dialog = None;
        s.request_pick(PickTarget::Collection);
        s.apply_pick(PickTarget::Collection, Some(PathBuf::from("z.json")));
        assert!(s.dialog.is_none());
    }

    #[test]
    fn apply_settings_validates_trims_and_reports_change() {
        use rest_tool_core::{ProxyMode, ProxySettings};
        let mut s = AppState::new(PathBuf::from("x.json"), Collection::new("c"));
        assert_eq!(
            s.settings.proxy.mode,
            ProxyMode::Auto,
            "mặc định tự phát hiện"
        );

        // Custom thiếu địa chỉ: từ chối, giữ nguyên cài đặt cũ.
        let bad = Settings {
            proxy: ProxySettings::custom("  "),
        };
        assert_eq!(s.apply_settings(bad.clone()), Err(bad));
        assert_eq!(s.settings.proxy.mode, ProxyMode::Auto);

        let mut good = Settings {
            proxy: ProxySettings::custom(" http://p:8080 "),
        };
        good.proxy.bypass = " localhost ".into();
        assert_eq!(s.apply_settings(good), Ok(true));
        assert_eq!(s.settings.proxy.url, "http://p:8080");
        assert_eq!(s.settings.proxy.bypass, "localhost");
        assert_eq!(s.apply_settings(s.settings.clone()), Ok(false));

        assert_eq!(
            s.apply_settings(Settings {
                proxy: ProxySettings::off()
            }),
            Ok(true)
        );
        assert_eq!(s.settings.proxy.mode, ProxyMode::Off);
    }

    #[test]
    fn settings_file_roundtrip_and_tolerates_bad_json() {
        use rest_tool_core::ProxySettings;
        let s = Settings {
            proxy: ProxySettings::custom("http://p:8080"),
        };
        assert_eq!(Settings::parse(&s.to_json()), s);
        assert_eq!(Settings::parse("không phải json"), Settings::default());
        assert_eq!(Settings::parse("{}"), Settings::default());
    }

    fn sio_state() -> (AppState, ItemId, ItemId) {
        let mut c = Collection::new("T");
        c.add_environment("Dev").unwrap();
        let dev = c.environment_mut("Dev").unwrap();
        dev.set("host", "http://h:1");
        dev.set("who", "An");
        c.active_env = Some("Dev".into());
        let chat = c
            .add_request(
                None,
                "Chat",
                RequestSpec {
                    method: SOCKET_IO.into(),
                    url: "{{host}}".into(),
                    socketio: Some(Box::new(SocketIoSpec {
                        namespace: "/chat".into(),
                        event: "say".into(),
                        args: vec![
                            SioArg::json(r#"{"from":"{{who}}"}"#),
                            SioArg::text("chào {{who}}"),
                        ],
                        ack: true,
                        ..Default::default()
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
        let ping = c
            .add_request(None, "Ping", RequestSpec::get("http://h/ping"))
            .unwrap();
        (AppState::new(PathBuf::from("t.json"), c), chat, ping)
    }

    /// Chọn `chat`, kết nối và vào namespace; trả về id kết nối.
    fn connected(s: &mut AppState, chat: ItemId) -> u64 {
        s.select(chat);
        s.sio_connect();
        let Some(SioOut::Connect(id, _)) = s.sio_outbox.pop() else {
            panic!("phải là Connect")
        };
        s.receive_sio(
            id,
            SioEvent::Connected {
                namespace: "/chat".into(),
                sid: "abc".into(),
            },
        );
        id
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn editor_keeps_socketio_config_only_for_socketio_method() {
        let (mut s, chat, _) = sio_state();
        s.select(chat);
        assert!(s.editor.is_socketio());
        assert_eq!(s.editor.sio.namespace, "/chat");
        assert_eq!(s.editor.sio.args.len(), 2);
        assert_eq!(
            s.editor.to_spec().socketio,
            s.collection.request(chat).unwrap().spec.socketio
        );

        s.editor.sio.args.push(SioArg::json("3"));
        s.editor.sio.listen.push(SioListen::new("news"));
        s.commit_editor();
        assert!(s.dirty);
        let saved = s
            .collection
            .request(chat)
            .unwrap()
            .spec
            .socketio
            .clone()
            .unwrap();
        assert_eq!(saved.args[2], SioArg::json("3"));
        assert_eq!(saved.listen, [SioListen::new("news")]);

        s.editor.method = "GET".into();
        assert_eq!(s.editor.to_spec().socketio, None);
    }

    #[test]
    fn socketio_connect_emit_receive_and_close() {
        let (mut s, chat, _) = sio_state();
        s.select(chat);

        // Ctrl+Enter (send) với request Socket.IO: kết nối, không gửi HTTP.
        s.send();
        assert!(s.outbox.is_empty());
        let SioOut::Connect(id, spec) = s.sio_outbox.remove(0) else {
            panic!("phải là Connect")
        };
        assert_eq!(spec.url, "http://h:1", "biến đã được thay");
        assert_eq!(s.sio.conn, Some(id));
        assert_eq!(s.sio.owner, Some(chat));
        s.send(); // đang kết nối dở: không làm gì
        assert!(s.sio_outbox.is_empty());

        s.receive_sio(
            id,
            SioEvent::Connected {
                namespace: "/chat".into(),
                sid: "abc".into(),
            },
        );
        assert!(s.sio.connected);
        assert_eq!(s.sio.log[1].title, "Đã kết nối http://h:1");
        assert_eq!(s.sio.log[1].note, "namespace /chat");

        // Đã kết nối: send = emit event đang soạn với mọi Arg, biến thay lúc emit.
        s.send();
        assert_eq!(
            s.sio_outbox.remove(0),
            SioOut::Command(
                id,
                SioCommand::Emit {
                    event: "say".into(),
                    args: vec![SioArg::json(r#"{"from":"An"}"#), SioArg::text("chào An")],
                    ack: true,
                }
            )
        );

        s.receive_sio(
            id,
            SioEvent::Sent {
                name: "say".into(),
                args: strs(&[r#"{"from":"An"}"#, r#""chào An""#]),
                ack_id: Some(0),
            },
        );
        s.receive_sio(
            id,
            SioEvent::Ack {
                id: 0,
                args: strs(&[r#"{"ok":true}"#]),
            },
        );
        s.receive_sio(
            id,
            SioEvent::Event {
                name: "news".into(),
                args: strs(&["\"x\"", "2"]),
                ack_id: Some(4),
            },
        );
        // Sự kiện của kết nối khác bị bỏ qua.
        s.receive_sio(id + 1, SioEvent::Notice("cũ".into()));
        let dirs: Vec<SioDir> = s.sio.log.iter().map(|l| l.dir).collect();
        assert_eq!(
            dirs,
            [
                SioDir::Info,
                SioDir::Info,
                SioDir::Out,
                SioDir::In,
                SioDir::In
            ]
        );
        let sent = &s.sio.log[2];
        assert_eq!(
            (sent.title.as_str(), sent.note.as_str()),
            ("say", "chờ ack #0")
        );
        assert_eq!(sent.args, ["{\n  \"from\": \"An\"\n}", "chào An"]);
        assert_eq!(sent.preview, r#"{"from": "An"}, chào An"#);
        // Ack hiện dưới tên event đã emit.
        let ack = &s.sio.log[3];
        assert_eq!((ack.title.as_str(), ack.note.as_str()), ("say", "ack #0"));
        assert_eq!(ack.args, ["{\n  \"ok\": true\n}"]);
        let news = &s.sio.log[4];
        assert_eq!(news.note, "server chờ ack #4");
        assert_eq!(news.preview, "x, 2");
        assert_eq!(news.time.len(), 8, "{}", news.time);

        s.sio_disconnect();
        assert_eq!(
            s.sio_outbox.remove(0),
            SioOut::Command(id, SioCommand::Disconnect)
        );
        s.receive_sio(id, SioEvent::Closed("đã ngắt kết nối".into()));
        assert_eq!(s.sio.conn, None);
        assert!(!s.sio.connected);
        let last = s.sio.log.back().unwrap();
        assert_eq!(
            (last.dir, last.title.as_str()),
            (SioDir::Info, "Đã ngắt kết nối")
        );
        assert_eq!(last.args, ["đã ngắt kết nối"]);
    }

    #[test]
    fn emit_needs_connection_event_name_and_valid_json_args() {
        let (mut s, chat, _) = sio_state();
        s.select(chat);
        s.sio_emit();
        assert!(s.sio_outbox.is_empty());
        assert!(s.status.take().unwrap().is_error);

        connected(&mut s, chat);
        s.editor.sio.event = "  ".into();
        s.sio_emit();
        assert!(s.sio_outbox.is_empty());
        assert!(s.status.take().unwrap().is_error);

        s.editor.sio.event = "say".into();
        s.editor.sio.args = vec![SioArg::text("ok"), SioArg::json("{sai")];
        s.sio_emit();
        assert!(s.sio_outbox.is_empty());
        let st = s.status.take().unwrap();
        assert!(st.is_error && st.text.contains("Arg 2"), "{}", st.text);

        // Không có Arg: emit không tham số.
        s.editor.sio.args.clear();
        s.sio_emit();
        assert!(matches!(
            s.sio_outbox.pop(),
            Some(SioOut::Command(_, SioCommand::Emit { args, .. })) if args.is_empty()
        ));
    }

    #[test]
    fn events_tab_list_hides_other_events_and_counts_them() {
        let (mut s, chat, _) = sio_state();
        let id = connected(&mut s, chat);
        let ev = |name: &str| SioEvent::Event {
            name: name.into(),
            args: vec![],
            ack_id: None,
        };
        s.receive_sio(id, ev("a"));
        assert_eq!(
            s.sio.log.back().unwrap().title,
            "a",
            "danh sách rỗng: hiện mọi event"
        );

        s.editor.sio.listen = vec![
            SioListen::new("news"),
            SioListen {
                name: "a".into(),
                enabled: false,
            },
        ];
        s.receive_sio(id, ev("a"));
        s.receive_sio(id, ev("news"));
        s.receive_sio(id, ev("b"));
        let titles: Vec<&str> = s.sio.log.iter().map(|l| l.title.as_str()).collect();
        assert_eq!(&titles[2..], ["a", "news"]);
        assert_eq!(s.sio.hidden, 2);
    }

    #[test]
    fn response_filter_and_search() {
        let (mut s, chat, _) = sio_state();
        let id = connected(&mut s, chat);
        s.receive_sio(
            id,
            SioEvent::Sent {
                name: "say".into(),
                args: strs(&[r#""Hà Nội""#]),
                ack_id: None,
            },
        );
        s.receive_sio(
            id,
            SioEvent::Event {
                name: "news".into(),
                args: strs(&[r#"{"city":"Huế"}"#]),
                ack_id: None,
            },
        );
        let all = s.sio.visible();
        assert_eq!(all.len(), 4);
        s.sio.filter = SioFilter::Sent;
        assert_eq!(s.sio.visible(), [2]);
        s.sio.filter = SioFilter::Received;
        assert_eq!(s.sio.visible(), [3]);
        s.sio.filter = SioFilter::All;
        s.sio.search = "HUẾ".into();
        assert_eq!(
            s.sio.visible(),
            [3],
            "tìm cả trong tham số, không phân biệt hoa thường"
        );
        s.sio.search = "say".into();
        assert_eq!(s.sio.visible(), [2]);
        s.sio.search = "không có".into();
        assert!(s.sio.visible().is_empty());
    }

    #[test]
    fn selecting_another_request_disconnects_and_clears_log() {
        let (mut s, chat, ping) = sio_state();
        s.select(chat);
        s.sio_connect();
        let SioOut::Connect(id, _) = s.sio_outbox.remove(0) else {
            panic!()
        };
        s.select(chat); // chọn lại chính nó: giữ kết nối
        assert_eq!(s.sio.conn, Some(id));
        assert!(s.sio_outbox.is_empty());

        s.select(ping);
        assert_eq!(
            s.sio_outbox.remove(0),
            SioOut::Command(id, SioCommand::Disconnect)
        );
        assert_eq!(s.sio.conn, None);
        assert!(s.sio.log.is_empty());
        // Sự kiện đến muộn của kết nối đã bỏ không làm gì.
        s.receive_sio(id, SioEvent::Closed("x".into()));
        assert!(s.sio.log.is_empty());
    }

    #[test]
    fn connect_error_and_unexpected_close_are_errors() {
        let (mut s, chat, _) = sio_state();
        s.select(chat);
        s.sio_connect();
        let SioOut::Connect(id, _) = s.sio_outbox.remove(0) else {
            panic!()
        };
        s.receive_sio(id, SioEvent::ConnectError("unauthorized".into()));
        s.receive_sio(id, SioEvent::Closed("server từ chối namespace".into()));
        let last: Vec<SioDir> = s.sio.log.iter().skip(1).map(|l| l.dir).collect();
        assert_eq!(last, [SioDir::Error, SioDir::Error]);
        assert_eq!(s.sio.log[1].args, ["unauthorized"]);
        assert_eq!(s.sio.log[1].note, "connect_error");
    }

    #[test]
    fn sio_log_is_capped_in_lines_and_size() {
        let mut log = SioState::default();
        for i in 0..MAX_SIO_LINES + 5 {
            log.push(SioDir::In, format!("e{i}"), "", &[]);
        }
        assert_eq!(log.log.len(), MAX_SIO_LINES);
        assert_eq!(log.dropped, 5);
        assert_eq!(log.log[0].title, "e5");

        let big = format!("\"{}\"", "ạ".repeat(MAX_SIO_TEXT));
        log.push(SioDir::In, "big", "", std::slice::from_ref(&big));
        let line = log.log.back().unwrap();
        assert!(
            line.args[0].len() < MAX_SIO_TEXT + 100,
            "{}",
            line.args[0].len()
        );
        assert!(line.args[0].ends_with(&format!("(cắt, tổng {} byte)", big.len())));
        assert!(line.preview.chars().count() <= SIO_PREVIEW_CHARS + 1);
        log.clear();
        assert!(log.log.is_empty() && log.dropped == 0 && log.hidden == 0);
    }

    #[test]
    fn clock_is_hh_mm_ss() {
        let t = clock();
        let parts: Vec<u32> = t.split(':').map(|p| p.parse().unwrap()).collect();
        assert_eq!(parts.len(), 3);
        assert!(parts[0] < 24 && parts[1] < 60 && parts[2] < 61, "{t}");
    }
}
