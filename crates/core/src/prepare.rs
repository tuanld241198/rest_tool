//! Từ `RequestSpec` ra đúng những gì sẽ gửi đi: kiểu body hiệu lực, header tự động
//! (Authorization từ tab Auth, Content-Type theo kiểu body) và nội dung body.
//!
//! Dùng chung cho `HttpClient`, `to_curl`, giao diện và CLI để mọi nơi cho cùng một kết quả.
//! Quy tắc: header người dùng tự đặt luôn thắng header tự động.

use crate::model::{Auth, BodyKind, FormField, Header, RequestSpec};

/// Giá trị header (không phân biệt hoa thường tên header).
pub fn header_value<'a>(headers: &'a [Header], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

/// Kiểu body thật sự dùng: `body_kind` nếu đã chọn, không thì tự nhận diện —
/// theo Content-Type tự đặt (nếu có), rồi theo nội dung.
pub fn effective_kind(spec: &RequestSpec) -> BodyKind {
    if let Some(kind) = spec.body_kind {
        return kind;
    }
    let has_form = spec.form.iter().any(|f| f.enabled && !f.name.is_empty());
    let body = spec.body.as_deref().unwrap_or("");
    let content_type = header_value(&spec.headers, "content-type");
    if body.is_empty() && has_form {
        return if spec.form.iter().any(|f| f.file) {
            BodyKind::Multipart
        } else {
            BodyKind::Form
        };
    }
    // Body rỗng: không gửi gì — trừ khi có body (rỗng) kèm Content-Type tự đặt, khi đó gửi body rỗng.
    if spec.body.is_none() || (body.is_empty() && content_type.is_none()) {
        return BodyKind::None;
    }
    if let Some(ct) = content_type {
        let ct = ct.to_ascii_lowercase();
        if ct.contains("json") {
            return BodyKind::Json;
        }
        if ct.contains("xml") {
            return BodyKind::Xml;
        }
        // Content-Type khác (form, multipart, text...) đi kèm body chữ: gửi nguyên văn.
        return BodyKind::Text;
    }
    if looks_like_json(body) {
        BodyKind::Json
    } else if body.trim_start().starts_with('<') {
        BodyKind::Xml
    } else {
        BodyKind::Text
    }
}

fn looks_like_json(body: &str) -> bool {
    matches!(body.trim_start().as_bytes().first(), Some(b'{' | b'['))
        && serde_json::from_str::<serde::de::IgnoredAny>(&crate::jsonc::strip(body)).is_ok()
}

/// Content-Type tự động theo kiểu body. Multipart trả `None`: thư viện HTTP tự đặt kèm `boundary`.
pub fn content_type_for(kind: BodyKind) -> Option<&'static str> {
    match kind {
        BodyKind::None | BodyKind::Multipart => None,
        BodyKind::Text => Some("text/plain; charset=utf-8"),
        BodyKind::Json => Some("application/json"),
        BodyKind::Xml => Some("application/xml"),
        BodyKind::Form => Some("application/x-www-form-urlencoded"),
    }
}

/// Header sẽ được thêm tự động khi gửi (người dùng chưa tự đặt header cùng tên).
pub fn auto_headers(spec: &RequestSpec) -> Vec<Header> {
    let mut out = Vec::new();
    if let Some(Auth::Bearer { token }) = &spec.auth
        && !token.trim().is_empty()
        && header_value(&spec.headers, "authorization").is_none()
    {
        out.push(Header::new(
            "Authorization",
            format!("Bearer {}", token.trim()),
        ));
    }
    let kind = effective_kind(spec);
    if header_value(&spec.headers, "content-type").is_none()
        && !matches!(payload(spec), Payload::None)
        && let Some(ct) = content_type_for(kind)
    {
        out.push(Header::new("Content-Type", ct));
    }
    out
}

/// Header cuối cùng: header tự đặt (giữ thứ tự) + header tự động.
pub fn final_headers(spec: &RequestSpec) -> Vec<Header> {
    let mut all = spec.headers.clone();
    all.extend(auto_headers(spec));
    all
}

/// Nội dung body sẽ gửi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    None,
    /// Chuỗi gửi nguyên văn (text/json/xml, hoặc form đã mã hoá).
    Raw(String),
    /// Các phần multipart (chỉ dòng đang bật, có tên).
    Multipart(Vec<FormField>),
}

pub fn payload(spec: &RequestSpec) -> Payload {
    let enabled = || {
        spec.form
            .iter()
            .filter(|f| f.enabled && !f.name.is_empty())
            .cloned()
    };
    match effective_kind(spec) {
        BodyKind::None => Payload::None,
        // JSON: bỏ comment `//` (Ctrl+/ trong giao diện) trước khi gửi.
        BodyKind::Json => match &spec.body {
            Some(b) => Payload::Raw(crate::jsonc::strip(b).into_owned()),
            None => Payload::None,
        },
        BodyKind::Text | BodyKind::Xml => match &spec.body {
            Some(b) => Payload::Raw(b.clone()),
            None => Payload::None,
        },
        BodyKind::Form => Payload::Raw(encode_form(enabled().filter(|f| !f.file))),
        BodyKind::Multipart => Payload::Multipart(enabled().collect()),
    }
}

