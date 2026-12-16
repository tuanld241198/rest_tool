//! Test proxy: mock server trong `testkit` đóng vai proxy HTTP.
//!
//! Proxy nhận request dạng absolute-form (`GET http://api.example.invalid/inspect`), nên `/inspect`
//! trả lại `uri` đầy đủ: bằng chứng request đã đi qua proxy. Host `.invalid` không bao giờ phân
//! giải được, nên request tới đó chỉ thành công khi qua proxy (và không gọi ra internet).
//! `127.0.0.1:1` không kết nối được: lỗi `Connect` là bằng chứng đã đi thẳng.

use std::time::Duration;

use rest_tool_core::{Error, HttpClient, ProxyMode, ProxySettings, RequestSpec};

const UNREACHABLE: &str = "http://127.0.0.1:1/inspect";
const PUBLIC: &str = "http://api.example.invalid/inspect";

async fn via_proxy(client: &HttpClient, url: &str) {
    let resp = client.execute(&RequestSpec::get(url)).await.unwrap();
    assert_eq!(resp.status, 200);
    let v: serde_json::Value = serde_json::from_str(&resp.body).unwrap();
    assert_eq!(v["uri"], url, "{}", resp.body);
}

async fn direct(client: &HttpClient, url: &str) {
    let err = client.execute(&RequestSpec::get(url)).await.unwrap_err();
    assert!(matches!(err, Error::Connect(_)), "{url}: {err:?}");
}

#[tokio::test]
async fn custom_proxy_routes_public_host_through_proxy() {
    let proxy = testkit::http_server();
    let client = HttpClient::with_proxy(&ProxySettings::custom(proxy.url(""))).unwrap();
    via_proxy(&client, PUBLIC).await;
}

#[tokio::test]
async fn custom_proxy_without_scheme_defaults_to_http() {
    let proxy = testkit::http_server();
    let client = HttpClient::with_proxy(&ProxySettings::custom(proxy.addr.to_string())).unwrap();
    via_proxy(&client, PUBLIC).await;
}

#[tokio::test]
async fn custom_proxy_sends_internal_hosts_directly() {
    let proxy = testkit::http_server();
    let client = HttpClient::with_proxy(&ProxySettings::custom(proxy.url(""))).unwrap();
    direct(&client, UNREACHABLE).await;
    direct(&client, "http://localhost:1/inspect").await;
    // Cùng client: host công khai vẫn qua proxy (quyết định theo từng request).
    via_proxy(&client, PUBLIC).await;
}

#[tokio::test]
async fn custom_proxy_without_direct_internal_proxies_everything() {
    let proxy = testkit::http_server();
    let mut settings = ProxySettings::custom(proxy.url(""));
    settings.direct_internal = false;
    let client = HttpClient::with_proxy(&settings).unwrap();
    via_proxy(&client, UNREACHABLE).await;
    via_proxy(&client, PUBLIC).await;
}

#[tokio::test]
async fn custom_proxy_bypass_list_connects_directly() {
    let proxy = testkit::http_server();
    let mut settings = ProxySettings::custom(proxy.url(""));
    settings.direct_internal = false;
    // Tắt tự nhận host nội bộ: chỉ danh sách quyết định. `*.localhost` khớp cả `localhost`.
    // (Không dùng host công khai cho nhánh đi thẳng để test không phân giải DNS ra ngoài.)
    settings.bypass = "*.localhost; 127.0.0.0/8".into();
    let client = HttpClient::with_proxy(&settings).unwrap();
    direct(&client, UNREACHABLE).await;
    direct(&client, "http://localhost:1/inspect").await;
    via_proxy(&client, "http://[::1]:1/inspect").await;
    via_proxy(&client, PUBLIC).await;
}

#[tokio::test]
async fn websocket_follows_host_decision() {
    let server = testkit::ws_server();
    let timeout = Some(Duration::from_secs(5));
    // Proxy không tồn tại: chỉ kết nối được khi đi thẳng.
    let mut settings = ProxySettings::custom("http://127.0.0.1:1");
    let client = HttpClient::with_proxy(&settings).unwrap();
    client
        .websocket(&server.url("/"), &[], timeout)
        .await
        .expect("host nội bộ phải đi thẳng");
    settings.direct_internal = false;
    let client = HttpClient::with_proxy(&settings).unwrap();
    assert!(
        client
            .websocket(&server.url("/"), &[], timeout)
            .await
            .is_err(),
        "bỏ tick thì phải đi qua proxy (không tồn tại)"
    );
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
