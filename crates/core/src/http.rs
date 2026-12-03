use std::time::{Duration, Instant};

use reqwest::Method;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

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
        builder = match proxy.mode {
            // Mặc định của reqwest: đọc biến môi trường (+ cấu hình hệ thống nếu bật feature).
            ProxyMode::Auto => builder,
            ProxyMode::Off => builder.no_proxy(),
            ProxyMode::Custom => {
                proxy.validate().map_err(Error::Proxy)?;
                let p = reqwest::Proxy::all(proxy.normalized_url())
                    .map_err(|e| Error::Proxy(e.to_string()))?
                    .no_proxy(reqwest::NoProxy::from_string(&proxy.bypass));
                // `proxy()` tắt luôn proxy tự phát hiện: chỉ dùng đúng proxy này.
                builder.proxy(p)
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
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| classify(e, spec.timeout_ms))?;
        let elapsed_ms = started.elapsed().as_millis() as u64;

        Ok(ResponseData {
            status,
            headers,
            size_bytes: bytes.len(),
            body: String::from_utf8_lossy(&bytes).into_owned(),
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
