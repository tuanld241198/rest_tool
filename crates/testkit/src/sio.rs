//! Socket.IO v4 server cục bộ (socketioxide trên axum) để kiểm tra client Socket.IO của core.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use socketioxide::SocketIo;
use socketioxide::extract::{AckSender, Data, SocketRef, TryData};
use socketioxide::handler::ConnectHandler;

pub struct SioServer {
    pub addr: SocketAddr,
    /// Số lần server thấy một socket ngắt kết nối.
    pub disconnects: Arc<AtomicUsize>,
}

impl SioServer {
    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn disconnect_count(&self) -> usize {
        self.disconnects.load(Ordering::SeqCst)
    }
}

fn header(s: &SocketRef, name: &str) -> Value {
    s.req_parts()
        .headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map_or(Value::Null, |v| Value::String(v.into()))
}

/// Khởi động server Socket.IO (path `/socket.io`), ping mỗi `ping_ms` mili giây.
///
/// Namespace `/` và `/admin` giống nhau, chỉ khác `/admin` đòi auth `{"token": "secret"}`
/// (sai → connect_error `unauthorized`). Khi kết nối, server emit `hello` với
/// `{"ns", "auth", "authorization", "x_test", "query"}`. Event:
/// - `echo` → server emit `echo` lại đúng dữ liệu (tham số đầu)
/// - `echo3` → nhận đúng 3 tham số, emit `echo3` lại với 3 tham số đó
/// - `ack`  → trả ack với `{"got": dữ liệu}`
/// - `bye`  → server ngắt socket
pub fn socketio_server(ping_ms: u64) -> SioServer {
    let disconnects = Arc::new(AtomicUsize::new(0));
    let counter = disconnects.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tạo runtime cho socket.io server");
        rt.block_on(async move {
            let (layer, io) = SocketIo::builder()
                .ping_interval(Duration::from_millis(ping_ms))
                .ping_timeout(Duration::from_millis(ping_ms))
                .build_layer();

            let on_connect = move |s: SocketRef, TryData(auth): TryData<Value>| {
                let counter = counter.clone();
                async move {
                    let hello = json!({
                        "ns": s.ns(),
                        "auth": auth.unwrap_or(Value::Null),
                        "authorization": header(&s, "authorization"),
                        "x_test": header(&s, "x-test"),
                        "query": s.req_parts().uri.query().unwrap_or(""),
                    });
                    s.on("echo", async |s: SocketRef, Data(d): Data<Value>| {
                        s.emit("echo", &d).ok();
                    });
                    // Ba tham số: tuple được socketioxide trải ra thành nhiều tham số cả lúc nhận lẫn gửi.
                    s.on(
                        "echo3",
                        async |s: SocketRef, Data(d): Data<(Value, Value, Value)>| {
                            s.emit("echo3", &d).ok();
                        },
                    );
                    s.on("ack", async |Data(d): Data<Value>, ack: AckSender| {
                        ack.send(&json!({ "got": d })).ok();
                    });
                    s.on("bye", async |s: SocketRef| {
                        s.disconnect().ok();
                    });
                    s.on_disconnect(async move || {
                        counter.fetch_add(1, Ordering::SeqCst);
                    });
                    s.emit("hello", &hello).ok();
                }
            };
            io.ns("/", on_connect.clone());
            let guard = async |Data(auth): Data<Value>| -> Result<(), String> {
                if auth.get("token").and_then(Value::as_str) == Some("secret") {
                    Ok(())
                } else {
                    Err("unauthorized".into())
                }
            };
            io.ns("/admin", on_connect.with(guard));

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind socket.io server");
            tx.send(listener.local_addr().unwrap()).unwrap();
            let app = axum::Router::new().layer(layer);
            axum::serve(listener, app).await.unwrap();
        });
    });
    let addr = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("socket.io server không khởi động");
    SioServer { addr, disconnects }
}
