//! Client Socket.IO v4 (Engine.IO 4, giao thức Socket.IO 5) qua WebSocket.
//!
//! Chỉ dùng transport WebSocket (không long-polling), một namespace mỗi kết nối, packet chữ.
//! Packet binary (45/46) không hỗ trợ: báo bằng [`SioEvent::Notice`].
//!
//! Phần mã hoá/giải mã là hàm thuần để test riêng; [`run`] là vòng đời một kết nối.

use std::time::Duration;

use serde_json::value::RawValue;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, sleep_until};

use crate::error::Error;
use crate::http::HttpClient;
use crate::model::{RequestSpec, SioArg, SioArgKind, SocketIoSpec};
use crate::prepare;
use crate::ws::WsMessage;

/// Lệnh từ giao diện gửi vào kết nối đang mở.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SioCommand {
    /// Emit event với các tham số (Text → chuỗi, JSON → giá trị JSON).
    Emit {
        event: String,
        args: Vec<SioArg>,
        ack: bool,
    },
    Disconnect,
}

/// Sự kiện của kết nối, theo thứ tự xảy ra. [`SioEvent::Closed`] luôn là sự kiện cuối.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SioEvent {
    /// Đã vào namespace.
    Connected { namespace: String, sid: String },
    /// Server từ chối namespace (connect_error). Theo sau là `Closed`.
    ConnectError(String),
    /// Server emit. `args`: JSON nguyên văn của từng tham số.
    Event {
        name: String,
        args: Vec<String>,
        ack_id: Option<u64>,
    },
    /// Server trả ack cho emit có `id`.
    Ack { id: u64, args: Vec<String> },
    /// Đã gửi emit (sau khi ghi xong lên kết nối).
    Sent {
        name: String,
        args: Vec<String>,
        ack_id: Option<u64>,
    },
    /// Thông tin khác (packet không hỗ trợ, lệnh bị bỏ qua...).
    Notice(String),
    /// Kết nối đã đóng, kèm lý do.
    Closed(String),
}

/// Packet Socket.IO đã giải mã (phần sau ký tự `4` của Engine.IO).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    Connect {
        ns: String,
        data: String,
    },
    Disconnect {
        ns: String,
    },
    Event {
        ns: String,
        id: Option<u64>,
        data: String,
    },
    Ack {
        ns: String,
        id: u64,
        data: String,
    },
    ConnectError {
        ns: String,
        data: String,
    },
    Binary,
}

