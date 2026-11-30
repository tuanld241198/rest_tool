use std::time::{Duration, Instant};

use reqwest::Method;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

use crate::error::Error;
use crate::model::{Header, RequestSpec, ResponseData};

/// Client HTTP dùng lại kết nối giữa các request.
#[derive(Debug, Clone)]
pub struct HttpClient {
    inner: reqwest::Client,
}

impl HttpClient {
    pub fn new() -> Result<Self, Error> {
        let inner = reqwest::Client::builder()
            .user_agent(concat!("rest_tool/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { inner })
    }

    pub async fn execute(&self, spec: &RequestSpec) -> Result<ResponseData, Error> {
        let method = Method::from_bytes(spec.method.trim().to_ascii_uppercase().as_bytes())
            .map_err(|_| Error::InvalidMethod(spec.method.clone()))?;

        let mut req = self
            .inner
            .request(method, &spec.url)
            .headers(to_header_map(&spec.headers)?);
        if let Some(body) = &spec.body {
            req = req.body(body.clone());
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
