//! Task 014: import file export của Yaak.

use rest_tool_core::exchange::{self, ExchangeError, Format};
use rest_tool_core::{Auth, BodyKind, Collection, Item, RequestSpec};

/// File Yaak tự viết (cấu trúc như `yaakSchema` 4), không chứa dữ liệu thật.
const FIXTURE: &str = r#"{
  "yaakVersion": "2026.9.1",
  "yaakSchema": 4,
  "timestamp": "2026-12-02T01:19:10",
  "resources": {
    "workspaces": [
      {"model": "workspace", "id": "wk_1", "name": "ott",
       "headers": [{"enabled": true, "name": "X-Ws", "value": "w"}],
       "authenticationType": "bearer", "authentication": {"token": "${[ wsToken ]}"},
       "settingRequestTimeout": 0}
    ],
    "environments": [
      {"model": "environment", "id": "ev_b", "workspaceId": "wk_1", "name": "Base Environment",
       "base": true, "parentModel": "workspace", "parentId": null,
       "variables": [
         {"enabled": true, "name": "host", "value": "http://base"},
         {"enabled": false, "name": "off", "value": "x"},
         {"enabled": true, "name": "", "value": "bỏ"}
       ]},
      {"model": "environment", "id": "ev_s", "workspaceId": "wk_1", "name": "hosts",
       "base": false, "parentModel": "environment", "parentId": null,
       "variables": [
         {"enabled": true, "name": "host", "value": "http://sub"},
         {"enabled": true, "name": "composite-watchlog-local", "value": "${[ host ]}/w"}
       ]},
      {"model": "environment", "id": "ev_f", "workspaceId": "wk_1", "name": "fenv",
       "base": false, "parentModel": "folder", "parentId": "fl_a", "variables": []}
    ],
    "folders": [
      {"model": "folder", "id": "fl_b", "workspaceId": "wk_1", "folderId": "fl_a", "name": "B",
       "headers": [{"enabled": true, "name": "X-B", "value": "b"}],
       "authentication": {}, "authenticationType": "none", "sortPriority": 2.0},
      {"model": "folder", "id": "fl_a", "workspaceId": "wk_1", "folderId": null, "name": "A",
       "headers": [{"enabled": false, "name": "X-Off", "value": "1"}],
       "authentication": {"token": "tok", "prefix": "Token"}, "authenticationType": "bearer",
       "sortPriority": 1.0},
      {"model": "folder", "id": "fl_z", "workspaceId": "wk_1", "folderId": null, "name": "Z",
       "authenticationType": null, "authentication": null, "headers": null, "sortPriority": -5}
    ],
    "httpRequests": [
      {"model": "http_request", "id": "rq_1", "workspaceId": "wk_1", "folderId": "fl_a",
       "name": "json", "method": "post", "sortPriority": 3.0,
       "url": "${[ host ]}/users/:id/items",
       "urlParameters": [
         {"enabled": true, "name": ":id", "value": "42"},
         {"enabled": true, "name": "page", "value": "${[ page ]}"},
         {"enabled": false, "name": "off", "value": "1"},
         {"enabled": true, "name": "", "value": ""}
       ],
       "headers": [{"enabled": true, "name": "Content-Type", "value": "application/json"}],
       "bodyType": "application/json", "body": {"text": "{\"a\": \"${[ x ]}\", \"t\": \"${[ uuid.v4() ]}\"}"},
       "authenticationType": null, "authentication": {},
       "settingRequestTimeout": {"enabled": true, "value": 1500}},
      {"model": "http_request", "id": "rq_0", "workspaceId": "wk_1", "folderId": "fl_a",
       "name": "", "method": "", "url": "http://a/q?x=1", "sortPriority": 0.5,
       "urlParameters": [{"name": "y", "value": "2"}],
       "bodyType": null, "body": {},
       "authenticationType": "bearer", "authentication": {"token": "t", "prefix": "", "disabled": true},
       "settingRequestTimeout": {"enabled": false, "value": 9}},
      {"model": "http_request", "id": "rq_2", "workspaceId": "wk_1", "folderId": "fl_b",
       "name": "form", "method": "POST", "url": "http://f", "sortPriority": 1,
       "bodyType": "application/x-www-form-urlencoded",
       "body": {"form": [{"enabled": true, "name": "a", "value": "${[ v ]}"},
                         {"enabled": false, "name": "b", "value": "2"},
                         {"enabled": true, "name": "", "value": ""}]},
       "authenticationType": null},
      {"model": "http_request", "id": "rq_3", "workspaceId": "wk_1", "folderId": "fl_b",
       "name": "multipart", "method": "POST", "url": "http://m", "sortPriority": 0,
       "headers": [{"enabled": true, "name": "Content-Type", "value": "multipart/form-data"}],
       "bodyType": "multipart/form-data",
       "body": {"form": [{"enabled": true, "id": "x", "name": "files", "file": "C:\\a b\\s.json"},
                         {"enabled": true, "name": "k", "value": "v"}]},
       "authenticationType": "bearer", "authentication": {"token": "mine", "prefix": "Bearer"}},
      {"model": "http_request", "id": "rq_4", "workspaceId": "wk_1", "folderId": null,
       "name": "gql", "method": "POST", "url": "http://g", "sortPriority": 10,
       "bodyType": "graphql", "body": {"query": "{ me { id } }", "variables": "{\"n\": 1}"}},
      {"model": "http_request", "id": "rq_5", "workspaceId": "wk_1", "folderId": "fl_missing",
       "name": "orphan", "method": "GET", "url": "http://o", "sortPriority": 11,
       "bodyType": "text/plain", "body": {"text": "hi"},
       "authenticationType": "oauth2", "authentication": {"clientId": "c", "usePkce": true}},
      {"model": "http_request", "id": "rq_6", "workspaceId": "wk_1", "folderId": null,
       "name": "xml", "method": "PUT", "url": "http://x", "sortPriority": 12,
       "bodyType": "text/xml", "body": {"text": "<a/>"}},
      {"model": "http_request", "id": "rq_7", "workspaceId": "wk_1", "folderId": null,
       "name": "bin", "method": "PUT", "url": "http://b", "sortPriority": 13,
       "bodyType": "binary", "body": {"filePath": "C:\\f.bin"}}
    ],
    "grpcRequests": [],
    "websocketRequests": [
      {"model": "websocket_request", "id": "wr_1", "workspaceId": "wk_1", "name": "ws", "url": "ws://h"}
    ]
  }
}"#;