/// URL handshake WebSocket và namespace sẽ dùng.
///
/// - Scheme `http`/`ws` → `ws`, `https`/`wss` → `wss`; không có scheme → `ws`.
/// - Path của URL là namespace (như `io("http://h/admin")`) trừ khi `spec.namespace` đã đặt.
/// - Query của URL được giữ và nối sau `EIO=4&transport=websocket`.
pub fn target(url: &str, spec: &SocketIoSpec) -> (String, String) {
    let url = url.trim();
    let (scheme, rest) = match url.split_once("://") {
        Some((s, r)) => {
            let secure = matches!(s.to_ascii_lowercase().as_str(), "https" | "wss");
            (if secure { "wss" } else { "ws" }, r)
        }
        None => ("ws", url),
    };
    let rest = rest.split('#').next().unwrap_or("");
    let (rest, query) = match rest.split_once('?') {
        Some((r, q)) => (r, q),
        None => (rest, ""),
    };
    let (host, url_path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let ns = if !spec.namespace.trim().is_empty() {
        normalize_ns(&spec.namespace)
    } else {
        normalize_ns(url_path)
    };
    let mut path = spec.path.trim().to_string();
    if path.is_empty() {
        path = "/socket.io".into();
    }
    if !path.starts_with('/') {
        path.insert(0, '/');
    }
    if !path.ends_with('/') {
        path.push('/');
    }
    let mut ws = format!("{scheme}://{host}{path}?EIO=4&transport=websocket");
    if !query.is_empty() {
        ws.push('&');
        ws.push_str(query);
    }
    (ws, ns)
}

fn normalize_ns(ns: &str) -> String {
    let ns = ns.trim().trim_end_matches('/');
    if ns.is_empty() {
        "/".into()
    } else if ns.starts_with('/') {
        ns.into()
    } else {
        format!("/{ns}")
    }
}

fn ns_prefix(ns: &str) -> String {
    if ns == "/" {
        String::new()
    } else {
        format!("{ns},")
    }
}

/// Packet CONNECT (đã có tiền tố `4` của Engine.IO). `auth` phải là JSON object (hoặc rỗng).
pub fn encode_connect(ns: &str, auth: &str) -> String {
    format!("40{}{}", ns_prefix(ns), auth.trim())
}

/// Tham số emit dạng JSON. Text → chuỗi JSON; JSON → giữ nguyên văn (giữ thứ tự key), phải hợp lệ.
pub fn arg_json(arg: &SioArg) -> Result<String, String> {
    match arg.kind {
        SioArgKind::Text => Ok(serde_json::Value::String(arg.value.clone()).to_string()),
        SioArgKind::Json => {
            let v = arg.value.trim();
            serde_json::from_str::<serde::de::IgnoredAny>(v)
                .map(|_| v.to_string())
                .map_err(|e| format!("JSON không hợp lệ: {e}"))
        }
    }
}

/// Mọi tham số dạng JSON; tham số lỗi báo kèm số thứ tự (Arg 1, Arg 2...).
pub fn args_json(args: &[SioArg]) -> Result<Vec<String>, String> {
    args.iter()
        .enumerate()
        .map(|(i, a)| arg_json(a).map_err(|e| format!("Arg {}: {e}", i + 1)))
        .collect()
}

/// Packet EVENT `42[ns,][id]["event",arg1,arg2...]`.
pub fn encode_event(ns: &str, event: &str, args: &[String], id: Option<u64>) -> String {
    let mut out = format!("42{}", ns_prefix(ns));
    if let Some(id) = id {
        out.push_str(&id.to_string());
    }
    out.push('[');
    out.push_str(&serde_json::Value::String(event.to_string()).to_string());
    for a in args {
        out.push(',');
        out.push_str(a);
    }
    out.push(']');
    out
}

/// Giải mã packet Socket.IO (chuỗi sau ký tự `4` của Engine.IO).
pub fn parse_packet(s: &str) -> Result<Packet, String> {
    let mut chars = s.char_indices();
    let kind = chars.next().map(|(_, c)| c).ok_or("packet rỗng")?;
    let mut rest = &s[1..];
    if matches!(kind, '5' | '6') {
        return Ok(Packet::Binary);
    }
    let mut ns = "/".to_string();
    if rest.starts_with('/') {
        let end = rest.find(',').unwrap_or(rest.len());
        ns = rest[..end].to_string();
        rest = rest.get(end + 1..).unwrap_or("");
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let id = if digits > 0 {
        Some(
            rest[..digits]
                .parse::<u64>()
                .map_err(|_| "id ack quá lớn".to_string())?,
        )
    } else {
        None
    };
    let data = rest[digits..].to_string();
    match kind {
        '0' => Ok(Packet::Connect { ns, data }),
        '1' => Ok(Packet::Disconnect { ns }),
        '2' => Ok(Packet::Event { ns, id, data }),
        '3' => Ok(Packet::Ack {
            ns,
            id: id.ok_or("ack thiếu id")?,
            data,
        }),
        '4' => Ok(Packet::ConnectError { ns, data }),
        k => Err(format!("loại packet không biết: {k}")),
    }
}

/// Tách `["tên", a, b]` → (`tên`, [`a`, `b`]). Giữ nguyên văn từng tham số.
pub fn split_event(data: &str) -> Result<(String, Vec<String>), String> {
    let items: Vec<Box<RawValue>> =
        serde_json::from_str(data).map_err(|e| format!("event không phải mảng JSON: {e}"))?;
    let mut it = items.into_iter();
    let name: String = it
        .next()
        .ok_or("event rỗng")
        .and_then(|n| serde_json::from_str(n.get()).map_err(|_| "tên event không phải chuỗi"))?;
    Ok((name, it.map(|a| a.get().to_string()).collect()))
}

/// Tham số của ack (`[a, b]` → [`a`, `b`]).
pub fn ack_args(data: &str) -> Vec<String> {
    match serde_json::from_str::<Vec<Box<RawValue>>>(data) {
        Ok(items) => items.iter().map(|a| a.get().to_string()).collect(),
        Err(_) => vec![data.to_string()],
    }
}

/// Thông điệp của connect_error: `{"message": "..."}` → message, còn lại giữ nguyên.
fn error_message(data: &str) -> String {
    serde_json::from_str::<serde_json::Value>(data)
        .ok()
        .and_then(|v| match v {
            serde_json::Value::String(s) => Some(s),
            v => v.get("message").and_then(|m| m.as_str()).map(String::from),
        })
        .unwrap_or_else(|| data.to_string())
}

/// Thời gian ping từ packet OPEN của Engine.IO: (pingInterval, pingTimeout).
fn ping_times(open: &str) -> (Duration, Duration) {
    let v: serde_json::Value = serde_json::from_str(open).unwrap_or_default();
    let ms = |k: &str, d: u64| v.get(k).and_then(|x| x.as_u64()).unwrap_or(d);
    (
        Duration::from_millis(ms("pingInterval", 25_000)),
        Duration::from_millis(ms("pingTimeout", 20_000)),
    )
}

/// Chạy một kết nối Socket.IO đến khi đóng. Mọi sự kiện gửi qua `on_event`, cuối cùng là `Closed`.
///
/// Header (kể cả Bearer của tab Auth) của `spec` được gửi theo request handshake.
/// `spec.timeout_ms` (mặc định 10 giây) giới hạn thời gian mở kết nối và vào namespace.
pub async fn run(
    client: &HttpClient,
    spec: &RequestSpec,
    mut cmds: UnboundedReceiver<SioCommand>,
    mut on_event: impl FnMut(SioEvent),
) {
    let reason = match session(client, spec, &mut cmds, &mut on_event).await {
        Ok(reason) => reason,
        Err(e) => e.to_string(),
    };
    on_event(SioEvent::Closed(reason));
}

async fn session(
    client: &HttpClient,
    spec: &RequestSpec,
    cmds: &mut UnboundedReceiver<SioCommand>,
    on_event: &mut impl FnMut(SioEvent),
) -> Result<String, Error> {
    let cfg = spec.socketio.clone().unwrap_or_default();
    let (url, ns) = target(&spec.url, &cfg);
    let auth = cfg.auth.trim();
    if !auth.is_empty() {
        match serde_json::from_str::<serde_json::Value>(auth) {
            Ok(serde_json::Value::Object(_)) => {}
            _ => return Err(Error::SocketIo("auth phải là JSON object".into())),
        }
    }
    let open_timeout = Duration::from_millis(spec.timeout_ms.unwrap_or(10_000));
    let headers = prepare::final_headers(spec);
    let mut ws = client.websocket(&url, &headers, Some(open_timeout)).await?;

    // Engine.IO OPEN: `0{"sid":..,"pingInterval":..,"pingTimeout":..}`.
    let open = tokio::time::timeout(open_timeout, ws.recv())
        .await
        .map_err(|_| Error::Timeout(open_timeout.as_millis() as u64))??;
    let (interval, timeout) = match open {
        WsMessage::Text(t) if t.starts_with('0') => ping_times(&t[1..]),
        other => {
            return Err(Error::SocketIo(format!(
                "server không trả packet OPEN của Engine.IO: {other:?}"
            )));
        }
    };
    ws.send_text(&encode_connect(&ns, auth)).await?;

    let mut connected = false;
    let mut next_ack: u64 = 0;
    let connect_deadline = Instant::now() + open_timeout;
    let mut ping_deadline = Instant::now() + interval + timeout;
    loop {
        let deadline = if connected {
            ping_deadline
        } else {
            ping_deadline.min(connect_deadline)
        };
        tokio::select! {
            msg = ws.recv() => match msg? {
                WsMessage::Text(t) => {
                    let (kind, body) = t.split_at(t.chars().next().map_or(0, char::len_utf8));
                    match kind {
                        // Ping của server: trả Pong, gia hạn chờ ping kế tiếp.
                        "2" => {
                            ws.send_text("3").await?;
                            ping_deadline = Instant::now() + interval + timeout;
                        }
                        "1" => return Ok("server đóng kết nối Engine.IO".into()),
                        "4" => {
                            let p = match parse_packet(body) {
                                Ok(p) => p,
                                Err(e) => {
                                    on_event(SioEvent::Notice(format!("packet lỗi: {e}")));
                                    continue;
                                }
                            };
                            match p {
                                Packet::Connect { ns: n, data } if n == ns => {
                                    connected = true;
                                    let sid = serde_json::from_str::<serde_json::Value>(&data)
                                        .ok()
                                        .and_then(|v| v.get("sid")?.as_str().map(String::from))
                                        .unwrap_or_default();
                                    on_event(SioEvent::Connected { namespace: ns.clone(), sid });
                                }
                                Packet::ConnectError { ns: n, data } if n == ns => {
                                    on_event(SioEvent::ConnectError(error_message(&data)));
                                    let _ = ws.close(1000, "").await;
                                    return Ok("server từ chối namespace".into());
                                }
                                Packet::Disconnect { ns: n } if n == ns => {
                                    let _ = ws.close(1000, "").await;
                                    return Ok("server ngắt namespace".into());
                                }
                                Packet::Event { ns: n, id, data } if n == ns => {
                                    match split_event(&data) {
                                        Ok((name, args)) => {
                                            on_event(SioEvent::Event { name, args, ack_id: id })
                                        }
                                        Err(e) => on_event(SioEvent::Notice(e)),
                                    }
                                }
                                Packet::Ack { ns: n, id, data } if n == ns => {
                                    on_event(SioEvent::Ack { id, args: ack_args(&data) });
                                }
                                Packet::Binary => on_event(SioEvent::Notice(
                                    "bỏ qua packet binary (chưa hỗ trợ)".into(),
                                )),
                                other => on_event(SioEvent::Notice(format!(
                                    "bỏ qua packet của namespace khác: {other:?}"
                                ))),
                            }
                        }
                        // 3 (pong), 6 (noop): không cần làm gì.
                        "3" | "6" => {}
                        k => on_event(SioEvent::Notice(format!("bỏ qua packet Engine.IO loại {k}"))),
                    }
                }
                WsMessage::Binary(_) => {
                    on_event(SioEvent::Notice("bỏ qua dữ liệu binary (chưa hỗ trợ)".into()))
                }
                WsMessage::Ping(p) => ws.send_pong(&p).await?,
                WsMessage::Pong(_) => {}
                WsMessage::Close(c) => {
                    let _ = ws.close(1000, "").await;
                    return Ok(match c {
                        Some((code, r)) if !r.is_empty() => format!("server đóng WebSocket ({code}: {r})"),
                        Some((code, _)) => format!("server đóng WebSocket ({code})"),
                        None => "server đóng WebSocket".into(),
                    });
                }
            },
            cmd = cmds.recv() => match cmd {
                Some(SioCommand::Emit { event, args, ack }) => {
                    if !connected {
                        on_event(SioEvent::Notice("chưa vào namespace, chưa emit được".into()));
                        continue;
                    }
                    if event.trim().is_empty() {
                        on_event(SioEvent::Notice("chưa nhập tên event".into()));
                        continue;
                    }
                    let args = match args_json(&args) {
                        Ok(a) => a,
                        Err(e) => {
                            on_event(SioEvent::Notice(format!("không emit: {e}")));
                            continue;
                        }
                    };
                    let id = ack.then(|| {
                        let id = next_ack;
                        next_ack += 1;
                        id
                    });
                    ws.send_text(&encode_event(&ns, &event, &args, id)).await?;
                    on_event(SioEvent::Sent { name: event, args, ack_id: id });
                }
                // Lệnh ngắt, hoặc giao diện bỏ kết nối này.
                Some(SioCommand::Disconnect) | None => {
                    if connected {
                        let _ = ws.send_text(&format!("41{}", ns_prefix(&ns))).await;
                    }
                    let _ = ws.close(1000, "").await;
                    return Ok("đã ngắt kết nối".into());
                }
            },
            _ = sleep_until(deadline) => {
                let _ = ws.close(1000, "").await;
                return Ok(if connected {
                    "server không ping trong thời gian quy định".into()
                } else {
                    format!("không vào được namespace {ns} trong {} ms", open_timeout.as_millis())
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(path: &str, ns: &str) -> SocketIoSpec {
        SocketIoSpec {
            path: path.into(),
            namespace: ns.into(),
            ..Default::default()
        }
    }

    #[test]
    fn target_maps_scheme_path_namespace_and_query() {
        let d = SocketIoSpec::default();
        assert_eq!(
            target("http://h:3000", &d),
            (
                "ws://h:3000/socket.io/?EIO=4&transport=websocket".into(),
                "/".into()
            )
        );
        assert_eq!(
            target("https://h/admin?token=1#x", &d),
            (
                "wss://h/socket.io/?EIO=4&transport=websocket&token=1".into(),
                "/admin".into()
            )
        );
        assert_eq!(
            target("ws://h/admin", &spec("io", "chat")),
            (
                "ws://h/io/?EIO=4&transport=websocket".into(),
                "/chat".into()
            )
        );
        assert_eq!(
            target("h", &d).0,
            "ws://h/socket.io/?EIO=4&transport=websocket"
        );
    }

    #[test]
    fn encodes_connect_and_events() {
        assert_eq!(encode_connect("/", ""), "40");
        assert_eq!(
            encode_connect("/admin", r#"{"token":"x"}"#),
            r#"40/admin,{"token":"x"}"#
        );
        assert_eq!(encode_event("/", "hi", &[], None), r#"42["hi"]"#);
        assert_eq!(
            encode_event(
                "/a",
                "m\"x",
                &[r#"{"b":1,"a":2}"#.into(), "\"t\"".into()],
                Some(7)
            ),
            r#"42/a,7["m\"x",{"b":1,"a":2},"t"]"#
        );
    }

    #[test]
    fn args_follow_their_kind() {
        assert_eq!(arg_json(&SioArg::text("")).unwrap(), r#""""#);
        assert_eq!(arg_json(&SioArg::text("42")).unwrap(), r#""42""#);
        assert_eq!(
            arg_json(&SioArg::text("xin chào")).unwrap(),
            r#""xin chào""#
        );
        assert_eq!(
            arg_json(&SioArg::json(r#" {"z":1,"a":2} "#)).unwrap(),
            r#"{"z":1,"a":2}"#
        );
        assert_eq!(arg_json(&SioArg::json("42")).unwrap(), "42");
        assert!(arg_json(&SioArg::json("{bad")).is_err());
        assert!(arg_json(&SioArg::json("")).is_err());
        let err = args_json(&[SioArg::text("a"), SioArg::json("x")]).unwrap_err();
        assert!(err.starts_with("Arg 2:"), "{err}");
        assert_eq!(
            args_json(&[SioArg::text("a"), SioArg::json("[1]")]).unwrap(),
            [r#""a""#, "[1]"]
        );
    }

    #[test]
    fn parses_packets() {
        assert_eq!(
            parse_packet(r#"0{"sid":"a"}"#).unwrap(),
            Packet::Connect {
                ns: "/".into(),
                data: r#"{"sid":"a"}"#.into()
            }
        );
        assert_eq!(
            parse_packet("1/admin,").unwrap(),
            Packet::Disconnect {
                ns: "/admin".into()
            }
        );
        assert_eq!(
            parse_packet(r#"2/admin,12["e",1]"#).unwrap(),
            Packet::Event {
                ns: "/admin".into(),
                id: Some(12),
                data: r#"["e",1]"#.into()
            }
        );
        assert_eq!(
            parse_packet("3/admin,5[]").unwrap(),
            Packet::Ack {
                ns: "/admin".into(),
                id: 5,
                data: "[]".into()
            }
        );
        assert_eq!(
            parse_packet(r#"4{"message":"no"}"#).unwrap(),
            Packet::ConnectError {
                ns: "/".into(),
                data: r#"{"message":"no"}"#.into()
            }
        );
        assert_eq!(parse_packet(r#"51-["e",{}]"#).unwrap(), Packet::Binary);
        assert!(parse_packet("").is_err());
        assert!(parse_packet("3[]").is_err());
        assert!(parse_packet("9").is_err());
    }

    #[test]
    fn splits_event_args_keeping_raw_json() {
        assert_eq!(split_event(r#"["e"]"#).unwrap(), ("e".into(), vec![]));
        assert_eq!(
            split_event(r#"["e", {"z":1,"a":2}]"#).unwrap(),
            ("e".into(), vec![r#"{"z":1,"a":2}"#.to_string()])
        );
        assert_eq!(
            split_event(r#"["e",1,"x"]"#).unwrap(),
            ("e".into(), vec!["1".to_string(), r#""x""#.to_string()])
        );
        assert!(split_event(r#"[1]"#).is_err());
        assert!(split_event("{}").is_err());
        assert_eq!(ack_args(r#"[{"ok":true}, 2]"#), [r#"{"ok":true}"#, "2"]);
        assert_eq!(ack_args("[]"), Vec::<String>::new());
    }

    #[test]
    fn connect_error_message_is_extracted() {
        assert_eq!(
            error_message(r#"{"message":"unauthorized"}"#),
            "unauthorized"
        );
        assert_eq!(error_message(r#""plain""#), "plain");
        assert_eq!(error_message("weird"), "weird");
    }

    #[test]
    fn ping_times_default_when_missing() {
        assert_eq!(
            ping_times(r#"{"pingInterval":100,"pingTimeout":50}"#),
            (Duration::from_millis(100), Duration::from_millis(50))
        );
        assert_eq!(
            ping_times("{}"),
            (Duration::from_secs(25), Duration::from_secs(20))
        );
    }
}