/// Mã hoá form kiểu `application/x-www-form-urlencoded`: `tên=giá%20trị&...`.
pub fn encode_form(fields: impl IntoIterator<Item = FormField>) -> String {
    fields
        .into_iter()
        .map(|f| {
            format!(
                "{}={}",
                crate::curl::percent_encode(&f.name),
                crate::curl::percent_encode(&f.value)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(headers: &[(&str, &str)], body: Option<&str>) -> RequestSpec {
        RequestSpec {
            url: "http://h".into(),
            headers: headers.iter().map(|(k, v)| Header::new(*k, *v)).collect(),
            body: body.map(Into::into),
            ..Default::default()
        }
    }

    #[test]
    fn infers_kind_from_content_type_then_content() {
        assert_eq!(effective_kind(&spec(&[], None)), BodyKind::None);
        assert_eq!(effective_kind(&spec(&[], Some(""))), BodyKind::None);
        assert_eq!(
            effective_kind(&spec(&[], Some(r#"{"a":1}"#))),
            BodyKind::Json
        );
        assert_eq!(effective_kind(&spec(&[], Some("{ hỏng"))), BodyKind::Text);
        assert_eq!(effective_kind(&spec(&[], Some("  <a/>"))), BodyKind::Xml);
        assert_eq!(effective_kind(&spec(&[], Some("xin chào"))), BodyKind::Text);
        let ct = |v: &str| effective_kind(&spec(&[("content-type", v)], Some("x")));
        assert_eq!(ct("application/vnd.api+json"), BodyKind::Json);
        assert_eq!(ct("text/xml"), BodyKind::Xml);
        assert_eq!(ct("application/x-www-form-urlencoded"), BodyKind::Text);
    }

    #[test]
    fn explicit_kind_wins_over_inference() {
        let mut s = spec(&[], Some(r#"{"a":1}"#));
        s.body_kind = Some(BodyKind::Text);
        assert_eq!(effective_kind(&s), BodyKind::Text);
        s.body_kind = Some(BodyKind::None);
        assert_eq!(payload(&s), Payload::None);
        assert!(
            auto_headers(&s).is_empty(),
            "không body thì không Content-Type"
        );
    }

    #[test]
    fn auto_content_type_per_kind_unless_user_set_it() {
        let ct =
            |s: &RequestSpec| header_value(&final_headers(s), "content-type").map(String::from);
        assert_eq!(
            ct(&spec(&[], Some(r#"[1]"#))).as_deref(),
            Some("application/json")
        );
        assert_eq!(
            ct(&spec(&[], Some("<a/>"))).as_deref(),
            Some("application/xml")
        );
        assert_eq!(
            ct(&spec(&[], Some("hi"))).as_deref(),
            Some("text/plain; charset=utf-8")
        );
        assert_eq!(ct(&spec(&[], None)), None);
        let mine = spec(&[("Content-Type", "application/vnd.x+json")], Some("{}"));
        assert_eq!(ct(&mine).as_deref(), Some("application/vnd.x+json"));
        assert_eq!(
            final_headers(&mine).len(),
            1,
            "không thêm Content-Type thứ hai"
        );
    }

    #[test]
    fn bearer_auth_adds_header_unless_user_set_authorization() {
        let mut s = spec(&[], None);
        s.auth = Some(Auth::Bearer {
            token: " abc.def.ghi ".into(),
        });
        assert_eq!(
            auto_headers(&s),
            vec![Header::new("Authorization", "Bearer abc.def.ghi")]
        );
        s.auth = Some(Auth::Bearer { token: "  ".into() });
        assert!(auto_headers(&s).is_empty(), "token rỗng thì không gửi");
        let mut s = spec(&[("authorization", "Basic xyz")], None);
        s.auth = Some(Auth::Bearer { token: "t".into() });
        assert!(auto_headers(&s).is_empty(), "header tự đặt thắng");
    }

    #[test]
    fn form_and_multipart_payloads() {
        let mut s = spec(&[], None);
        s.form = vec![
            FormField::text("tên", "Hà Nội"),
            FormField::text("a", "1&2"),
            FormField {
                enabled: false,
                ..FormField::text("tắt", "x")
            },
            FormField::text("", "không tên"),
        ];
        assert_eq!(effective_kind(&s), BodyKind::Form);
        assert_eq!(
            payload(&s),
            Payload::Raw("t%C3%AAn=H%C3%A0%20N%E1%BB%99i&a=1%262".into())
        );
        assert_eq!(
            header_value(&final_headers(&s), "content-type"),
            Some("application/x-www-form-urlencoded")
        );

        s.form.push(FormField::file("ảnh", "C:/a.png"));
        assert_eq!(effective_kind(&s), BodyKind::Multipart);
        match payload(&s) {
            Payload::Multipart(parts) => {
                let names: Vec<_> = parts.iter().map(|p| p.name.as_str()).collect();
                assert_eq!(names, ["tên", "a", "ảnh"]);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            header_value(&final_headers(&s), "content-type"),
            None,
            "multipart để thư viện HTTP tự đặt kèm boundary"
        );
    }

    /// Task 026: body JSON có dòng comment `//` (Ctrl+/) gửi đi không còn comment, vẫn là JSON.
    #[test]
    fn json_comments_are_removed_before_sending() {
        let body = "{\n  \"a\": 1,\n  // \"b\": 2\n}";
        let mut s = spec(&[], Some(body));
        assert_eq!(
            effective_kind(&s),
            BodyKind::Json,
            "nhận diện cả khi có comment"
        );
        assert_eq!(payload(&s), Payload::Raw("{\n  \"a\": 1\n  \n}".into()));
        s.body_kind = Some(BodyKind::Json);
        assert_eq!(payload(&s), Payload::Raw("{\n  \"a\": 1\n  \n}".into()));
        // Kiểu Text gửi nguyên văn.
        s.body_kind = Some(BodyKind::Text);
        assert_eq!(payload(&s), Payload::Raw(body.into()));
    }
}
