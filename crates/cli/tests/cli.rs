//! Test đầu-cuối: chạy đúng binary `rt` như người dùng gọi.

use std::process::Command;

use serde_json::Value;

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
