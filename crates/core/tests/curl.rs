//! Test cho chuyển đổi request ↔ curl (task 002).

use std::process::Command;

use rest_tool_core::curl::split_bash_args;
use rest_tool_core::{CurlError, Header, RequestSpec, parse_curl, to_curl};
use serde_json::Value;

fn spec(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> RequestSpec {
    RequestSpec {
        method: method.into(),
        url: url.into(),
        headers: headers.iter().map(|(k, v)| Header::new(*k, *v)).collect(),
        body: body.map(Into::into),
        timeout_ms: None,
    }
}

fn parse(cmd: &str) -> RequestSpec {
    let parsed = parse_curl(cmd).unwrap_or_else(|e| panic!("parse lỗi {e:?} cho: {cmd}"));
    assert!(
        parsed.warnings.is_empty(),
        "không mong có cảnh báo: {:?}",
        parsed.warnings
    );
    parsed.spec
}

fn header<'a>(s: &'a RequestSpec, name: &str) -> Option<&'a str> {
    s.headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

// --- Tiêu chí 1: định dạng xuất ------------------------------------------------

#[test]
fn to_curl_simple_get() {
    assert_eq!(
        to_curl(&spec("GET", "http://x/a?b=1", &[], None)),
        "curl 'http://x/a?b=1'"
    );
}

#[test]
fn to_curl_escapes_single_quotes_and_orders_flags() {
    let mut s = spec(
        "PUT",
        "http://x/it's",
        &[("Content-Type", "text/plain"), ("X-Empty", "")],
        Some("it's"),
    );
    s.timeout_ms = Some(1500);
    assert_eq!(
        to_curl(&s),
        r"curl -X PUT 'http://x/it'\''s' -H 'Content-Type: text/plain' -H 'X-Empty;' --data-raw 'it'\''s' --max-time 1.5"
    );
}

#[test]
fn to_curl_omits_default_method_and_uses_dash_i_for_head() {
    let post = spec("POST", "http://x", &[("Content-Type", "a/b")], Some("1"));
    assert!(!to_curl(&post).contains("-X"));
    assert_eq!(
        to_curl(&spec("HEAD", "http://x", &[], None)),
        "curl -I 'http://x'"
    );
}

// --- Tiêu chí 2: chạy curl thật ---------------------------------------------------

/// Chạy lệnh do `to_curl` xuất ra bằng curl thật (không qua shell) và trả JSON của /inspect.
fn run_real_curl(command: &str) -> Value {
    let args = split_bash_args(command).expect("tách đối số");
    assert_eq!(args[0], "curl");
    let out = Command::new("curl")
        .arg("-sS")
        .args(&args[1..])
        .output()
        .expect("không chạy được curl; cần curl trong PATH");
    assert!(
        out.status.success(),
        "curl thất bại: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "output không phải JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

#[test]
fn real_curl_receives_exactly_what_to_curl_describes() {
    let server = testkit::http_server();
    let tricky =
        "{\"tên\":\"Hà Nội\",\"q\":\"it's \\\"x\\\"\",\"s\":\"$HOME `id` \\\\ !\"}\nline 2\ttab";
    let cases = vec![
        spec(
            "GET",
            &server.url("/inspect/a?x=1&y=a%20b"),
            &[("X-A", "1"), ("Accept", "text/plain")],
            None,
        ),
        spec(
            "POST",
            &server.url("/inspect"),
            &[("Content-Type", "application/json")],
            Some(tricky),
        ),
        spec(
            "PUT",
            &server.url("/inspect"),
            &[("Content-Type", "text/plain"), ("X-Empty", "")],
            Some("@not-a-file"),
        ),
        spec("DELETE", &server.url("/inspect/9"), &[], None),
        spec(
            "PATCH",
            &server.url("/inspect"),
            &[("Content-Type", "text/plain")],
            Some(""),
        ),
    ];

    for s in cases {
        let cmd = to_curl(&s);
        let got = run_real_curl(&cmd);
        assert_eq!(got["method"], s.method, "method, lệnh: {cmd}");
        let want_uri = s.url.split_once(&server.addr.to_string()).unwrap().1;
        assert_eq!(got["uri"], want_uri, "uri, lệnh: {cmd}");
        assert_eq!(
            got["body"],
            s.body.clone().unwrap_or_default(),
            "body, lệnh: {cmd}"
        );
        let sent: Vec<(String, String)> = got["headers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p[0].as_str().unwrap().to_string(),
                    p[1].as_str().unwrap().to_string(),
                )
            })
            .collect();
        for h in &s.headers {
            assert!(
                sent.iter()
                    .any(|(k, v)| k.eq_ignore_ascii_case(&h.name) && *v == h.value),
                "server không nhận được header {}: {:?}; nhận: {sent:?}; lệnh: {cmd}",
                h.name,
                h.value
            );
        }
    }
}

