//! Test đầu-cuối: chạy đúng binary `rt` như người dùng gọi.

use std::process::Command;

use serde_json::{Value, json};

fn rt(args: &[&str]) -> (bool, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_rt"))
        .args(args)
        .output()
        .expect("chạy rt");
    let stdout = String::from_utf8(out.stdout).expect("stdout là UTF-8");
    let json = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout không phải JSON ({e}): {stdout}"));
    (out.status.success(), json)
}

fn rt_stdin(args: &[&str], input: &str) -> (bool, Value) {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_rt"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("chạy rt");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).expect("stdout là UTF-8");
    let json = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout không phải JSON ({e}): {stdout}"));
    (out.status.success(), json)
}

fn temp_file(tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "rest_tool-cli-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("col.json").to_string_lossy().into_owned()
}

fn ok(args: &[&str]) -> Value {
    let (success, v) = rt(args);
    assert!(success, "rt {args:?} thất bại: {v}");
    v
}

#[test]
fn col_full_workflow() {
    let server = testkit::http_server();
    let f = temp_file("flow");
    ok(&["col", "new", &f, "--name", "Demo"]);
    ok(&["col", "mkdir", &f, "Users/Admin"]);
    let curl = format!("curl {} -H 'X-From: col'", server.url("/headers"));
    let added = ok(&["col", "add", &f, "Users/Who am I", "--curl", &curl]);
    assert_eq!(added["path"], json!(["Users", "Who am I"]));
    ok(&[
        "col",
        "add",
        &f,
        "Ping",
        "--spec",
        &format!(r#"{{"url":"{}"}}"#, server.url("/hello")),
    ]);

    let ls = ok(&["col", "ls", &f]);
    assert_eq!(ls["name"], "Demo");
    assert_eq!(ls["requests"], 2);
    assert_eq!(ls["items"][0]["name"], "Users");
    assert_eq!(ls["items"][0]["items"][0]["name"], "Admin");
    assert_eq!(ls["items"][0]["items"][1]["name"], "Who am I");
    assert_eq!(ls["items"][1]["name"], "Ping");

    let resp = ok(&["col", "run", &f, "Users/Who am I"]);
    let echoed: Value = serde_json::from_str(resp["body"].as_str().unwrap()).unwrap();
    assert_eq!(echoed["x-from"], "col");

    let show = ok(&["col", "show", &f, "Ping"]);
    assert!(show["curl"].as_str().unwrap().starts_with("curl 'http://"));

    ok(&["col", "mv", &f, "Ping", "Users/Admin"]);
    ok(&["col", "rename", &f, "Users/Admin/Ping", "Ping 2"]);
    ok(&["col", "mv", &f, "Users/Who am I", "/", "--index", "0"]);
    let ls = ok(&["col", "ls", &f]);
    assert_eq!(ls["items"][0]["name"], "Who am I");
    assert_eq!(ls["items"][1]["items"][0]["items"][0]["name"], "Ping 2");

    ok(&["col", "rm", &f, "Users"]);
    let ls = ok(&["col", "ls", &f]);
    assert_eq!(ls["requests"], 1);
}

#[test]
fn col_errors_do_not_touch_file() {
    let f = temp_file("errors");
    std::fs::write(&f, "{ hỏng").unwrap();
    let (success, v) = rt(&["col", "mkdir", &f, "A"]);
    assert!(!success);
    assert!(v["error"].as_str().unwrap().contains("không hợp lệ"), "{v}");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "{ hỏng");

    let (success, _) = rt(&["col", "new", &f]);
    assert!(!success, "không được ghi đè file đã có");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "{ hỏng");

    let g = temp_file("errors2");
    ok(&["col", "new", &g]);
    let (success, v) = rt(&["col", "run", &g, "Không có"]);
    assert!(!success);
    assert!(v["error"].as_str().unwrap().contains("không tìm thấy"));
}

#[test]
fn to_curl_from_stdin_json() {
    let (ok, v) = rt_stdin(
        &["to-curl"],
        r#"{"method":"POST","url":"http://h/x","headers":[{"name":"Content-Type","value":"application/json"}],"body":"{\"a\":1}"}"#,
    );
    assert!(ok, "{v}");
    assert_eq!(
        v["curl"],
        r#"curl 'http://h/x' -H 'Content-Type: application/json' --data-raw '{"a":1}'"#
    );
}

#[test]
fn from_curl_argument_and_stdin_agree() {
    let cmd = "curl -X PUT 'http://h/a' -H 'X-A: 1' -d 'b=2' -k";
    let (ok1, a) = rt(&["from-curl", cmd]);
    let (ok2, b) = rt_stdin(&["from-curl"], cmd);
    assert!(ok1 && ok2);
    assert_eq!(a, b);
    assert_eq!(a["request"]["method"], "PUT");
    assert_eq!(a["request"]["body"], "b=2");
    assert_eq!(a["warnings"].as_array().unwrap().len(), 1);
}

#[test]
fn from_curl_then_send_hits_server() {
    let server = testkit::http_server();
    let cmd = format!("curl {} -H 'X-From: curl'", server.url("/headers"));
    let (ok, v) = rt(&["from-curl", &cmd]);
    assert!(ok);
    let req = &v["request"];
    let header = format!(
        "{}: {}",
        req["headers"][0]["name"].as_str().unwrap(),
        req["headers"][0]["value"].as_str().unwrap()
    );
    let (ok, resp) = rt(&["send", req["url"].as_str().unwrap(), "-H", &header]);
    assert!(ok);
    let echoed: Value = serde_json::from_str(resp["body"].as_str().unwrap()).unwrap();
    assert_eq!(echoed["x-from"], "curl");
}

#[test]
fn from_curl_invalid_is_json_error() {
    let (ok, v) = rt(&["from-curl", "wget http://h"]);
    assert!(!ok);
    assert!(v["error"].as_str().unwrap().contains("curl"));
}

#[test]
fn send_get_prints_response_json() {
    let server = testkit::http_server();
    let (ok, v) = rt(&["send", &server.url("/hello")]);
    assert!(ok);
    assert_eq!(v["status"], 200);
    assert_eq!(v["body"], "hello");
}

#[test]
fn send_post_with_header_and_body() {
    let server = testkit::http_server();
    let (ok, v) = rt(&[
        "send",
        &server.url("/echo"),
        "-X",
        "POST",
        "-H",
        "Content-Type: text/plain",
        "-d",
        "xin chào",
    ]);
    assert!(ok);
    assert_eq!(v["body"], "xin chào");
}

#[test]
fn bad_header_fails_with_json_error() {
    let (ok, v) = rt(&["send", "http://127.0.0.1:1/", "-H", "khong-co-dau-hai-cham"]);
    assert!(!ok);
    assert!(v["error"].as_str().unwrap().contains("header"));
}

#[test]
fn repeat_prints_summary() {
    let server = testkit::http_server();
    let (ok, v) = rt(&["send", &server.url("/hello"), "--repeat", "5"]);
    assert!(ok);
    assert_eq!(v["count"], 5);
    assert_eq!(v["ok"], 5);
    assert_eq!(v["failed"], 0);
}
