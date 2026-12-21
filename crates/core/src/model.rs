use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub name: String,
    pub value: String,
}

impl Header {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }

    /// Phân tích dạng `"Tên: giá trị"` như `curl -H`.
    pub fn parse(raw: &str) -> Option<Self> {
        let (name, value) = raw.split_once(':')?;
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        Some(Self::new(name, value.trim()))
    }
}

/// Kiểu xác thực của request (tab Auth).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Auth {
    /// `Authorization: Bearer <token>` — dùng cho JWT và các access token khác.
    Bearer { token: String },
}

/// Kiểu dữ liệu của body; quyết định cách gửi body và Content-Type tự động.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BodyKind {
    /// Không gửi body.
    None,
    /// `body` gửi nguyên văn, Content-Type `text/plain`.
    Text,
    /// `body` gửi nguyên văn, Content-Type `application/json`.
    Json,
    /// `body` gửi nguyên văn, Content-Type `application/xml`.
    Xml,
    /// Các dòng `form` mã hoá thành `a=1&b=2`, Content-Type `application/x-www-form-urlencoded`.
    Form,
    /// Các dòng `form` gửi dạng `multipart/form-data` (dòng `file` đọc từ đường dẫn).
    Multipart,
}

impl BodyKind {
    pub const ALL: [BodyKind; 6] = [
        BodyKind::None,
        BodyKind::Text,
        BodyKind::Json,
        BodyKind::Xml,
        BodyKind::Form,
        BodyKind::Multipart,
    ];

    /// Body dạng chữ (sửa trong ô text), ngược với dạng bảng (form/multipart).
    pub fn is_raw(self) -> bool {
        matches!(self, BodyKind::Text | BodyKind::Json | BodyKind::Xml)
    }
}

/// Một dòng của body form-urlencoded hoặc multipart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormField {
    pub name: String,
    /// Giá trị chữ, hoặc đường dẫn file khi `file` = true (chỉ dùng cho multipart).
    pub value: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub file: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

impl FormField {
    pub fn text(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            file: false,
            enabled: true,
        }
    }

    pub fn file(name: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            file: true,
            ..Self::text(name, path)
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}
fn is_true(b: &bool) -> bool {
    *b
}
fn yes() -> bool {
    true
}

/// Một request cần gửi. Đây cũng là định dạng lưu trong collection.
///
/// Các trường `auth`, `body_kind`, `form` có giá trị mặc định nên file collection cũ vẫn đọc được,
/// và không được ghi ra file khi rỗng.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestSpec {
    #[serde(default = "default_method")]
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<Header>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    /// `None` = tự nhận diện (xem `prepare::effective_kind`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_kind: Option<BodyKind>,
    /// Dòng của body form-urlencoded / multipart.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub form: Vec<FormField>,
    /// Cấu hình Socket.IO, dùng khi `method` là [`SOCKET_IO`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Box: request HTTP (đa số) chỉ tốn một con trỏ thay vì cả struct.
    pub socketio: Option<Box<SocketIoSpec>>,
    /// Header / query param đang bỏ tích: lưu để không mất, nhưng không bao giờ được gửi.
    /// Box: request không có dòng tắt (đa số) chỉ tốn một con trỏ, file không ghi gì thêm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled: Option<Box<Disabled>>,
}

/// Các dòng đang bỏ tích của một request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disabled {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<DisabledRow>,
    /// Query param (param đang bật nằm trong `url`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<DisabledRow>,
}

impl Disabled {
    pub fn is_empty(&self) -> bool {
        self.headers.is_empty() && self.params.is_empty()
    }
}

/// Một dòng bỏ tích, `pos` là vị trí của nó trong danh sách đầy đủ (để hiện lại đúng chỗ).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisabledRow {
    pub pos: usize,
    pub name: String,
    #[serde(default)]
    pub value: String,
}

/// Giá trị `method` của request Socket.IO (không phải method HTTP).
pub const SOCKET_IO: &str = "SOCKET.IO";

