//! Client WebSocket tối thiểu (RFC 6455), tự viết để không thêm crate vào binary.
//!
//! Handshake đi qua `reqwest` (HTTP/1.1 + `Upgrade`), nên dùng lại được TLS (native-tls) và
//! proxy của `HttpClient`. Sau khi upgrade, frame được đọc/ghi trực tiếp trên kết nối.
//!
//! `recv` an toàn khi bị huỷ giữa chừng (dùng được trong `tokio::select!`): byte đã đọc nằm trong
//! bộ đệm của struct, không mất khi future bị huỷ.

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::error::Error;
use crate::model::Header;

/// Tin nhắn lớn nhất nhận được (sau khi ghép frame). Lớn hơn thì báo lỗi để giữ RAM thấp.
pub const MAX_MESSAGE: usize = 16 * 1024 * 1024;
/// Bộ đệm đọc lớn hơn mức này khi rảnh thì trả bớt RAM.
const KEEP_BUF: usize = 16 * 1024;
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsMessage {
    Text(String),
    Binary(Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    /// Server đóng kết nối: mã và lý do (nếu có).
    Close(Option<(u16, String)>),
}

pub struct WebSocket {
    io: reqwest::Upgraded,
    buf: Vec<u8>,
    /// Tin nhắn đang ghép từ nhiều frame: (là text, dữ liệu).
    partial: Option<(bool, Vec<u8>)>,
    close_sent: bool,
}

impl std::fmt::Debug for WebSocket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebSocket").finish_non_exhaustive()
    }
}

/// `ws://` → `http://`, `wss://` → `https://`; `http(s)://` giữ nguyên; không có scheme → `http://`.
pub fn http_url(url: &str) -> String {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("ws://") {
        format!("http://{}", &url[5..])
    } else if lower.starts_with("wss://") {
        format!("https://{}", &url[6..])
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        url.to_string()
    } else {
        format!("http://{url}")
    }
}

fn ws_err(msg: impl Into<String>) -> Error {
    Error::WebSocket(msg.into())
}

/// Header mà handshake tự đặt; header cùng tên của người dùng bị bỏ.
fn reserved(name: &str) -> bool {
    [
        "connection",
        "upgrade",
        "sec-websocket-key",
        "sec-websocket-version",
        "sec-websocket-accept",
        "content-length",
        "content-type",
        "host",
    ]
    .iter()
    .any(|r| name.eq_ignore_ascii_case(r))
}

impl WebSocket {
    /// Mở kết nối WebSocket. `headers`: header thêm vào request handshake.
    pub async fn connect(
        client: &reqwest::Client,
        url: &str,
        headers: &[Header],
        timeout: Option<std::time::Duration>,
    ) -> Result<Self, Error> {
        let mut map = HeaderMap::new();
        for h in headers.iter().filter(|h| !reserved(&h.name)) {
            let name = HeaderName::from_bytes(h.name.as_bytes())
                .map_err(|_| Error::InvalidHeader(h.name.clone()))?;
            let value = HeaderValue::from_str(&h.value)
                .map_err(|_| Error::InvalidHeader(h.name.clone()))?;
            map.append(name, value);
        }
        let key = base64(&random_bytes::<16>());
        let mut req = client
            .get(http_url(url))
            .version(reqwest::Version::HTTP_11)
            .headers(map)
            .header("Connection", "Upgrade")
            .header("Upgrade", "websocket")
            .header("Sec-WebSocket-Version", "13")
            .header("Sec-WebSocket-Key", &key);
        if let Some(t) = timeout {
            req = req.timeout(t);
        }
        let resp = req.send().await.map_err(|e| {
            if e.is_timeout() {
                Error::Timeout(timeout.map_or(0, |t| t.as_millis() as u64))
            } else if e.is_connect() {
                Error::Connect(e.to_string())
            } else {
                Error::Http(e)
            }
        })?;
        let status = resp.status().as_u16();
        if status != 101 {
            let body = resp.text().await.unwrap_or_default();
            let body: String = body.chars().take(200).collect();
            return Err(ws_err(format!(
                "server không nâng cấp lên WebSocket (HTTP {status}){}",
                if body.is_empty() {
                    String::new()
                } else {
                    format!(": {body}")
                }
            )));
        }
        let expected = accept_key(&key);
        let got = resp
            .headers()
            .get("sec-websocket-accept")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if got != expected {
            return Err(ws_err("Sec-WebSocket-Accept sai"));
        }
        let io = resp
            .upgrade()
            .await
            .map_err(|e| ws_err(format!("upgrade thất bại: {e}")))?;
        Ok(Self {
            io,
            buf: Vec::new(),
            partial: None,
            close_sent: false,
        })
    }

