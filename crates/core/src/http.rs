use std::time::{Duration, Instant};

use reqwest::Method;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

use crate::encoding::{self, Decoded};
use crate::error::Error;
use crate::model::{FormField, Header, RequestSpec, ResponseData};
use crate::prepare::{self, Payload};
use crate::proxy::{ProxyMode, ProxySettings};

/// Dựng body multipart. Phần file được đọc hết vào RAM lúc gửi.
fn multipart_form(fields: Vec<FormField>) -> Result<reqwest::multipart::Form, Error> {
    // Tên trường/tên file có dấu: gửi UTF-8 nguyên văn (`name="ghi chú"`) như curl và trình duyệt.
    // Mặc định của reqwest là `name*=utf-8''…` (RFC 2231), nhiều server không hiểu.
    let mut form = reqwest::multipart::Form::new().percent_encode_noop();
    for f in fields {
        if f.file {
            let bytes = std::fs::read(&f.value).map_err(|e| Error::File {
                path: f.value.clone(),
                reason: e.to_string(),
            })?;
            let file_name = std::path::Path::new(&f.value)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| f.value.clone());
            let part = reqwest::multipart::Part::bytes(bytes)
                .file_name(file_name)
                .mime_str("application/octet-stream")?;
            form = form.part(f.name, part);
        } else {
            form = form.text(f.name, f.value);
        }
    }
    Ok(form)
}

/// Client HTTP dùng lại kết nối giữa các request.
#[derive(Debug, Clone)]
pub struct HttpClient {
    inner: reqwest::Client,
}

impl HttpClient {
    /// Client với proxy tự phát hiện (`ProxyMode::Auto`).
    pub fn new() -> Result<Self, Error> {
        Self::with_proxy(&ProxySettings::default())
    }

    /// Client theo cấu hình proxy. Đổi proxy thì tạo client mới (reqwest cố định proxy lúc build).
    pub fn with_proxy(proxy: &ProxySettings) -> Result<Self, Error> {
        let mut builder =
            reqwest::Client::builder().user_agent(format!("rest_tool/{}", crate::VERSION));
        // `Proxy::custom` được gọi cho mỗi request (HTTP và cả handshake WebSocket/Socket.IO):
        // host đi thẳng → `None`, còn lại → URL proxy. Gọi `proxy()` tắt proxy tự phát hiện của
        // reqwest, nên chế độ Auto tự đọc lại bằng cùng bộ đọc (`Matcher::from_system`).
        builder = match proxy.mode {
            ProxyMode::Off => builder.no_proxy(),
            ProxyMode::Custom => {
                proxy.validate().map_err(Error::Proxy)?;
                let target = reqwest::Url::parse(&proxy.normalized_url())
                    .map_err(|e| Error::Proxy(e.to_string()))?;
                let rules = proxy.clone();
                builder.proxy(reqwest::Proxy::custom(move |url| {
                    let host = url.host_str()?;
                    (!rules.goes_direct(host)).then(|| target.clone())
                }))
            }
            ProxyMode::Auto => {
                // Biến môi trường (+ cấu hình hệ thống khi bật feature `system-proxy`), đọc một lần.
                let detected = hyper_util::client::proxy::matcher::Matcher::from_system();
                let rules = proxy.clone();
                builder.proxy(reqwest::Proxy::custom(move |url| {
                    let host = url.host_str()?;
                    if rules.goes_direct(host) {
                        return None;
                    }
                    let uri: http::Uri = url.as_str().parse().ok()?;
                    detected.intercept(&uri).and_then(|i| intercept_url(&i))
                }))
            }
        };
        Ok(Self {
            inner: builder.build()?,
        })
    }

    pub async fn execute(&self, spec: &RequestSpec) -> Result<ResponseData, Error> {
        let method = Method::from_bytes(spec.method.trim().to_ascii_uppercase().as_bytes())
            .map_err(|_| Error::InvalidMethod(spec.method.clone()))?;

        // Header tự đặt + header tự động (Authorization từ tab Auth, Content-Type theo kiểu body).
        let mut req = self
            .inner
            .request(method, &spec.url)
            .headers(to_header_map(&prepare::final_headers(spec))?);
        match prepare::payload(spec) {
            Payload::None => {}
            Payload::Raw(body) => req = req.body(body),
            Payload::Multipart(fields) => req = req.multipart(multipart_form(fields)?),
        }
        if let Some(ms) = spec.timeout_ms {
            req = req.timeout(Duration::from_millis(ms));
        }

        let started = Instant::now();
        let resp = req.send().await.map_err(|e| classify(e, spec.timeout_ms))?;
        let status = resp.status().as_u16();
        let headers = resp
            .headers()
            .iter()
            .map(|(k, v)| Header::new(k.as_str(), String::from_utf8_lossy(v.as_bytes())))
            .collect();
        let encoding = resp
            .headers()
            .get(reqwest::header::CONTENT_ENCODING)
            .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| classify(e, spec.timeout_ms))?;
        let elapsed_ms = started.elapsed().as_millis() as u64;

