//! Mock server cục bộ cho test. Không test nào được gọi ra internet.
//!
//! Server chạy trên một thread riêng với runtime riêng, nên dùng được cả
//! trong test async lẫn test đồng bộ (ví dụ test chạy binary CLI).

mod sio;
mod ws;

pub use sio::{SioServer, socketio_server};
pub use ws::{WsServer, ws_server};

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{any, get, post};

pub struct MockServer {
    pub addr: SocketAddr,
}

impl MockServer {
    pub fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }
}

/// Khởi động mock HTTP server trên một cổng ngẫu nhiên của 127.0.0.1.
///
/// Các route:
/// - `GET  /hello`          → 200 `hello`
/// - `POST /echo`           → trả lại nguyên body và Content-Type
/// - `ANY  /method`         → trả về tên phương thức
/// - `GET  /headers`        → JSON các header nhận được
/// - `GET  /status/{code}`  → trả về đúng mã trạng thái đó
/// - `GET  /slow/{ms}`      → chờ `ms` mili giây rồi trả `done`
/// - `ANY  /inspect...`     → JSON mô tả đúng request nhận được:
///   `{"method", "uri", "headers": [[tên, giá trị], ...], "body"}` (giữ thứ tự header)
pub fn http_server() -> MockServer {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tạo runtime cho mock server");
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind mock server");
            tx.send(listener.local_addr().unwrap()).unwrap();
            axum::serve(listener, router()).await.unwrap();
        });
    });
    let addr = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("mock server không khởi động");
    MockServer { addr }
}

fn router() -> Router {
    Router::new()
        .route("/hello", get(|| async { "hello" }))
        .route("/echo", post(echo))
        .route("/method", any(method))
        .route("/headers", get(headers))
        .route("/status/{code}", get(status))
        .route("/slow/{ms}", get(slow))
        .route("/inspect", any(inspect))
        .route("/inspect/{*rest}", any(inspect))
        .route("/json/{kb}", get(big_json))
        .route(
            "/image/png",
            get(|| async { ([("content-type", "image/png")], png_2x1()) }),
        )
        .route(
            "/image/octet",
            get(|| async { ([("content-type", "application/octet-stream")], png_2x1()) }),
        )
        .route(
            "/image/svg",
            get(|| async { ([("content-type", "image/svg+xml")], "<svg/>") }),
        )
}

/// Ảnh PNG 2×1 RGBA: điểm trái đỏ, điểm phải xanh dương. Tự mã hoá (zlib khối không nén) để testkit
/// không cần crate ảnh.
pub fn png_2x1() -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = !0u32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }
    let raw = [0u8, 255, 0, 0, 255, 0, 0, 255, 255]; // bộ lọc 0 + 2 điểm RGBA
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    let mut z = vec![0x78, 0x01, 0x01];
    z.extend_from_slice(&(raw.len() as u16).to_le_bytes());
    z.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
    z.extend_from_slice(&raw);
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&2u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Mảng JSON viết liền một dòng, khoảng `kb` KB (đo RAM khi hiển thị response lớn).
async fn big_json(Path(kb): Path<usize>) -> impl IntoResponse {
    let mut s = String::with_capacity(kb * 1024 + 64);
    s.push('[');
    let mut i = 0usize;
    while s.len() < kb * 1024 {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            r#"{{"id":{i},"name":"item {i}","tags":["a","b"],"ok":true,"score":{}.5}}"#,
            i * 3
        ));
        i += 1;
    }
    s.push(']');
    ([("content-type", "application/json")], s)
}

async fn inspect(
    m: axum::http::Method,
    uri: axum::http::Uri,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let headers: Vec<[String; 2]> = headers
        .iter()
        .map(|(k, v)| {
            [
                k.to_string(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            ]
        })
        .collect();
    axum::Json(serde_json::json!({
        "method": m.to_string(),
        "uri": uri.to_string(),
        "headers": headers,
        "body": String::from_utf8_lossy(&body),
    }))
}

async fn echo(headers: HeaderMap, body: Bytes) -> impl IntoResponse {
    let ct = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    ([("content-type", ct)], body)
}

async fn method(m: axum::http::Method) -> String {
    m.to_string()
}

async fn headers(headers: HeaderMap) -> impl IntoResponse {
    let map: BTreeMap<String, String> = headers
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();
    axum::Json(map)
}

async fn status(Path(code): Path<u16>) -> impl IntoResponse {
    StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST)
}

async fn slow(Path(ms): Path<u64>) -> &'static str {
    tokio::time::sleep(Duration::from_millis(ms)).await;
    "done"
}