/// Cấu hình kết nối Socket.IO và event soạn sẵn để emit. Trường rỗng = mặc định.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocketIoSpec {
    /// Path của server, rỗng = `/socket.io`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// Namespace, rỗng = lấy từ path của URL (như socket.io-client), không có thì `/`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub namespace: String,
    /// Payload auth (JSON) gửi lúc kết nối namespace.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub auth: String,
    /// Tên event soạn sẵn.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub event: String,
    /// Các tham số của event soạn sẵn (Arg 1, Arg 2... như Postman); rỗng = không tham số.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<SioArg>,
    /// Emit có chờ ack.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ack: bool,
    /// Event lắng nghe (tab Events). Rỗng = hiện mọi event server gửi.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listen: Vec<SioListen>,
}

/// Kiểu một tham số emit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SioArgKind {
    /// Gửi nguyên chữ như một chuỗi JSON.
    #[default]
    Text,
    /// Gửi như giá trị JSON (phải hợp lệ).
    Json,
}

fn is_text(k: &SioArgKind) -> bool {
    *k == SioArgKind::Text
}

/// Một tham số emit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SioArg {
    #[serde(default, skip_serializing_if = "is_text")]
    pub kind: SioArgKind,
    #[serde(default)]
    pub value: String,
}

impl SioArg {
    pub fn text(v: impl Into<String>) -> Self {
        Self {
            kind: SioArgKind::Text,
            value: v.into(),
        }
    }

    pub fn json(v: impl Into<String>) -> Self {
        Self {
            kind: SioArgKind::Json,
            value: v.into(),
        }
    }
}

/// Một event trong danh sách lắng nghe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SioListen {
    pub name: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

impl SioListen {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            enabled: true,
        }
    }
}

impl SocketIoSpec {
    /// Event `name` có được hiện không: danh sách rỗng (hoặc không mục nào bật) = mọi event.
    pub fn listens_to(&self, name: &str) -> bool {
        let mut on = self
            .listen
            .iter()
            .filter(|l| l.enabled && !l.name.trim().is_empty());
        let mut any = false;
        let hit = on.any(|l| {
            any = true;
            l.name.trim() == name
        });
        hit || !any
    }
}

impl RequestSpec {
    pub fn is_socketio(&self) -> bool {
        self.method.trim().eq_ignore_ascii_case(SOCKET_IO)
    }
}

fn default_method() -> String {
    "GET".to_string()
}

impl Default for RequestSpec {
    fn default() -> Self {
        Self {
            method: default_method(),
            url: String::new(),
            headers: Vec::new(),
            body: None,
            timeout_ms: None,
            auth: None,
            body_kind: None,
            form: Vec::new(),
            socketio: None,
            disabled: None,
        }
    }
}

impl RequestSpec {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            ..Self::default()
        }
    }
}

/// Kết quả trả về, đủ để hiển thị như Postman.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponseData {
    pub status: u16,
    pub headers: Vec<Header>,
    pub body: String,
    pub size_bytes: usize,
    pub elapsed_ms: u64,
    /// Bytes gốc khi response là ảnh (`Content-Type: image/*`, trừ SVG): khi đó `body` rỗng, để không
    /// giữ hai bản và không biến ảnh thành chuỗi vỡ. Không xuất ra JSON.
    #[serde(skip)]
    pub image: Option<Vec<u8>>,
}

/// Content-Type là ảnh dạng nhị phân (SVG là văn bản nên không tính).
pub fn is_binary_image(content_type: &str) -> bool {
    let ct = content_type.trim_start();
    ct.get(..6)
        .is_some_and(|p| p.eq_ignore_ascii_case("image/"))
        && !ct[6..].to_ascii_lowercase().starts_with("svg")
}