    /// Nhận tin nhắn kế tiếp. Ping/Pong/Close được trả về cho người gọi (người gọi trả Pong).
    /// Hết dữ liệu (kết nối đứt) → lỗi.
    pub async fn recv(&mut self) -> Result<WsMessage, Error> {
        loop {
            while let Some(frame) = self.take_frame()? {
                if let Some(msg) = self.on_frame(frame)? {
                    if self.buf.is_empty() && self.buf.capacity() > KEEP_BUF {
                        self.buf = Vec::new();
                    }
                    return Ok(msg);
                }
            }
            self.buf.reserve(8 * 1024);
            let n = self
                .io
                .read_buf(&mut self.buf)
                .await
                .map_err(|e| ws_err(format!("đọc thất bại: {e}")))?;
            if n == 0 {
                return Err(ws_err("kết nối bị đóng"));
            }
        }
    }

    pub async fn send_text(&mut self, text: &str) -> Result<(), Error> {
        self.send_frame(0x1, text.as_bytes()).await
    }

    pub async fn send_binary(&mut self, data: &[u8]) -> Result<(), Error> {
        self.send_frame(0x2, data).await
    }

    pub async fn send_pong(&mut self, data: &[u8]) -> Result<(), Error> {
        self.send_frame(0xA, data).await
    }

    pub async fn send_ping(&mut self, data: &[u8]) -> Result<(), Error> {
        self.send_frame(0x9, data).await
    }

    /// Gửi frame Close (chỉ một lần). Không chờ server trả lời.
    pub async fn close(&mut self, code: u16, reason: &str) -> Result<(), Error> {
        if self.close_sent {
            return Ok(());
        }
        self.close_sent = true;
        let mut payload = code.to_be_bytes().to_vec();
        payload.extend_from_slice(reason.as_bytes());
        payload.truncate(125);
        self.send_frame(0x8, &payload).await
    }

    async fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), Error> {
        let frame = encode_frame(opcode, payload, random_bytes::<4>());
        self.io
            .write_all(&frame)
            .await
            .map_err(|e| ws_err(format!("gửi thất bại: {e}")))?;
        self.io
            .flush()
            .await
            .map_err(|e| ws_err(format!("gửi thất bại: {e}")))
    }

    /// Tách một frame trọn vẹn khỏi đầu bộ đệm (nếu đủ byte).
    fn take_frame(&mut self) -> Result<Option<Frame>, Error> {
        let Some((frame, used)) = decode_frame(&self.buf)? else {
            return Ok(None);
        };
        self.buf.drain(..used);
        Ok(Some(frame))
    }

    fn on_frame(&mut self, f: Frame) -> Result<Option<WsMessage>, Error> {
        match f.opcode {
            0x9 => Ok(Some(WsMessage::Ping(f.payload))),
            0xA => Ok(Some(WsMessage::Pong(f.payload))),
            0x8 => {
                let close = (f.payload.len() >= 2).then(|| {
                    let code = u16::from_be_bytes([f.payload[0], f.payload[1]]);
                    (code, String::from_utf8_lossy(&f.payload[2..]).into_owned())
                });
                Ok(Some(WsMessage::Close(close)))
            }
            0x1 | 0x2 => {
                if self.partial.is_some() {
                    return Err(ws_err("frame mới bắt đầu khi tin nhắn trước chưa xong"));
                }
                let text = f.opcode == 0x1;
                if f.fin {
                    return finish(text, f.payload).map(Some);
                }
                self.partial = Some((text, f.payload));
                Ok(None)
            }
            0x0 => {
                let Some((text, mut data)) = self.partial.take() else {
                    return Err(ws_err("frame continuation không có frame đầu"));
                };
                if data.len() + f.payload.len() > MAX_MESSAGE {
                    return Err(ws_err("tin nhắn quá lớn"));
                }
                data.extend_from_slice(&f.payload);
                if f.fin {
                    finish(text, data).map(Some)
                } else {
                    self.partial = Some((text, data));
                    Ok(None)
                }
            }
            op => Err(ws_err(format!("opcode không hỗ trợ: {op:#x}"))),
        }
    }
}