fn names(items: &[Item]) -> Vec<&str> {
    items.iter().map(Item::name).collect()
}

fn req<'a>(c: &'a Collection, path: &[&str]) -> &'a RequestSpec {
    &c.request(c.find_by_path(path).unwrap_or_else(|| panic!("{path:?}")))
        .unwrap()
        .spec
}

fn header<'a>(s: &'a RequestSpec, name: &str) -> Option<&'a str> {
    s.headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

#[test]
fn detects_yaak() {
    assert_eq!(Format::detect(FIXTURE), Format::Yaak);
    assert_eq!(Format::detect(r#"{"resources": {}}"#), Format::Yaak);
    assert_eq!(Format::parse("yaak"), Some(Format::Yaak));
}

#[test]
fn imports_tree_order_and_inheritance() {
    let out = exchange::import(FIXTURE, None).unwrap();
    let c = &out.collection;
    assert_eq!(c.name, "ott");
    // Gốc theo sortPriority; request có folder cha không tồn tại về gốc.
    assert_eq!(names(&c.items), ["Z", "A", "gql", "orphan", "xml", "bin"]);
    let Some(Item::Folder(a)) = c.get(c.find_by_path(&["A"]).unwrap()) else {
        panic!()
    };
    // Request không tên lấy url làm tên.
    assert_eq!(names(&a.items), ["http://a/q?x=1", "B", "json"]);
    assert_eq!(c.request_count(), 8);

    // Path param, query (bỏ param tắt/rỗng), biến, method viết hoa, timeout.
    let j = req(c, &["A", "json"]);
    assert_eq!(j.method, "POST");
    assert_eq!(j.url, "{{host}}/users/42/items?page={{page}}");
    assert_eq!(j.body_kind, Some(BodyKind::Json));
    assert_eq!(
        j.body.as_deref(),
        Some(r#"{"a": "{{x}}", "t": "${[ uuid.v4() ]}"}"#)
    );
    assert_eq!(j.timeout_ms, Some(1500));
    // Header kế thừa: workspace + A (header tắt bị bỏ) + của request.
    assert_eq!(header(j, "X-Ws"), Some("w"));
    assert_eq!(header(j, "X-Off"), None);
    assert_eq!(header(j, "Content-Type"), Some("application/json"));
    // Auth kế thừa từ A: prefix khác Bearer → header Authorization.
    assert_eq!(j.auth, None);
    assert_eq!(header(j, "Authorization"), Some("Token tok"));

    // Không tên, method rỗng, url đã có '?', auth tắt, timeout tắt.
    let n = req(c, &["A", "http://a/q?x=1"]);
    assert_eq!(n.method, "GET");
    assert_eq!(n.url, "http://a/q?x=1&y=2");
    assert_eq!(n.auth, None);
    assert_eq!(header(n, "Authorization"), None);
    assert_eq!(n.timeout_ms, None);
    assert_eq!(n.body_kind, None);

    // B: auth none chặn kế thừa; header cộng dồn.
    let f = req(c, &["A", "B", "form"]);
    assert_eq!(f.body_kind, Some(BodyKind::Form));
    assert_eq!(f.form.len(), 2);
    assert_eq!(
        (f.form[0].name.as_str(), f.form[0].value.as_str()),
        ("a", "{{v}}")
    );
    assert!(!f.form[1].enabled);
    assert_eq!(header(f, "X-B"), Some("b"));
    assert_eq!(header(f, "X-Ws"), Some("w"));
    assert_eq!(header(f, "Authorization"), None);
    assert_eq!(f.auth, None);

    // Multipart: file, bỏ Content-Type thiếu boundary, bearer của chính request.
    let m = req(c, &["A", "B", "multipart"]);
    assert_eq!(m.body_kind, Some(BodyKind::Multipart));
    assert!(m.form[0].file);
    assert_eq!(m.form[0].value, "C:\\a b\\s.json");
    assert!(!m.form[1].file);
    assert_eq!(header(m, "Content-Type"), None);
    assert_eq!(
        m.auth,
        Some(Auth::Bearer {
            token: "mine".into()
        })
    );

    // Gốc: bearer của workspace (biến đã đổi).
    let g = req(c, &["gql"]);
    assert_eq!(
        g.auth,
        Some(Auth::Bearer {
            token: "{{wsToken}}".into()
        })
    );
    assert_eq!(g.body_kind, Some(BodyKind::Json));
    let doc: serde_json::Value = serde_json::from_str(g.body.as_deref().unwrap()).unwrap();
    assert_eq!(doc["query"], "{ me { id } }");
    assert_eq!(doc["variables"]["n"], 1);

    let o = req(c, &["orphan"]);
    assert_eq!(o.body_kind, Some(BodyKind::Text));
    assert_eq!(o.body.as_deref(), Some("hi"));
    assert_eq!(o.auth, None);
    assert_eq!(req(c, &["xml"]).body_kind, Some(BodyKind::Xml));
    assert_eq!(req(c, &["bin"]).body, None);
}

#[test]
fn imports_environments_merged_with_base() {
    let c = exchange::import(FIXTURE, Some(Format::Yaak))
        .unwrap()
        .collection;
    let envs: Vec<&str> = c.environments.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(envs, ["Base Environment", "hosts"]);
    assert_eq!(c.active_env.as_deref(), Some("Base Environment"));
    let base = c.environment("Base Environment").unwrap();
    assert_eq!(base.get("host"), Some("http://base"));
    assert_eq!(base.get("off"), None, "biến tắt giữ nhưng không dùng");
    assert_eq!(base.variables.len(), 2, "biến không tên bị bỏ");
    let sub = c.environment("hosts").unwrap();
    assert_eq!(
        sub.get("host"),
        Some("http://sub"),
        "môi trường con ghi đè base"
    );
    assert_eq!(sub.get("composite-watchlog-local"), Some("{{host}}/w"));
    assert_eq!(sub.variables.len(), 3);
    // Lưu ra rồi đọc lại được (id không trùng, môi trường không trùng tên).
    assert_eq!(Collection::from_json(&c.to_json()).unwrap(), c);
}

#[test]
fn warns_about_skipped_things() {
    let w = exchange::import(FIXTURE, None).unwrap().warnings;
    let has = |s: &str| w.iter().any(|x| x.contains(s));
    assert!(has("1 websocket/grpc"), "{w:?}");
    assert!(has("oauth2"), "{w:?}");
    assert!(has("binary"), "{w:?}");
    assert!(has("1 môi trường gắn với folder"), "{w:?}");
    assert!(has("1 template"), "{w:?}");
    assert!(has("1 header Content-Type multipart"), "{w:?}");
    // tắt: header X-Off, param off (form field tắt được giữ với enabled=false).
    assert!(has("2 header/param đang tắt"), "{w:?}");
}

#[test]
fn multiple_workspaces_and_duplicate_env_names() {
    let text = r#"{"yaakSchema": 4, "resources": {
      "workspaces": [{"id": "w1", "name": "One"}, {"id": "w2", "name": "Two"}],
      "environments": [
        {"workspaceId": "w1", "name": "Base", "base": true, "variables": [{"name": "a", "value": "1"}]},
        {"workspaceId": "w2", "name": "Base", "base": true, "variables": []},
        {"workspaceId": "w2", "name": "dev", "parentModel": "environment", "variables": []},
        {"workspaceId": "w2", "name": "dev", "parentModel": "environment", "variables": []}
      ],
      "folders": [{"id": "f", "workspaceId": "w2", "name": "F"}],
      "httpRequests": [
        {"workspaceId": "w1", "name": "r1", "url": "http://1"},
        {"workspaceId": "w2", "folderId": "f", "name": "r2", "url": "http://2"},
        {"workspaceId": "w9", "name": "lạc", "url": "http://9"}
      ]}}"#;
    let out = exchange::import(text, None).unwrap();
    let c = &out.collection;
    assert_eq!(c.name, "Yaak");
    assert_eq!(names(&c.items), ["One", "Two"]);
    req(c, &["One", "r1"]);
    req(c, &["Two", "F", "r2"]);
    let envs: Vec<&str> = c.environments.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(envs, ["One/Base", "Two/Base", "Two/dev", "Two/dev (2)"]);
    assert!(
        out.warnings.iter().any(|w| w.contains("1 mục không nối")),
        "{:?}",
        out.warnings
    );
}

#[test]
fn rejects_non_yaak_and_export() {
    assert!(matches!(
        exchange::import(r#"{"yaakSchema": 4}"#, None),
        Err(ExchangeError::Yaak(m)) if m.contains("resources")
    ));
    assert!(matches!(
        exchange::import("[1]", Some(Format::Yaak)),
        Err(ExchangeError::Yaak(_))
    ));
    assert!(matches!(
        exchange::export(&Collection::new("x"), Format::Yaak),
        Err(ExchangeError::ExportUnsupported("yaak"))
    ));
    // Collection rỗng (không workspace) vẫn nhập được.
    let empty = exchange::import(r#"{"resources": {}}"#, None).unwrap();
    assert_eq!(empty.collection.request_count(), 0);
}
