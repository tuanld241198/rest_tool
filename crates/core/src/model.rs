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

/// Một request cần gửi. Đây cũng là định dạng lưu trong collection.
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
}

fn default_method() -> String {
    "GET".to_string()
}

impl RequestSpec {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: default_method(),
            url: url.into(),
            headers: Vec::new(),
            body: None,
            timeout_ms: None,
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
}
