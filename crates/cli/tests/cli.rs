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
fn col_env_configure_and_run_with_variables() {
    let server = testkit::http_server();
    let f = temp_file("env");
    ok(&["col", "new", &f]);
    ok(&[
        "col",
        "add",
        &f,
        "Who",
        "--curl",
        "curl '{{base_url}}/headers' -H 'X-Env: {{name}}'",
    ]);

    // Chưa chọn môi trường: thiếu biến → lỗi rõ ràng, không gửi.
    let (success, v) = rt(&["col", "run", &f, "Who"]);
    assert!(!success);
    let msg = v["error"].as_str().unwrap();
    assert!(msg.contains("thiếu biến: base_url, name"), "{msg}");

    ok(&["col", "env", "add", &f, "Dev"]);
    ok(&["col", "env", "add", &f, "Prod"]);
    let (success, v) = rt(&["col", "env", "add", &f, "Dev"]);
    assert!(!success && v["error"].as_str().unwrap().contains("đã có"));
    ok(&["col", "env", "set", &f, "Dev", "base_url", &server.url("")]);
    ok(&["col", "env", "set", &f, "Dev", "name", "dev"]);
    ok(&[
        "col",
        "env",
        "set",
        &f,
        "Prod",
        "base_url",
        "http://không-dùng",
    ]);
    ok(&["col", "env", "use", &f, "Dev"]);

    let ls = ok(&["col", "env", "ls", &f]);
    assert_eq!(ls["active"], "Dev");
    assert_eq!(ls["environments"][0]["variables"][1]["value"], "dev");

    let resp = ok(&["col", "run", &f, "Who"]);
    let echoed: Value = serde_json::from_str(resp["body"].as_str().unwrap()).unwrap();
    assert_eq!(echoed["x-env"], "dev");

    // --var ghi đè biến của môi trường cho một lần chạy.
    let resp = ok(&["col", "run", &f, "Who", "--var", "name=override"]);
    let echoed: Value = serde_json::from_str(resp["body"].as_str().unwrap()).unwrap();
    assert_eq!(echoed["x-env"], "override");

    // --env chọn môi trường khác chỉ cho lần chạy này; Prod thiếu biến `name`.
    let (success, v) = rt(&["col", "run", &f, "Who", "--env", "Prod"]);
    assert!(!success);
    assert!(
        v["error"]
            .as_str()
            .unwrap()
            .contains("thiếu biến: name (môi trường: Prod)")
    );

    ok(&["col", "env", "unset", &f, "Dev", "name"]);
    let (success, _) = rt(&["col", "env", "unset", &f, "Dev", "name"]);
    assert!(!success, "xoá biến không có là lỗi");
    ok(&["col", "env", "rm", &f, "Dev"]);
    let ls = ok(&["col", "env", "ls", &f]);
    assert_eq!(
        ls["active"],
        Value::Null,
        "xoá môi trường đang dùng thì bỏ chọn"
    );
    ok(&["col", "env", "use", &f]);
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

#[test]
fn col_export_import_three_formats() {
    let f = temp_file("exch");
    ok(&["col", "new", &f, "--name", "Gốc"]);
    ok(&[
        "col",
        "add",
        &f,
        "Users/List",
        "--curl",
        "curl http://h/u -H 'A: <1>'",
    ]);
    ok(&["col", "env", "add", &f, "Dev"]);
    ok(&["col", "env", "set", &f, "Dev", "base", "http://h"]);
    ok(&["col", "env", "use", &f, "Dev"]);
    let dir = std::path::Path::new(&f).parent().unwrap().to_path_buf();

    for fmt in ["json", "xml", "postman"] {
        let out = dir
            .join(format!("out-{fmt}"))
            .to_string_lossy()
            .into_owned();
        let e = ok(&["col", "export", &f, &out, "--format", fmt]);
        assert_eq!(e["format"], fmt);
        assert!(std::path::Path::new(&out).exists());

        // File chưa có: tạo collection mới từ file nhập (tự nhận diện định dạng).
        let fresh = dir
            .join(format!("fresh-{fmt}.json"))
            .to_string_lossy()
            .into_owned();
        let i = ok(&["col", "import", &fresh, &out]);
        assert_eq!(i["imported"], "Gốc");
        assert_eq!(i["requests"], 1);
        let show = ok(&["col", "show", &fresh, "Users/List"]);
        assert_eq!(show["request"]["headers"][0]["value"], "<1>");
        let env = ok(&["col", "env", "ls", &fresh]);
        assert_eq!(env["environments"][0]["variables"][0]["value"], "http://h");
    }

    // File đã có: thêm thành thư mục mới trong --into.
    let xml = dir.join("out-xml").to_string_lossy().into_owned();
    let i = ok(&[
        "col",
        "import",
        &f,
        &xml,
        "--format",
        "xml",
        "--into",
        "Nhập/XML",
    ]);
    assert_eq!(i["path"], json!(["Nhập", "XML", "Gốc"]));
    let ls = ok(&["col", "ls", &f]);
    assert_eq!(ls["requests"], 2);
    ok(&["col", "show", &f, "Nhập/XML/Gốc/Users/List"]);

    // Lỗi: định dạng sai, file nhập hỏng (collection không bị đổi).
    let before = std::fs::read_to_string(&f).unwrap();
    let (success, _) = rt_status(&["col", "export", &f, &xml, "--format", "yaml"]);
    assert!(!success);
    let (success, err) = rt_status(&["col", "export", &f, &xml, "--format", "yaak"]);
    assert!(!success);
    assert!(err.contains("chỉ nhập"), "{err}");
    let broken = dir.join("hong.xml");
    std::fs::write(&broken, "<collection><request name='a'></collection>").unwrap();
    let (success, v) = rt(&["col", "import", &f, &broken.to_string_lossy()]);
    assert!(!success);
    assert!(v["error"].as_str().unwrap().contains("XML"), "{v}");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), before);
}