/// Response là ảnh: Content-Type `image/*` (trừ SVG), hoặc Content-Type không nói rõ (không có,
/// `application/octet-stream`, …: không phải văn bản/JSON/XML) mà bytes đầu là chữ ký PNG, JPEG, GIF,
/// WebP hay BMP. Nhiều CDN trả ảnh với `application/octet-stream`.
pub fn is_image_response(content_type: Option<&str>, bytes: &[u8]) -> bool {
    let ct = content_type.unwrap_or("").trim().to_ascii_lowercase();
    if is_binary_image(&ct) {
        return true;
    }
    let textual = ct.starts_with("text/")
        || [
            "json",
            "xml",
            "javascript",
            "html",
            "svg",
            "form",
            "yaml",
            "csv",
        ]
        .iter()
        .any(|t| ct.contains(t));
    !textual && has_image_signature(bytes)
}

/// Bytes đầu là chữ ký của một định dạng ảnh mà giao diện giải mã được.
pub fn has_image_signature(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG\r\n\x1a\n")
        || b.starts_with(&[0xFF, 0xD8, 0xFF])
        || b.starts_with(b"GIF87a")
        || b.starts_with(b"GIF89a")
        || (b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP"))
        || (b.starts_with(b"BM")
            && b.get(14..18).is_some_and(|h| {
                matches!(
                    u32::from_le_bytes([h[0], h[1], h[2], h[3]]),
                    12 | 40 | 52 | 56 | 108 | 124
                )
            }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_header_trims_spaces() {
        assert_eq!(
            Header::parse("Content-Type:  application/json "),
            Some(Header::new("Content-Type", "application/json"))
        );
    }

    #[test]
    fn parse_header_keeps_colons_in_value() {
        assert_eq!(
            Header::parse("X-Url: http://a:1"),
            Some(Header::new("X-Url", "http://a:1"))
        );
    }

    #[test]
    fn parse_header_rejects_missing_name() {
        assert_eq!(Header::parse(": value"), None);
        assert_eq!(Header::parse("no-colon"), None);
    }

    #[test]
    fn request_spec_defaults_from_json() {
        let spec: RequestSpec = serde_json::from_str(r#"{"url":"http://x"}"#).unwrap();
        assert_eq!(spec, RequestSpec::get("http://x"));
    }

    #[test]
    fn new_fields_are_omitted_when_empty_and_round_trip_when_set() {
        let plain = serde_json::to_string(&RequestSpec::get("http://x")).unwrap();
        assert!(!plain.contains("auth") && !plain.contains("body_kind") && !plain.contains("form"));

        let spec = RequestSpec {
            url: "http://x".into(),
            auth: Some(Auth::Bearer { token: "t".into() }),
            body_kind: Some(BodyKind::Multipart),
            form: vec![FormField::text("a", "1"), FormField::file("f", "C:/a.png")],
            ..Default::default()
        };
        let text = serde_json::to_string(&spec).unwrap();
        assert!(
            text.contains(r#""auth":{"type":"bearer","token":"t"}"#),
            "{text}"
        );
        assert!(text.contains(r#""body_kind":"multipart""#), "{text}");
        let back: RequestSpec = serde_json::from_str(&text).unwrap();
        assert_eq!(back, spec);
    }

    #[test]
    fn disabled_rows_are_omitted_when_none_and_round_trip_when_set() {
        let plain = serde_json::to_string(&RequestSpec::get("http://x")).unwrap();
        assert!(!plain.contains("disabled"), "{plain}");

        let spec = RequestSpec {
            disabled: Some(Box::new(Disabled {
                headers: vec![DisabledRow {
                    pos: 0,
                    name: "X-A".into(),
                    value: "1".into(),
                }],
                params: Vec::new(),
            })),
            ..RequestSpec::get("http://x")
        };
        let text = serde_json::to_string(&spec).unwrap();
        assert!(
            text.contains(r#""disabled":{"headers":[{"pos":0,"name":"X-A","value":"1"}]}"#),
            "{text}"
        );
        assert_eq!(serde_json::from_str::<RequestSpec>(&text).unwrap(), spec);
    }
}
