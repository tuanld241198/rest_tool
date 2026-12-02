//! WebSocket server cục bộ (tungstenite, chạy đồng bộ, mỗi kết nối một thread).
//!
//! Dùng một bản cài đặt độc lập để kiểm tra client WebSocket tự viết trong core.

use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};

use tungstenite::handshake::server::{Callback, ErrorResponse, Request, Response};
use tungstenite::protocol::frame::Frame;
use tungstenite::protocol::frame::coding::{Data, OpCode};
use tungstenite::{Bytes, Message};

pub struct WsServer {
    pub addr: SocketAddr,
    /// Header của request handshake gần nhất (tên viết thường).
    pub last_headers: Arc<Mutex<Vec<(String, String)>>>,
}

impl WsServer {
    pub fn url(&self, path: &str) -> String {
        format!("ws://{}{}", self.addr, path)
    }
}

/// Ghi lại header của request handshake.
struct Capture(Arc<Mutex<Vec<(String, String)>>>);

impl Callback for Capture {
    fn on_request(self, req: &Request, resp: Response) -> Result<Response, ErrorResponse> {
        *self.0.lock().unwrap() = req
            .headers()
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_string(),
                    String::from_utf8_lossy(v.as_bytes()).into_owned(),
                )
            })
            .collect();
        Ok(resp)
    }
}

/// Server echo. Tin nhắn text đặc biệt:
/// - `fragment` → gửi lại `hello world` chia làm 2 frame (`hello ` + continuation `world`)
/// - `ping`     → gửi Ping `p`; khi nhận Pong thì gửi text `pong:<payload>`
/// - `close`    → server đóng kết nối (mã 1000, lý do `bye`)
/// - còn lại (text/binary) → gửi lại y nguyên
///
/// tungstenite từ chối frame client không có mask, nên echo được nghĩa là client đã mask đúng.
pub fn ws_server() -> WsServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ws server");
    let addr = listener.local_addr().unwrap();
    let last_headers = Arc::new(Mutex::new(Vec::new()));
    let headers = last_headers.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let headers = headers.clone();
            std::thread::spawn(move || {
                let Ok(mut ws) = tungstenite::accept_hdr(stream, Capture(headers)) else {
                    return;
                };
                loop {
                    let msg = match ws.read() {
                        Ok(m) => m,
                        Err(_) => return,
                    };
                    let res = match msg {
                        Message::Text(t) if t.as_str() == "fragment" => {
                            let first = Frame::message(
                                Bytes::from_static(b"hello "),
                                OpCode::Data(Data::Text),
                                false,
                            );
                            let rest = Frame::message(
                                Bytes::from_static(b"world"),
                                OpCode::Data(Data::Continue),
                                true,
                            );
                            ws.write(Message::Frame(first))
                                .and_then(|_| ws.send(Message::Frame(rest)))
                        }
                        Message::Text(t) if t.as_str() == "ping" => {
                            ws.send(Message::Ping(Bytes::from_static(b"p")))
                        }
                        Message::Text(t) if t.as_str() == "close" => {
                            ws.close(Some(tungstenite::protocol::CloseFrame {
                                code: tungstenite::protocol::frame::coding::CloseCode::Normal,
                                reason: "bye".into(),
                            }))
                        }
                        Message::Pong(p) => ws.send(Message::text(format!(
                            "pong:{}",
                            String::from_utf8_lossy(&p)
                        ))),
                        m @ (Message::Text(_) | Message::Binary(_)) => ws.send(m),
                        Message::Close(_) => {
                            // tungstenite tự trả lời Close; đọc tiếp đến khi kết nối kết thúc.
                            continue;
                        }
                        _ => Ok(()),
                    };
                    if res.is_err() {
                        // Sau khi server đóng: đọc tiếp để hoàn tất bắt tay đóng.
                        while ws.read().is_ok() {}
                        return;
                    }
                }
            });
        }
    });
    WsServer { addr, last_headers }
}