#[test]
fn col_import_yaak() {
    let f = temp_file("yaak");
    let src = std::path::Path::new(&f).with_file_name("yaak.ott.json");
    std::fs::write(
        &src,
        r#"{"yaakSchema": 4, "resources": {
          "workspaces": [{"id": "w", "name": "ott"}],
          "environments": [{"workspaceId": "w", "name": "Base", "base": true,
                            "variables": [{"name": "host", "value": "http://h"}]}],
          "folders": [{"id": "f", "workspaceId": "w", "name": "svc"}],
          "httpRequests": [{"workspaceId": "w", "folderId": "f", "name": "get",
                            "method": "GET", "url": "${[ host ]}/x"}],
          "websocketRequests": [{"id": "ws"}]}}"#,
    )
    .unwrap();
    let src = src.to_string_lossy().into_owned();
    for args in [vec![], vec!["--format", "yaak"]] {
        let _ = std::fs::remove_file(&f);
        let mut cmd = vec!["col", "import", &f, &src];
        cmd.extend(args);
        let i = ok(&cmd);
        assert_eq!(i["imported"], "ott");
        assert_eq!(i["requests"], 1);
        assert!(
            i["warnings"][0].as_str().unwrap().contains("websocket"),
            "{i}"
        );
        let show = ok(&["col", "show", &f, "svc/get"]);
        assert_eq!(show["request"]["url"], "{{host}}/x");
    }
}

/// Chỉ lấy mã thoát (lỗi tham số của clap không in JSON).
fn rt_status(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rt"))
        .args(args)
        .output()
        .expect("chạy rt");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Chế độ Tự phát hiện (mặc định của `rt`) đọc `HTTP_PROXY` nhưng vẫn tự quyết theo host:
/// host công khai qua proxy (mock server), host nội bộ đi thẳng (task 027).
#[test]
fn auto_proxy_from_env_decides_by_host() {
    let proxy = testkit::http_server();
    let run = |url: &str| -> (bool, Value) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rt"));
        for k in [
            "HTTP_PROXY",
            "http_proxy",
            "HTTPS_PROXY",
            "https_proxy",
            "ALL_PROXY",
            "all_proxy",
            "NO_PROXY",
            "no_proxy",
            "REQUEST_METHOD",
        ] {
            cmd.env_remove(k);
        }
        let out = cmd
            .env("HTTP_PROXY", proxy.url(""))
            .args(["send", url])
            .output()
            .expect("chạy rt");
        let stdout = String::from_utf8(out.stdout).expect("stdout là UTF-8");
        (out.status.success(), serde_json::from_str(&stdout).unwrap())
    };
    let public = "http://api.example.invalid/inspect";
    let (ok, v) = run(public);
    assert!(ok, "{v}");
    let echoed: Value = serde_json::from_str(v["body"].as_str().unwrap()).unwrap();
    assert_eq!(echoed["uri"], public);

    let (ok, v) = run("http://127.0.0.1:1/inspect");
    assert!(
        !ok,
        "host nội bộ phải đi thẳng (cổng 1 đóng), không qua proxy: {v}"
    );
    assert!(v["error"].is_string(), "{v}");
}
