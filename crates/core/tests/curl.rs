//! Test cho chuyển đổi request ↔ curl (task 002).

use std::process::Command;

use rest_tool_core::curl::split_bash_args;
use rest_tool_core::{
    Auth, BodyKind, CurlError, FormField, Header, HttpClient, RequestSpec, parse_curl, to_curl,
};
use serde_json::Value;

fn spec(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> RequestSpec {
    RequestSpec {
        method: method.into(),
        url: url.into(),
        headers: headers.iter().map(|(k, v)| Header::new(*k, *v)).collect(),
        body: body.map(Into::into),
        timeout_ms: None,
        ..Default::default()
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
    let mut with_bearer = spec("DELETE", "http://h/1", &[], None);
    with_bearer.auth = Some(Auth::Bearer { token: "t".into() });
    let mut multipart = spec("POST", "http://h/up", &[], None);
    multipart.body_kind = Some(BodyKind::Multipart);
    multipart.form = vec![
        FormField::text("ghi chú", "a;type=b @c <d"),
        FormField::file("ảnh", "C:/thư mục/a.png"),
    ];
    let cases = vec![
        spec("GET", "http://h/", &[], None),
        spec("HEAD", "http://h/", &[], None),
        with_bearer,
        multipart,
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

// --- Auth / kiểu body (task auth-body-type) ----------------------------------------

#[test]
fn bearer_from_curl_goes_to_auth_tab() {
    let p = parse("curl http://h -H 'authorization: bearer abc.def' -H 'X: 1'");
    assert_eq!(
        p.auth,
        Some(Auth::Bearer {
            token: "abc.def".into()
        })
    );
    assert_eq!(
        p.headers,
        vec![Header::new("X", "1")],
        "không giữ header trùng"
    );
    let p = parse("curl --oauth2-bearer tok http://h");
    assert_eq!(
        p.auth,
        Some(Auth::Bearer {
            token: "tok".into()
        })
    );
    assert!(p.headers.is_empty());
    // Basic không phải Bearer: vẫn là header.
    let p = parse("curl -u a:b http://h");
    assert_eq!(p.auth, None);
    assert!(header(&p, "authorization").unwrap().starts_with("Basic "));
}

#[test]
fn form_flags_become_multipart_fields() {
    let p = parse(
        "curl http://h -F 'name=An' -F 'avatar=@/tmp/a b.png;type=image/png' --form-string 'raw=@x;type=y'",
    );
    assert_eq!(p.method, "POST");
    assert_eq!(p.body_kind, Some(BodyKind::Multipart));
    assert_eq!(
        p.form,
        vec![
            FormField::text("name", "An"),
            FormField::file("avatar", "/tmp/a b.png"),
            FormField::text("raw", "@x;type=y"),
        ]
    );
}

#[test]
fn json_flag_sets_json_kind() {
    assert_eq!(
        parse("curl --json '{}' http://h").body_kind,
        Some(BodyKind::Json)
    );
    assert_eq!(parse("curl -d a=1 http://h").body_kind, None);
}

#[test]
fn to_curl_adds_auto_headers_and_encodes_form() {
    let mut s = spec("POST", "http://h", &[], None);
    s.auth = Some(Auth::Bearer { token: "t".into() });
    s.form = vec![FormField::text("a", "1 2"), FormField::text("b", "&")];
    assert_eq!(
        to_curl(&s),
        "curl 'http://h' -H 'Authorization: Bearer t' -H 'Content-Type: application/x-www-form-urlencoded' --data-raw 'a=1%202&b=%26'"
    );
    let mut j = spec("POST", "http://h", &[], Some(r#"{"a":1}"#));
    j.body_kind = Some(BodyKind::Json);
    assert_eq!(
        to_curl(&j),
        r#"curl 'http://h' -H 'Content-Type: application/json' --data-raw '{"a":1}'"#
    );
}

#[test]
fn real_curl_and_rest_tool_send_same_auth_form_and_multipart() {
    let server = testkit::http_server();
    let dir = std::env::temp_dir().join(format!("rest_tool-mp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("tệp.txt");
    std::fs::write(&file, "nội dung file").unwrap();

    let mut form = spec("PUT", &server.url("/inspect/form"), &[], None);
    form.auth = Some(Auth::Bearer {
        token: "jwt.a.b".into(),
    });
    form.form = vec![
        FormField::text("tên", "Hà Nội"),
        FormField::text("x", "1&2"),
    ];

    let mut multi = spec("POST", &server.url("/inspect/up"), &[], None);
    multi.body_kind = Some(BodyKind::Multipart);
    multi.form = vec![
        FormField::text("ghi chú", "a;b"),
        FormField::file("f", file.to_string_lossy()),
    ];

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let client = HttpClient::new().unwrap();
    for s in [form, multi] {
        let by_curl = run_real_curl(&to_curl(&s));
        let resp = rt.block_on(client.execute(&s)).unwrap();
        let by_us: Value = serde_json::from_str(&resp.body).unwrap();
        let get = |v: &Value, name: &str| -> Option<String> {
            v["headers"].as_array().unwrap().iter().find_map(|p| {
                (p[0].as_str().unwrap().eq_ignore_ascii_case(name))
                    .then(|| p[1].as_str().unwrap().to_string())
            })
        };
        assert_eq!(by_curl["method"], by_us["method"]);
        assert_eq!(get(&by_curl, "authorization"), get(&by_us, "authorization"));
        let (ct_curl, ct_us) = (
            get(&by_curl, "content-type").unwrap(),
            get(&by_us, "content-type").unwrap(),
        );
        if s.form.iter().any(|f| f.file) {
            // Boundary khác nhau giữa hai bên: so phần nội dung các phần.
            assert!(
                ct_curl.starts_with("multipart/form-data")
                    && ct_us.starts_with("multipart/form-data")
            );
            for body in [&by_curl["body"], &by_us["body"]] {
                let b = body.as_str().unwrap();
                assert!(b.contains("name=\"ghi chú\"") && b.contains("a;b"), "{b}");
                assert!(
                    b.contains("filename=\"tệp.txt\"") && b.contains("nội dung file"),
                    "{b}"
                );
            }
        } else {
            assert_eq!(ct_curl, ct_us);
            assert_eq!(by_curl["body"], by_us["body"]);
            assert_eq!(by_us["body"], "t%C3%AAn=H%C3%A0%20N%E1%BB%99i&x=1%262");
            assert_eq!(
                get(&by_us, "authorization").as_deref(),
                Some("Bearer jwt.a.b")
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missing_multipart_file_is_a_clear_error() {
    let mut s = spec("POST", "http://127.0.0.1:1/", &[], None);
    s.body_kind = Some(BodyKind::Multipart);
    s.form = vec![FormField::file("f", "khong-co-file.bin")];
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let err = rt
        .block_on(HttpClient::new().unwrap().execute(&s))
        .unwrap_err();
    assert!(err.to_string().contains("khong-co-file.bin"), "{err}");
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
fn url_starting_with_variable_gets_no_scheme_prefix() {
    assert_eq!(parse("curl '{{base_url}}/u'").url, "{{base_url}}/u");
    assert_eq!(
        parse("curl example.com/{{id}}").url,
        "http://example.com/{{id}}"
    );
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
        "curl -k -F 'x=<a.txt' -x http://proxy:3128 -o out.txt -d @body.json --frobnicate http://h http://other",
    )
    .unwrap();
    assert_eq!(p.spec.url, "http://h");
    assert_eq!(p.spec.body, None);
    let joined = p.warnings.join("\n");
    for needle in [
        "insecure",
        "x=<a.txt",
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
