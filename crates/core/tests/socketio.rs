//! Client Socket.IO, kiểm tra với server socketioxide trong `testkit`.

use std::time::Duration;

use rest_tool_core::socketio::run;
use rest_tool_core::{
    Auth, Header, HttpClient, RequestSpec, SOCKET_IO, SioArg, SioCommand, SioEvent, SocketIoSpec,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

struct Conn {
    cmds: UnboundedSender<SioCommand>,
    events: UnboundedReceiver<SioEvent>,
    task: JoinHandle<()>,
}

impl Conn {
    async fn next(&mut self) -> SioEvent {
        tokio::time::timeout(Duration::from_secs(5), self.events.recv())
            .await
            .expect("chờ sự kiện quá lâu")
            .expect("kết nối đã kết thúc")
    }

    async fn event(&mut self, name: &str) -> Value {
        loop {
            if let SioEvent::Event { name: n, args, .. } = self.next().await
                && n == name
            {
                return match args.as_slice() {
                    [one] => serde_json::from_str(one).unwrap(),
                    many => Value::Array(
                        many.iter()
                            .map(|a| serde_json::from_str(a).unwrap())
                            .collect(),
                    ),
                };
            }
        }
    }

    fn emit(&self, event: &str, args: Vec<SioArg>, ack: bool) {
        self.cmds
            .send(SioCommand::Emit {
                event: event.into(),
                args,
                ack,
            })
            .unwrap();
    }

    async fn closed(mut self) -> String {
        loop {
            if let SioEvent::Closed(r) = self.next().await {
                self.task.await.unwrap();
                return r;
            }
        }
    }
}

fn spec(url: String, io: SocketIoSpec) -> RequestSpec {
    RequestSpec {
        method: SOCKET_IO.into(),
        url,
        socketio: Some(Box::new(io)),
        ..Default::default()
    }
}

fn open(spec: RequestSpec) -> Conn {
    let (cmds, rx) = unbounded_channel();
    let (tx, events) = unbounded_channel();
    let task = tokio::spawn(async move {
        let client = HttpClient::new().unwrap();
        run(&client, &spec, rx, |e| {
            let _ = tx.send(e);
        })
        .await;
    });
    Conn { cmds, events, task }
}

#[tokio::test]
async fn connects_default_namespace_with_headers_bearer_and_query() {
    let server = testkit::socketio_server(25_000);
    let mut s = spec(format!("{}?room=a", server.url()), SocketIoSpec::default());
    s.headers.push(Header::new("X-Test", "1"));
    s.auth = Some(Auth::Bearer {
        token: "jwt".into(),
    });
    let mut c = open(s);

    let SioEvent::Connected { namespace, sid } = c.next().await else {
        panic!("phải vào namespace trước");
    };
    assert_eq!(namespace, "/");
    assert!(!sid.is_empty());

    let hello = c.event("hello").await;
    assert_eq!(hello["ns"], "/");
    assert_eq!(hello["authorization"], "Bearer jwt");
    assert_eq!(hello["x_test"], "1");
    let query = hello["query"].as_str().unwrap();
    assert!(
        query.contains("EIO=4") && query.contains("room=a"),
        "{query}"
    );
}

#[tokio::test]
async fn emit_and_receive_events_keep_json_and_text() {
    let server = testkit::socketio_server(25_000);
    let mut c = open(spec(server.url(), SocketIoSpec::default()));
    c.event("hello").await;

    c.emit(
        "echo",
        vec![SioArg::json(r#"{"b":1,"a":[true,null]}"#)],
        false,
    );
    let SioEvent::Sent { name, args, ack_id } = c.next().await else {
        panic!("phải báo đã gửi");
    };
    assert_eq!(
        (name.as_str(), args, ack_id),
        ("echo", vec![r#"{"b":1,"a":[true,null]}"#.to_string()], None)
    );
    assert_eq!(c.event("echo").await, json!({"b": 1, "a": [true, null]}));

    c.emit("echo", vec![SioArg::text("xin chào")], false);
    assert_eq!(c.event("echo").await, json!("xin chào"));

    // Nhiều tham số: server nhận đủ, theo thứ tự.
    c.emit(
        "echo3",
        vec![SioArg::text("a"), SioArg::json("2"), SioArg::json("[3]")],
        false,
    );
    let echoed = c.event("echo3").await;
    assert_eq!(echoed, json!(["a", 2, [3]]), "{echoed}");

    // JSON sai: không gửi, báo lại.
    c.emit("echo", vec![SioArg::json("{sai")], false);
    let SioEvent::Notice(n) = c.next().await else {
        panic!("phải báo lỗi tham số")
    };
    assert!(n.contains("Arg 1"), "{n}");
}

#[tokio::test]
async fn emit_with_ack_receives_ack_with_same_id() {
    let server = testkit::socketio_server(25_000);
    let mut c = open(spec(server.url(), SocketIoSpec::default()));
    c.event("hello").await;

    for expected_id in [0, 1] {
        c.emit(
            "ack",
            vec![SioArg::json(format!("{{\"n\":{expected_id}}}"))],
            true,
        );
        let SioEvent::Sent { ack_id, .. } = c.next().await else {
            panic!("phải báo đã gửi");
        };
        assert_eq!(ack_id, Some(expected_id));
        let SioEvent::Ack { id, args } = c.next().await else {
            panic!("phải nhận ack");
        };
        assert_eq!(id, expected_id);
        let v: Value = serde_json::from_str(&args[0]).unwrap();
        assert_eq!(v, json!({"got": {"n": expected_id}}));
    }
}

#[tokio::test]
async fn custom_namespace_with_auth_from_field_or_url_path() {
    let server = testkit::socketio_server(25_000);
    let io = SocketIoSpec {
        namespace: "admin".into(),
        auth: r#"{"token":"secret"}"#.into(),
        ..Default::default()
    };
    let mut c = open(spec(server.url(), io));
    let SioEvent::Connected { namespace, .. } = c.next().await else {
        panic!("phải vào /admin");
    };
    assert_eq!(namespace, "/admin");
    let hello = c.event("hello").await;
    assert_eq!(hello["ns"], "/admin");
    assert_eq!(hello["auth"], json!({"token": "secret"}));
    c.emit("echo", vec![SioArg::json("1")], false);
    assert_eq!(c.event("echo").await, json!(1));

    // Namespace lấy từ path của URL như socket.io-client.
    let io = SocketIoSpec {
        auth: r#"{"token":"secret"}"#.into(),
        ..Default::default()
    };
    let mut c = open(spec(format!("{}/admin", server.url()), io));
    assert!(
        matches!(c.next().await, SioEvent::Connected { namespace, .. } if namespace == "/admin")
    );
}

#[tokio::test]
async fn rejected_namespace_reports_connect_error() {
    let server = testkit::socketio_server(25_000);
    let io = SocketIoSpec {
        namespace: "/admin".into(),
        auth: r#"{"token":"sai"}"#.into(),
        ..Default::default()
    };
    let mut c = open(spec(server.url(), io));
    assert_eq!(
        c.next().await,
        SioEvent::ConnectError("unauthorized".into())
    );
    assert_eq!(c.closed().await, "server từ chối namespace");
}

#[tokio::test]
async fn invalid_auth_json_is_rejected_before_connecting() {
    let io = SocketIoSpec {
        auth: "[1]".into(),
        ..Default::default()
    };
    let c = open(spec("http://127.0.0.1:1".into(), io));
    assert!(c.closed().await.contains("auth phải là JSON object"));
}

#[tokio::test]
async fn client_disconnect_reaches_server() {
    let server = testkit::socketio_server(25_000);
    let mut c = open(spec(server.url(), SocketIoSpec::default()));
    c.event("hello").await;
    c.cmds.send(SioCommand::Disconnect).unwrap();
    assert_eq!(c.closed().await, "đã ngắt kết nối");
    for _ in 0..100 {
        if server.disconnect_count() == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("server không thấy disconnect");
}

#[tokio::test]
async fn dropping_command_sender_disconnects() {
    let server = testkit::socketio_server(25_000);
    let mut c = open(spec(server.url(), SocketIoSpec::default()));
    c.event("hello").await;
    let (tx, _) = unbounded_channel();
    drop(std::mem::replace(&mut c.cmds, tx));
    assert_eq!(c.closed().await, "đã ngắt kết nối");
}

#[tokio::test]
async fn server_disconnect_is_reported() {
    let server = testkit::socketio_server(25_000);
    let mut c = open(spec(server.url(), SocketIoSpec::default()));
    c.event("hello").await;
    c.emit("bye", vec![], false);
    assert_eq!(c.closed().await, "server ngắt namespace");
}

#[tokio::test]
async fn connection_survives_several_ping_cycles() {
    // Ping mỗi 100 ms, chờ pong 100 ms: không trả pong thì server ngắt sau ~200 ms.
    let server = testkit::socketio_server(100);
    let mut c = open(spec(server.url(), SocketIoSpec::default()));
    c.event("hello").await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    c.emit("echo", vec![SioArg::text("còn sống")], false);
    assert_eq!(c.event("echo").await, json!("còn sống"));
    assert_eq!(server.disconnect_count(), 0);
}

#[tokio::test]
async fn unreachable_server_closes_with_error() {
    let c = open(spec("http://127.0.0.1:1".into(), SocketIoSpec::default()));
    assert!(c.closed().await.contains("không kết nối được"));
}
