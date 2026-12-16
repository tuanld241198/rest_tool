//! Test tích hợp cho HTTP, chạy với mock server cục bộ trong `testkit`.

use rest_tool_core::{Error, Header, HttpClient, RequestSpec};

fn client() -> HttpClient {
    HttpClient::new().expect("tạo client")
}

#[tokio::test]
async fn get_returns_status_and_body() {
    let server = testkit::http_server();
    let resp = client()
        .execute(&RequestSpec::get(server.url("/hello")))
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body, "hello");
    assert_eq!(resp.size_bytes, 5);
}

#[tokio::test]
async fn post_sends_body_and_headers() {
    let server = testkit::http_server();
    let spec = RequestSpec {
        method: "POST".into(),
        url: server.url("/echo"),
        headers: vec![Header::new("Content-Type", "application/json")],
        body: Some(r#"{"a":1}"#.into()),
        timeout_ms: None,
        ..Default::default()
    };
    let resp = client().execute(&spec).await.unwrap();
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body, r#"{"a":1}"#);
    let ct = resp
        .headers
        .iter()
        .find(|h| h.name == "content-type")
        .map(|h| h.value.as_str());
    assert_eq!(ct, Some("application/json"));
}

#[tokio::test]
async fn method_is_case_insensitive() {
    let server = testkit::http_server();
    for m in ["put", "Patch", "DELETE"] {
        let mut spec = RequestSpec::get(server.url("/method"));
        spec.method = m.into();
        let resp = client().execute(&spec).await.unwrap();
        assert_eq!(resp.body, m.to_ascii_uppercase());
    }
}

#[tokio::test]
async fn custom_headers_reach_server() {
    let server = testkit::http_server();
    let mut spec = RequestSpec::get(server.url("/headers"));
    spec.headers.push(Header::new("X-Test", "abc"));
    let resp = client().execute(&spec).await.unwrap();
    let got: serde_json::Value = serde_json::from_str(&resp.body).unwrap();
    assert_eq!(got["x-test"], "abc");
    let ua = format!("rest_tool/{}", rest_tool_core::VERSION);
    assert_eq!(got["user-agent"], ua.as_str());
}

/// Không đặt `RT_VERSION` lúc build (cargo test thường): version là version trong Cargo.toml.
/// `scripts/release.ps1` đặt `RT_VERSION` để bản release mang đúng version của nhánh release.
#[test]
fn version_defaults_to_cargo_version() {
    match option_env!("RT_VERSION") {
        Some(v) => assert_eq!(rest_tool_core::VERSION, v),
        None => assert_eq!(rest_tool_core::VERSION, env!("CARGO_PKG_VERSION")),
    }
}

#[tokio::test]
async fn error_status_is_a_response_not_an_error() {
    let server = testkit::http_server();
    let resp = client()
        .execute(&RequestSpec::get(server.url("/status/404")))
        .await
        .unwrap();
    assert_eq!(resp.status, 404);
}

#[tokio::test]
async fn timeout_is_reported() {
    let server = testkit::http_server();
    let mut spec = RequestSpec::get(server.url("/slow/2000"));
    spec.timeout_ms = Some(100);
    let err = client().execute(&spec).await.unwrap_err();
    assert!(matches!(err, Error::Timeout(100)), "nhận được: {err:?}");
}

#[tokio::test]
async fn connection_refused_is_reported() {
    // Lấy một cổng trống rồi đóng lại để chắc chắn không có ai nghe.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let err = client()
        .execute(&RequestSpec::get(format!("http://127.0.0.1:{port}/")))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Connect(_)), "nhận được: {err:?}");
}

#[tokio::test]
async fn invalid_method_and_header_are_rejected() {
    let server = testkit::http_server();
    let mut spec = RequestSpec::get(server.url("/hello"));
    spec.method = "BAD METHOD".into();
    assert!(matches!(
        client().execute(&spec).await,
        Err(Error::InvalidMethod(_))
    ));

    let mut spec = RequestSpec::get(server.url("/hello"));
    spec.headers.push(Header::new("Bad Name", "x"));
    assert!(matches!(
        client().execute(&spec).await,
        Err(Error::InvalidHeader(_))
    ));
}

/// Task 029: request có `Accept-Encoding: gzip` (như lệnh curl chép từ app) và server trả body nén:
/// body hiện ra là JSON đã giải nén, không phải byte nhị phân. Kiểu chưa hỗ trợ / hỏng: lời nhắn rõ.
#[tokio::test]
async fn compressed_response_body_is_decoded() {
    let server = testkit::http_server();
    let get = |enc: &str| {
        let mut spec = RequestSpec::get(server.url(&format!("/compressed/{enc}")));
        spec.headers = vec![Header::new("accept-encoding", "gzip")];
        spec
    };
    for enc in ["gzip", "deflate", "rawdeflate"] {
        let resp = client().execute(&get(enc)).await.unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, testkit::COMPRESSED_JSON, "{enc}");
        assert_eq!(resp.size_bytes, testkit::COMPRESSED_JSON.len(), "{enc}");
        assert!(
            resp.headers.iter().any(|h| h.name == "content-encoding"),
            "vẫn hiện header gốc"
        );
    }
    let br = client().execute(&get("br")).await.unwrap();
    assert!(
        br.body.contains("\"br\"") && br.body.contains("Accept-Encoding"),
        "{}",
        br.body
    );
    let bad = client().execute(&get("bad-gzip")).await.unwrap();
    assert!(
        bad.body.starts_with("(Không giải nén được body gzip"),
        "{}",
        bad.body
    );
}
