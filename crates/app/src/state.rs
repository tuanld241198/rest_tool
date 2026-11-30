//! Trạng thái và hành động của giao diện, không phụ thuộc egui để test được không cần màn hình.

use std::path::{Path, PathBuf};

use rest_tool_core::{
    Collection, CollectionError, Header, Item, ItemId, RequestSpec, ResponseData, parse_curl,
    to_curl,
};

/// Body lớn hơn mức này chỉ hiển thị phần đầu, để giao diện không giữ và vẽ chuỗi khổng lồ.
pub const MAX_BODY_DISPLAY: usize = 512 * 1024;
/// Chỉ format đẹp JSON khi body nhỏ hơn mức này (parse JSON tốn RAM tạm thời).
pub const MAX_PRETTY_JSON: usize = 2 * 1024 * 1024;

pub const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HeaderRow {
    pub enabled: bool,
    pub name: String,
    pub value: String,
}

/// Bản đang sửa của request được chọn (hoặc request nháp khi chưa chọn gì).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editor {
    pub name: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<HeaderRow>,
    pub body: String,
    pub timeout_ms: Option<u64>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            name: "Request nháp".into(),
            method: "GET".into(),
            url: String::new(),
            headers: Vec::new(),
            body: String::new(),
            timeout_ms: None,
        }
    }
}

impl Editor {
    pub fn from_spec(name: &str, spec: &RequestSpec) -> Self {
        Self {
            name: name.to_string(),
            method: spec.method.clone(),
            url: spec.url.clone(),
            headers: spec
                .headers
                .iter()
                .map(|h| HeaderRow {
                    enabled: true,
                    name: h.name.clone(),
                    value: h.value.clone(),
                })
                .collect(),
            body: spec.body.clone().unwrap_or_default(),
            timeout_ms: spec.timeout_ms,
        }
    }

    /// Header tắt hoặc không có tên bị bỏ; body rỗng nghĩa là không có body.
    pub fn to_spec(&self) -> RequestSpec {
        RequestSpec {
            method: self.method.clone(),
            url: self.url.trim().to_string(),
            headers: self
                .headers
                .iter()
                .filter(|h| h.enabled && !h.name.trim().is_empty())
                .map(|h| Header::new(h.name.trim(), h.value.clone()))
                .collect(),
            body: (!self.body.is_empty()).then(|| self.body.clone()),
            timeout_ms: self.timeout_ms,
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
}

impl ResponseView {
    pub fn from_data(data: ResponseData) -> Self {
        let is_json = data
            .headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("content-type") && h.value.contains("json"))
            || matches!(data.body.trim_start().as_bytes().first(), Some(b'{' | b'['));

        let mut body = data.body;
        if is_json
            && body.len() <= MAX_PRETTY_JSON
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&body)
            && let Ok(pretty) = serde_json::to_string_pretty(&v)
        {
            body = pretty;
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
        Self {
            status: data.status,
            elapsed_ms: data.elapsed_ms,
            size_bytes: data.size_bytes,
            headers: data.headers,
            body,
            truncated,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseState {
    None,
    Waiting,
    Done(ResponseView),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub text: String,
    pub is_error: bool,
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
    ConfirmDelete {
        id: ItemId,
        label: String,
    },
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
    /// Request đang chờ gửi đi; App lấy ra và chuyển cho worker.
    pub outbox: Vec<(u64, RequestSpec)>,
    /// Giao diện tối (mặc định sáng).
    pub dark_mode: bool,
    in_flight: Option<u64>,
    next_job: u64,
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
            outbox: Vec::new(),
            dark_mode: false,
            in_flight: None,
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
        self.clear_selection();
        true
    }

    // --- Chọn và sửa ----------------------------------------------------------------

    pub fn select(&mut self, id: ItemId) {
        if let Some(r) = self.collection.request(id) {
            self.editor = Editor::from_spec(&r.name, &r.spec);
            self.selected = Some(id);
            self.response = ResponseState::None;
            self.curl_warnings.clear();
        }
    }

    fn clear_selection(&mut self) {
        self.selected = None;
        self.editor = Editor::default();
        self.response = ResponseState::None;
        self.curl_warnings.clear();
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
            self.selected = Some(id);
            self.editor.name = name;
        }
    }

    // --- curl -------------------------------------------------------------------------

    pub fn copy_as_curl(&self) -> String {
        to_curl(&self.editor.to_spec())
    }

    /// Đọc lệnh curl và điền vào editor (giữ tên request). Trả về false nếu không phải curl.
    pub fn import_curl(&mut self, text: &str) -> bool {
        match parse_curl(text) {
            Ok(parsed) => {
                let name = std::mem::take(&mut self.editor.name);
                self.editor = Editor::from_spec(&name, &parsed.spec);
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

    pub fn is_sending(&self) -> bool {
        self.in_flight.is_some()
    }

    pub fn send(&mut self) {
        if self.in_flight.is_some() {
            return;
        }
        let spec = self.editor.to_spec();
        if spec.url.is_empty() {
            self.error("Chưa nhập URL");
            return;
        }
        let job = self.next_job;
        self.next_job += 1;
        self.in_flight = Some(job);
        self.response = ResponseState::Waiting;
        self.outbox.push((job, spec));
    }

    /// Nhận kết quả từ worker. Kết quả của job cũ (không còn chờ) bị bỏ qua.
    pub fn receive(&mut self, job: u64, result: Result<ResponseData, String>) {
        if self.in_flight != Some(job) {
            return;
        }
        self.in_flight = None;
        self.response = match result {
            Ok(data) => ResponseState::Done(ResponseView::from_data(data)),
            Err(e) => ResponseState::Failed(e),
        };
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
    fn send_without_url_is_an_error() {
        let (mut s, ..) = state();
        s.send();
        assert!(s.outbox.is_empty());
        assert!(s.status.unwrap().is_error);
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
    fn draft_can_be_saved_into_collection() {
        let (mut s, users, ..) = state();
        s.editor.url = "http://h/new".into();
        s.save_draft_as(Some(users), "Mới".into());
        let id = s.selected.unwrap();
        assert_eq!(s.collection.path_of(id).unwrap(), ["Users", "Mới"]);
        assert!(s.dirty);
    }
}
