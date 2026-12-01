//! Test proxy: mock server trong `testkit` đóng vai proxy HTTP.
//!
//! Request tới đích không kết nối được (`127.0.0.1:1`) chỉ thành công khi đi qua proxy.
//! Proxy nhận request dạng absolute-form (`GET http://127.0.0.1:1/inspect`), nên `/inspect`
//! trả lại `uri` đầy đủ: bằng chứng request đã đi qua proxy.

use rest_tool_core::{Error, HttpClient, ProxyMode, ProxySettings, RequestSpec};

const UNREACHABLE: &str = "http://127.0.0.1:1/inspect";

#[tokio::test]
async fn custom_proxy_routes_request_through_proxy() {
    let proxy = testkit::http_server();
    let client = HttpClient::with_proxy(&ProxySettings::custom(proxy.url(""))).unwrap();
    let resp = client
        .execute(&RequestSpec::get(UNREACHABLE))
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
    let v: serde_json::Value = serde_json::from_str(&resp.body).unwrap();
    assert_eq!(v["uri"], UNREACHABLE, "{}", resp.body);
}

#[tokio::test]
async fn custom_proxy_without_scheme_defaults_to_http() {
    let proxy = testkit::http_server();
    let client = HttpClient::with_proxy(&ProxySettings::custom(proxy.addr.to_string())).unwrap();
    let resp = client
        .execute(&RequestSpec::get(UNREACHABLE))
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
}

#[tokio::test]
async fn custom_proxy_bypass_list_connects_directly() {
    let proxy = testkit::http_server();
    let mut settings = ProxySettings::custom(proxy.url(""));
    settings.bypass = "localhost, 127.0.0.1".into();
    let client = HttpClient::with_proxy(&settings).unwrap();
    let err = client
        .execute(&RequestSpec::get(UNREACHABLE))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Connect(_)), "{err:?}");
}

#[tokio::test]
async fn off_mode_connects_directly() {
    let client = HttpClient::with_proxy(&ProxySettings::off()).unwrap();
    let err = client
        .execute(&RequestSpec::get(UNREACHABLE))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Connect(_)), "{err:?}");

    let server = testkit::http_server();
    let resp = client
        .execute(&RequestSpec::get(server.url("/hello")))
        .await
        .unwrap();
    assert_eq!(resp.body, "hello");
}

#[tokio::test]
async fn auto_mode_builds_and_sends() {
    let client = HttpClient::with_proxy(&ProxySettings::default()).unwrap();
    let server = testkit::http_server();
    let resp = client
        .execute(&RequestSpec::get(server.url("/hello")))
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
}

#[test]
fn invalid_custom_proxy_is_rejected() {
    for url in ["", "   ", "socks5://127.0.0.1:1080", "ftp://h:21"] {
        let s = ProxySettings::custom(url);
        assert!(s.validate().is_err(), "{url:?} phải bị từ chối");
        assert!(
            matches!(HttpClient::with_proxy(&s), Err(Error::Proxy(_))),
            "{url:?}"
        );
    }
    // Off/Auto không cần URL.
    for mode in [ProxyMode::Off, ProxyMode::Auto] {
        let s = ProxySettings {
            mode,
            ..Default::default()
        };
        assert!(s.validate().is_ok());
    }
    assert!(
        ProxySettings::custom("http://u:p@proxy:3128")
            .validate()
            .is_ok()
    );
}

#[test]
fn settings_roundtrip_json_and_default_is_auto() {
    let mut s = ProxySettings::custom("http://p:8080");
    s.bypass = "localhost".into();
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"mode\":\"custom\""), "{json}");
    assert_eq!(serde_json::from_str::<ProxySettings>(&json).unwrap(), s);
    // File cũ/thiếu trường: dùng mặc định Auto.
    let d: ProxySettings = serde_json::from_str("{}").unwrap();
    assert_eq!(d.mode, ProxyMode::Auto);
}