// --- Tiêu chí 3: round-trip --------------------------------------------------------

#[test]
fn parse_of_to_curl_round_trips() {
    let mut with_timeout = spec("GET", "https://h/p", &[("A", "b")], None);
    with_timeout.timeout_ms = Some(1234);
    let cases = vec![
        spec("GET", "http://h/", &[], None),
        spec("HEAD", "http://h/", &[], None),
        spec(
            "DELETE",
            "http://h/1",
            &[("Authorization", "Bearer t")],
            None,
        ),
        spec(
            "POST",
            "http://h/",
            &[("Content-Type", "application/json")],
            Some("{\"a\":\"it's\"}\n"),
        ),
        spec(
            "GET",
            "http://h/",
            &[("Content-Type", "text/plain")],
            Some("body on GET"),
        ),
        spec(
            "PUT",
            "http://h/",
            &[("X-Empty", ""), ("Content-Type", "x/y")],
            Some(""),
        ),
        with_timeout,
    ];
    for s in cases {
        let cmd = to_curl(&s);
        assert_eq!(parse(&cmd), s, "lệnh: {cmd}");
    }
}

// --- Tiêu chí 4: quoting bash ----------------------------------------------------

#[test]
fn bash_quoting_variants() {
    let s = parse(
        "curl \"http://h/a\" -H \"X-Q: say \\\"hi\\\" \\$5 \\\\ \\n\" --data-raw $'a\\nb\\t\\'c\\'\\u0111\\x41' \\\n  -H 'Content-Type: '\"mixed\"plain",
    );
    assert_eq!(s.url, "http://h/a");
    assert_eq!(header(&s, "X-Q"), Some(r#"say "hi" $5 \ \n"#));
    assert_eq!(s.body.as_deref(), Some("a\nb\t'c'đA"));
    assert_eq!(header(&s, "Content-Type"), Some("mixedplain"));
}

#[test]
fn chrome_bash_sample() {
    let s = parse(
        "curl 'https://api.example.com/v1/items?x=1' \\\n  -H 'accept: application/json' \\\n  -H 'content-type: application/json' \\\n  --data-raw '{\"name\":\"a b\",\"n\":1}'",
    );
    assert_eq!(s.method, "POST");
    assert_eq!(s.url, "https://api.example.com/v1/items?x=1");
    assert_eq!(header(&s, "content-type"), Some("application/json"));
    assert_eq!(s.body.as_deref(), Some(r#"{"name":"a b","n":1}"#));
}

// --- Tiêu chí 5: cmd của Chrome -------------------------------------------------

#[test]
fn chrome_cmd_sample() {
    let s = parse(concat!(
        "curl ^\"https://api.example.com/v1/items?x=1^&y=2^\" ^\r\n",
        "  -H ^\"accept: application/json^\" ^\r\n",
        "  -H ^\"content-type: application/json^\" ^\r\n",
        "  --data-raw ^\"^{^\\^\"name^\\^\":^\\^\"a b^\\^\",^\\^\"n^\\^\":1^}^\"",
    ));
    assert_eq!(s.method, "POST");
    assert_eq!(s.url, "https://api.example.com/v1/items?x=1&y=2");
    assert_eq!(header(&s, "accept"), Some("application/json"));
    assert_eq!(s.body.as_deref(), Some(r#"{"name":"a b","n":1}"#));
}

// --- Tiêu chí 6, 7: cờ và hành vi giống curl -----------------------------------------

#[test]
fn data_implies_post_and_form_content_type() {
    let s = parse("curl http://h -d a=1 -d b=2");
    assert_eq!(s.method, "POST");
    assert_eq!(s.body.as_deref(), Some("a=1&b=2"));
    assert_eq!(
        header(&s, "content-type"),
        Some("application/x-www-form-urlencoded")
    );
}

#[test]
fn explicit_method_and_attached_short_values() {
    let s = parse("curl -XPUT -HX-A:1 -sSL http://h --data-binary x");
    assert_eq!(s.method, "PUT");
    assert_eq!(header(&s, "X-A"), Some("1"));
    assert_eq!(s.body.as_deref(), Some("x"));
}

#[test]
fn data_urlencode_forms() {
    let s = parse(
        "curl http://h --data-urlencode 'q=a b&c' --data-urlencode '=x/y' --data-urlencode 'đ'",
    );
    assert_eq!(s.body.as_deref(), Some("q=a%20b%26c&x%2Fy&%C4%91"));
}

#[test]
fn json_flag_sets_headers() {
    let s = parse("curl --json '{\"a\":1}' http://h");
    assert_eq!(s.method, "POST");
    assert_eq!(header(&s, "content-type"), Some("application/json"));
    assert_eq!(header(&s, "accept"), Some("application/json"));
}

#[test]
fn get_flag_moves_data_to_query() {
    let s = parse("curl -G http://h/s?a=1 -d q=x -d n=2");
    assert_eq!(s.method, "GET");
    assert_eq!(s.url, "http://h/s?a=1&q=x&n=2");
    assert_eq!(s.body, None);
    assert_eq!(header(&s, "content-type"), None);
}

#[test]
fn head_user_agent_referer_cookie_user_url_timeout() {
    let s = parse(
        "curl -I -u alice:s3cret -A ua/1 -e http://ref -b 'a=1; b=2' --url example.com:8080/p -m 2.5",
    );
    assert_eq!(s.method, "HEAD");
    assert_eq!(s.url, "http://example.com:8080/p");
    assert_eq!(header(&s, "authorization"), Some("Basic YWxpY2U6czNjcmV0"));
    assert_eq!(header(&s, "user-agent"), Some("ua/1"));
    assert_eq!(header(&s, "referer"), Some("http://ref"));
    assert_eq!(header(&s, "cookie"), Some("a=1; b=2"));
    assert_eq!(s.timeout_ms, Some(2500));
}

#[test]
fn curl_exe_and_path_prefix_accepted() {
    assert_eq!(parse("curl.exe http://h").url, "http://h");
    assert_eq!(parse("/usr/bin/curl http://h").url, "http://h");
}

// --- Tiêu chí 8: cảnh báo ---------------------------------------------------------

#[test]
fn unsupported_flags_become_warnings() {
    let p = parse_curl(
        "curl -k -F file=@a.png -x http://proxy:3128 -o out.txt -d @body.json --frobnicate http://h http://other",
    )
    .unwrap();
    assert_eq!(p.spec.url, "http://h");
    assert_eq!(p.spec.body, None);
    let joined = p.warnings.join("\n");
    for needle in [
        "insecure",
        "multipart",
        "--proxy",
        "--output",
        "@body.json",
        "--frobnicate",
        "http://other",
    ] {
        assert!(
            joined.contains(needle),
            "thiếu cảnh báo về {needle}: {joined}"
        );
    }
}

#[test]
fn header_removal_syntax_is_warned_not_sent() {
    let p = parse_curl("curl http://h -H 'Accept:'").unwrap();
    assert!(p.spec.headers.is_empty());
    assert_eq!(p.warnings.len(), 1);
}

// --- Tiêu chí 9: lỗi ---------------------------------------------------------------

#[test]
fn errors_are_clear() {
    assert_eq!(parse_curl("wget http://h"), Err(CurlError::NotCurl));
    assert_eq!(parse_curl("   "), Err(CurlError::NotCurl));
    assert_eq!(parse_curl("curl -s"), Err(CurlError::MissingUrl));
    assert_eq!(
        parse_curl("curl 'http://h"),
        Err(CurlError::UnterminatedQuote)
    );
    assert_eq!(
        parse_curl("curl http://h -H"),
        Err(CurlError::MissingValue("-H".into()))
    );
    assert!(matches!(
        parse_curl("curl http://h -m abc"),
        Err(CurlError::InvalidValue { .. })
    ));
}