fn finish(text: bool, data: Vec<u8>) -> Result<WsMessage, Error> {
    if text {
        String::from_utf8(data)
            .map(WsMessage::Text)
            .map_err(|_| ws_err("text không phải UTF-8"))
    } else {
        Ok(WsMessage::Binary(data))
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Frame {
    fin: bool,
    opcode: u8,
    payload: Vec<u8>,
}

/// Đọc một frame từ `buf`. `None` nếu chưa đủ byte. Trả về frame và số byte đã dùng.
fn decode_frame(buf: &[u8]) -> Result<Option<(Frame, usize)>, Error> {
    if buf.len() < 2 {
        return Ok(None);
    }
    let fin = buf[0] & 0x80 != 0;
    let opcode = buf[0] & 0x0F;
    let masked = buf[1] & 0x80 != 0;
    let (len, mut pos) = match buf[1] & 0x7F {
        126 => {
            if buf.len() < 4 {
                return Ok(None);
            }
            (u16::from_be_bytes([buf[2], buf[3]]) as u64, 4)
        }
        127 => {
            if buf.len() < 10 {
                return Ok(None);
            }
            let mut b = [0u8; 8];
            b.copy_from_slice(&buf[2..10]);
            (u64::from_be_bytes(b), 10)
        }
        n => (n as u64, 2),
    };
    if len > MAX_MESSAGE as u64 {
        return Err(ws_err("tin nhắn quá lớn"));
    }
    let len = len as usize;
    let mask = if masked {
        if buf.len() < pos + 4 {
            return Ok(None);
        }
        let m = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
        pos += 4;
        Some(m)
    } else {
        None
    };
    if buf.len() < pos + len {
        return Ok(None);
    }
    let mut payload = buf[pos..pos + len].to_vec();
    if let Some(m) = mask {
        apply_mask(&mut payload, m);
    }
    Ok(Some((
        Frame {
            fin,
            opcode,
            payload,
        },
        pos + len,
    )))
}

/// Frame phía client: luôn FIN và luôn có mask (RFC 6455 bắt buộc).
fn encode_frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | opcode);
    match payload.len() {
        n if n < 126 => out.push(0x80 | n as u8),
        n if n <= u16::MAX as usize => {
            out.push(0x80 | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    out.extend_from_slice(&mask);
    let start = out.len();
    out.extend_from_slice(payload);
    apply_mask(&mut out[start..], mask);
    out
}

fn apply_mask(data: &mut [u8], mask: [u8; 4]) {
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= mask[i & 3];
    }
}

/// Byte ngẫu nhiên cho key handshake và mask. Lấy từ `RandomState` của std (khoá ngẫu nhiên
/// theo tiến trình, mỗi lần tạo một khoá khác) trộn với thời gian, đủ để không đoán trước.
fn random_bytes<const N: usize>() -> [u8; N] {
    use std::hash::BuildHasher;
    let mut out = [0u8; N];
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    for (i, chunk) in out.chunks_mut(8).enumerate() {
        let v = std::collections::hash_map::RandomState::new().hash_one((nanos, i));
        chunk.copy_from_slice(&v.to_le_bytes()[..chunk.len()]);
    }
    out
}

/// Giá trị `Sec-WebSocket-Accept` server phải trả cho `key`.
pub fn accept_key(key: &str) -> String {
    let mut data = key.as_bytes().to_vec();
    data.extend_from_slice(GUID.as_bytes());
    base64(&sha1(&data))
}

/// Base64 chuẩn (có `=`).
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// SHA-1 (chỉ dùng cho handshake WebSocket, không dùng cho bảo mật).
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn sha1_matches_known_vectors() {
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(hex(&sha1(long)), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
    }

    #[test]
    fn base64_pads_correctly() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn accept_key_matches_rfc6455_example() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn frames_round_trip_with_all_length_forms() {
        for len in [0usize, 5, 125, 126, 65535, 65536, 70000] {
            let payload: Vec<u8> = (0..len).map(|i| i as u8).collect();
            let encoded = encode_frame(0x2, &payload, [1, 2, 3, 4]);
            assert_eq!(encoded[1] & 0x80, 0x80, "client frame phải có mask");
            // Thiếu một byte: chưa đủ frame.
            assert!(
                decode_frame(&encoded[..encoded.len() - 1])
                    .unwrap()
                    .is_none()
            );
            let (f, used) = decode_frame(&encoded).unwrap().unwrap();
            assert_eq!(used, encoded.len());
            assert_eq!(f.opcode, 0x2);
            assert!(f.fin);
            assert_eq!(f.payload, payload);
        }
    }

    #[test]
    fn oversized_frame_is_rejected_before_buffering() {
        let mut header = vec![0x82, 127];
        header.extend_from_slice(&((MAX_MESSAGE as u64) + 1).to_be_bytes());
        assert!(decode_frame(&header).is_err());
    }

    #[test]
    fn http_url_maps_schemes() {
        assert_eq!(http_url("ws://h:1/a?b"), "http://h:1/a?b");
        assert_eq!(http_url("WSS://h/a"), "https://h/a");
        assert_eq!(http_url("https://h"), "https://h");
        assert_eq!(http_url("h:3000"), "http://h:3000");
    }

    #[test]
    fn random_bytes_differ_between_calls() {
        assert_ne!(random_bytes::<16>(), random_bytes::<16>());
    }
}