        // Server nén body (thường do request có Accept-Encoding): giải nén để hiện đúng nội dung.
        // `size_bytes`: kích thước body sau giải nén (không giải nén được thì kích thước bản nén).
        let wire = bytes.len();
        let (size_bytes, body) = match encoding::decode(encoding.as_deref(), Vec::from(bytes)) {
            Decoded::Plain(b) | Decoded::Inflated(b) => (b.len(), into_text(b)),
            Decoded::Failed(msg) => (wire, msg),
        };
        Ok(ResponseData {
            status,
            headers,
            size_bytes,
            body,
            elapsed_ms,
        })
    }
}

impl HttpClient {
    /// Mở kết nối WebSocket (`ws://`, `wss://`, hoặc `http(s)://`) qua cùng client: cùng TLS và proxy.
    pub async fn websocket(
        &self,
        url: &str,
        headers: &[Header],
        timeout: Option<Duration>,
    ) -> Result<crate::ws::WebSocket, Error> {
        crate::ws::WebSocket::connect(&self.inner, url, headers, timeout).await
    }
}

/// URL proxy (kèm `user:pass` nếu có) từ kết quả của bộ đọc proxy môi trường/hệ thống.
fn intercept_url(i: &hyper_util::client::proxy::matcher::Intercept) -> Option<reqwest::Url> {
    let mut url = reqwest::Url::parse(&i.uri().to_string()).ok()?;
    let creds = match (i.basic_auth(), i.raw_auth()) {
        (Some(h), _) => {
            let b64 = h.to_str().ok()?.strip_prefix("Basic ")?;
            String::from_utf8(base64_decode(b64.trim())?).ok()?
        }
        (None, Some((u, p))) => format!("{u}:{p}"),
        (None, None) => return Some(url),
    };
    let (user, pass) = creds.split_once(':').unwrap_or((&creds, ""));
    url.set_username(user).ok()?;
    url.set_password(Some(pass)).ok()?;
    Some(url)
}

/// Giải mã base64 chuẩn (có hoặc không `=`). Chỉ dùng cho header `Proxy-Authorization` ngắn.
fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|&c| c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Byte → chuỗi. UTF-8 hợp lệ thì dùng luôn vùng nhớ đó (không sao chép); không thì thay ký tự lỗi.
fn into_text(b: Vec<u8>) -> String {
    String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

fn to_header_map(headers: &[Header]) -> Result<HeaderMap, Error> {
    let mut map = HeaderMap::with_capacity(headers.len());
    for h in headers {
        let name = HeaderName::from_bytes(h.name.as_bytes())
            .map_err(|_| Error::InvalidHeader(h.name.clone()))?;
        let value =
            HeaderValue::from_str(&h.value).map_err(|_| Error::InvalidHeader(h.name.clone()))?;
        map.append(name, value);
    }
    Ok(map)
}

fn classify(e: reqwest::Error, timeout_ms: Option<u64>) -> Error {
    if e.is_timeout() {
        Error::Timeout(timeout_ms.unwrap_or_default())
    } else if e.is_connect() {
        Error::Connect(e.to_string())
    } else {
        Error::Http(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper_util::client::proxy::matcher::Matcher;

    fn detected(proxy: &str) -> Option<reqwest::Url> {
        let m = Matcher::builder().all(proxy.to_string()).build();
        let uri: http::Uri = "http://api.example.com/x".parse().unwrap();
        intercept_url(&m.intercept(&uri)?)
    }

    #[test]
    fn intercept_url_keeps_proxy_credentials() {
        let u = detected("http://alice:p%40ss@proxy.local:3128").unwrap();
        assert_eq!(u.host_str(), Some("proxy.local"));
        assert_eq!(u.port(), Some(3128));
        assert_eq!(u.username(), "alice");
        assert_eq!(u.password(), Some("p%40ss"));
        let plain = detected("http://proxy.local:8080").unwrap();
        assert_eq!(plain.username(), "");
        assert_eq!(plain.password(), None);
    }

    #[test]
    fn base64_decode_standard() {
        assert_eq!(
            base64_decode("QWxhZGRpbjpvcGVuc2VzYW1l").unwrap(),
            b"Aladdin:opensesame"
        );
        assert_eq!(base64_decode("YQ==").unwrap(), b"a");
        assert_eq!(base64_decode("YWI=").unwrap(), b"ab");
        assert!(base64_decode("a$b").is_none());
    }
}
