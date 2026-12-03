//! Task 013: export / import JSON, XML, Postman.

use rest_tool_core::exchange::{self, ExchangeError, Format};
use rest_tool_core::{Auth, BodyKind, Collection, FormField, Header, Item, RequestSpec, Variable};
use serde_json::Value;

/// Collection dùng đủ mọi trường, với ký tự khó (XML đặc biệt, CR, tab, tiếng Việt).
fn rich() -> Collection {
    let mut c = Collection::new("API <Thử> & \"nháy\"");
    c.add_environment("Dev").unwrap();
    let dev = c.environment_mut("Dev").unwrap();
    dev.set("base_url", "http://h:1");
    dev.variables.push(Variable {
        name: "tắt".into(),
        value: "a\tb".into(),
        enabled: false,
    });
    c.add_environment("Trống").unwrap();
    c.set_active_env(Some("Dev")).unwrap();

    let users = c.add_folder(None, "Người dùng").unwrap();
    c.add_folder(Some(users), "Rỗng").unwrap();
    c.add_request(
        Some(users),
        "Tạo",
        RequestSpec {
            method: "POST".into(),
            url: "{{base_url}}/u?a=1&b=<2>".into(),
            headers: vec![
                Header::new("Accept", "*/*"),
                Header::new("X-Q", "\"a\" & 'b'"),
            ],
            body: Some("{\r\n  \"tên\": \"Hà Nội\",\n\t\"x\": \"<&>\"\n}".into()),
            timeout_ms: Some(5000),
            auth: Some(Auth::Bearer {
                token: "{{token}}".into(),
            }),
            body_kind: Some(BodyKind::Json),
            form: Vec::new(),
            socketio: None,
            disabled: None,
        },
    )
    .unwrap();
    c.add_request(
        Some(users),
        "Ảnh",
        RequestSpec {
            method: "PUT".into(),
            url: "http://h/a".into(),
            body_kind: Some(BodyKind::Multipart),
            form: vec![
                FormField::text("note", "xin chào\nbạn"),
                FormField::file("avatar", "C:\\ảnh đại diện.png"),
                FormField {
                    enabled: false,
                    ..FormField::text("off", "1")
                },
            ],
            ..Default::default()
        },
    )
    .unwrap();
    c.add_request(
        None,
        "Form",
        RequestSpec {
            method: "POST".into(),
            url: "http://h/f".into(),
            body_kind: Some(BodyKind::Form),
            form: vec![FormField::text("a", "1 2"), FormField::text("b", "&")],
            ..Default::default()
        },
    )
    .unwrap();
    c.add_request(
        None,
        "Rỗng body",
        RequestSpec {
            body: Some(String::new()),
            body_kind: Some(BodyKind::Text),
            ..RequestSpec::get("http://h/e")
        },
    )
    .unwrap();
    c.add_request(None, "Ping", RequestSpec::get("http://h/p"))
        .unwrap();
    c
}

fn round_trip(c: &Collection, f: Format) -> Collection {
    let out = exchange::export(c, f).unwrap();
    let back = exchange::import(&out.text, Some(f)).unwrap();
    back.collection
}

#[test]
fn json_and_xml_round_trip_keep_everything() {
    let c = rich();
    for f in [Format::Json, Format::Xml] {
        let out = exchange::export(&c, f).unwrap();
        assert!(out.warnings.is_empty(), "{f:?}: {:?}", out.warnings);
        let back = exchange::import(&out.text, Some(f)).unwrap();
        assert!(back.warnings.is_empty(), "{f:?}: {:?}", back.warnings);
        assert_eq!(back.collection, c, "{f:?}:\n{}", out.text);
        // Tự nhận diện cũng ra đúng.
        assert_eq!(Format::detect(&out.text), f);
        assert_eq!(exchange::import(&out.text, None).unwrap().collection, c);
    }
}

#[test]
fn xml_output_is_readable_and_escaped() {
    let text = exchange::export(&rich(), Format::Xml).unwrap().text;
    assert!(text.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<collection"));
    assert!(
        text.contains("name=\"API &lt;Thử&gt; &amp; &quot;nháy&quot;\""),
        "{text}"
    );
    assert!(
        text.contains("<url>{{base_url}}/u?a=1&amp;b=&lt;2&gt;</url>"),
        "{text}"
    );
    assert!(text.contains("&#13;"), "CR phải escape: {text}");
    assert!(text.contains("<folder name=\"Rỗng\"/>"), "{text}");
    assert!(
        text.contains("<field name=\"avatar\" file=\"true\">"),
        "{text}"
    );
    assert!(text.contains("<variable name=\"tắt\" enabled=\"false\">a\tb</variable>"));
}

#[test]
fn xml_written_by_hand_with_crlf_bom_comments_and_cdata_imports() {
    let text = "\u{feff}<?xml version=\"1.0\"?>\r\n<!-- viết tay -->\r\n<collection name='Tay'>\r\n  \
        <request name='R' method='POST'>\r\n    <url>http://h</url>\r\n    \
        <body><![CDATA[<a>&</a>]]></body>\r\n  </request>\r\n</collection>\r\n";
    let back = exchange::import(text, None).unwrap().collection;
    let r = back.request(back.find_by_path(&["R"]).unwrap()).unwrap();
    assert_eq!(r.spec.method, "POST");
    assert_eq!(r.spec.body.as_deref(), Some("<a>&</a>"));
}

#[test]
fn broken_xml_reports_line() {
    let err = exchange::import(
        "<collection name='x'>\n<request name='a'>\n</collection>",
        None,
    )
    .unwrap_err();
    match err {
        ExchangeError::Xml { line, msg } => {
            assert_eq!(line, 3, "{msg}");
            assert!(msg.contains("không khớp"), "{msg}");
        }
        e => panic!("{e:?}"),
    }
    assert!(matches!(
        exchange::import("<khac/>", Some(Format::Xml)),
        Err(ExchangeError::Xml { .. })
    ));
    assert!(matches!(
        exchange::import("<collection version='9'/>", None),
        Err(ExchangeError::Collection(_))
    ));
    assert!(matches!(
        exchange::import(
            "<collection><request name='a' body-kind='la'><url>u</url></request></collection>",
            None
        ),
        Err(ExchangeError::Xml { .. })
    ));
}

#[test]
fn postman_export_is_valid_v21() {
    let out = exchange::export(&rich(), Format::Postman).unwrap();
    let v: Value = serde_json::from_str(&out.text).unwrap();
    assert_eq!(
        v["info"]["schema"],
        "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
    );
    assert_eq!(v["info"]["name"], "API <Thử> & \"nháy\"");
    let folder = &v["item"][0];
    assert_eq!(folder["name"], "Người dùng");
    let create = &folder["item"][1];
    assert_eq!(create["name"], "Tạo");
    let req = &create["request"];
    assert_eq!(req["method"], "POST");
    assert_eq!(req["url"], "{{base_url}}/u?a=1&b=<2>");
    assert_eq!(req["header"][1]["key"], "X-Q");
    assert_eq!(req["body"]["mode"], "raw");
    assert_eq!(req["body"]["options"]["raw"]["language"], "json");
    assert_eq!(req["auth"]["type"], "bearer");
    assert_eq!(req["auth"]["bearer"][0]["key"], "token");
    assert_eq!(req["auth"]["bearer"][0]["value"], "{{token}}");

    let form = &folder["item"][2]["request"]["body"];
    assert_eq!(form["mode"], "formdata");
    assert_eq!(form["formdata"][1]["type"], "file");
    assert_eq!(form["formdata"][1]["src"], "C:\\ảnh đại diện.png");
    assert_eq!(form["formdata"][2]["disabled"], true);
    assert_eq!(v["item"][1]["request"]["body"]["mode"], "urlencoded");
    assert!(v["item"][3]["request"].get("body").is_none());

    assert_eq!(v["variable"][0]["key"], "base_url");
    assert_eq!(v["variable"][1]["disabled"], true);
    // Một môi trường bị bỏ, một request có timeout: đều có cảnh báo.
    assert_eq!(out.warnings.len(), 2, "{:?}", out.warnings);
    assert_eq!(Format::detect(&out.text), Format::Postman);
}

#[test]
fn postman_round_trip_keeps_requests_and_active_variables() {
    let c = rich();
    let back = round_trip(&c, Format::Postman);
    assert_eq!(back.name, c.name);
    // Cây và request giống hệt, trừ timeout (Postman không có).
    let mut expected = c.clone();
    let id = expected.find_by_path(&["Người dùng", "Tạo"]).unwrap();
    expected.request_mut(id).unwrap().spec.timeout_ms = None;
    assert_eq!(back.items, expected.items);
    // Biến: môi trường đang dùng (Dev) thành môi trường mang tên collection.
    assert_eq!(back.environments.len(), 1);
    assert_eq!(back.environments[0].variables, c.environments[0].variables);
    assert_eq!(back.active_env.as_deref(), Some(c.name.as_str()));
}

/// File kiểu Postman xuất ra thật: url object, header tắt, auth kế thừa, v2.0 bearer, script...
const POSTMAN_SAMPLE: &str = r#"{
  "info": {
    "_postman_id": "1",
    "name": "Mẫu Postman",
    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
  },
  "auth": { "type": "bearer", "bearer": [{ "key": "token", "value": "goc", "type": "string" }] },
  "event": [{ "listen": "prerequest", "script": { "exec": ["console.log(1)"] } }],
  "item": [
    {
      "name": "Thư mục",
      "item": [
        {
          "name": "Object URL",
          "event": [{ "listen": "test", "script": { "exec": [] } }],
          "request": {
            "method": "get",
            "header": [
              { "key": "Accept", "value": "application/json" },
              { "key": "X-Off", "value": "1", "disabled": true }
            ],
            "url": {
              "protocol": "https",
              "host": ["api", "vd", "com"],
              "port": "8443",
              "path": ["v1", "users", { "value": "{{id}}" }],
              "query": [
                { "key": "q", "value": "a b" },
                { "key": "off", "value": "x", "disabled": true }
              ]
            }
          }
        },
        {
          "name": "Raw URL + v2.0 bearer",
          "request": {
            "method": "POST",
            "auth": { "type": "bearer", "bearer": { "token": "rieng" } },
            "url": { "raw": "{{base}}/x?y=1", "host": ["{{base}}"] },
            "body": { "mode": "raw", "raw": "<a/>", "options": { "raw": { "language": "xml" } } }
          }
        }
      ]
    },
    {
      "name": "Không auth",
      "request": {
        "auth": { "type": "noauth" },
        "method": "POST",
        "url": "http://h/form",
        "header": "Content-Type: application/x-www-form-urlencoded\nX-A: 1",
        "body": {
          "mode": "urlencoded",
          "urlencoded": [
            { "key": "a", "value": "1" },
            { "key": "b", "value": "2", "disabled": true }
          ]
        }
      }
    },
    {
      "name": "Upload",
      "request": {
        "auth": { "type": "basic", "basic": [] },
        "method": "POST",
        "url": "http://h/up",
        "body": {
          "mode": "formdata",
          "formdata": [
            { "key": "t", "value": "chữ", "type": "text" },
            { "key": "f", "type": "file", "src": ["/tmp/a.png"] }
          ]
        }
      }
    },
    { "name": "Chuỗi", "request": "http://h/s" },
    { "name": "GraphQL", "request": { "method": "POST", "url": "http://h/g",
      "body": { "mode": "graphql", "graphql": { "query": "{a}" } } } },
    { "name": "Lạ" }
  ],
  "variable": [
    { "key": "base", "value": "http://h" },
    { "key": "id", "value": "7", "disabled": true }
  ]
}"#;

#[test]
fn postman_import_handles_real_world_shapes() {
    assert_eq!(Format::detect(POSTMAN_SAMPLE), Format::Postman);
    let imp = exchange::import(POSTMAN_SAMPLE, None).unwrap();
    let c = &imp.collection;
    assert_eq!(c.name, "Mẫu Postman");
    let req = |path: &[&str]| {
        c.request(c.find_by_path(path).unwrap())
            .unwrap()
            .spec
            .clone()
    };

    let a = req(&["Thư mục", "Object URL"]);
    assert_eq!(a.method, "GET");
    assert_eq!(a.url, "https://api.vd.com:8443/v1/users/{{id}}?q=a b");
    assert_eq!(a.headers, vec![Header::new("Accept", "application/json")]);
    assert_eq!(
        a.auth,
        Some(Auth::Bearer {
            token: "goc".into()
        }),
        "kế thừa auth collection"
    );

    let b = req(&["Thư mục", "Raw URL + v2.0 bearer"]);
    assert_eq!(b.url, "{{base}}/x?y=1");
    assert_eq!(
        b.auth,
        Some(Auth::Bearer {
            token: "rieng".into()
        })
    );
    assert_eq!(b.body_kind, Some(BodyKind::Xml));
    assert_eq!(b.body.as_deref(), Some("<a/>"));

    let f = req(&["Không auth"]);
    assert_eq!(f.auth, None);
    assert_eq!(f.headers.len(), 2);
    assert_eq!(f.body_kind, Some(BodyKind::Form));
    assert_eq!(f.form[0], FormField::text("a", "1"));
    assert!(!f.form[1].enabled);

    let u = req(&["Upload"]);
    assert_eq!(u.auth, None);
    assert_eq!(u.body_kind, Some(BodyKind::Multipart));
    assert_eq!(
        u.form,
        vec![
            FormField::text("t", "chữ"),
            FormField::file("f", "/tmp/a.png")
        ]
    );

    let s = req(&["Chuỗi"]);
    assert_eq!(s.url, "http://h/s");
    assert_eq!(
        s.auth,
        Some(Auth::Bearer {
            token: "goc".into()
        })
    );

    assert_eq!(req(&["GraphQL"]).body, None);
    assert!(c.find_by_path(&["Lạ"]).is_none());

    let env = c.active_environment().unwrap();
    assert_eq!(env.name, "Mẫu Postman");
    assert_eq!(env.get("base"), Some("http://h"));
    assert!(!env.variables[1].enabled);

    let w = imp.warnings.join("\n");
    for needle in ["basic", "graphql", "Lạ", "2 script", "1 header"] {
        assert!(w.contains(needle), "thiếu cảnh báo '{needle}':\n{w}");
    }
}

#[test]
fn postman_rejects_garbage_and_v1() {
    assert!(matches!(
        exchange::import("{\"info\": 1, \"item\": 5", Some(Format::Postman)),
        Err(ExchangeError::Postman(_))
    ));
    assert!(matches!(
        exchange::import(r#"{"info":{}, "requests": [], "order": []}"#, None),
        Err(ExchangeError::Postman(m)) if m.contains("v1")
    ));
}

#[test]
fn format_names_parse() {
    for f in Format::IMPORT {
        assert_eq!(Format::parse(f.name()), Some(f));
        assert_eq!(Format::parse(&f.name().to_uppercase()), Some(f));
        assert_eq!(f.can_export(), Format::ALL.contains(&f));
    }
    assert_eq!(Format::parse("yaml"), None);
    assert!(!Format::Yaak.can_export());
}

#[test]
fn merge_adds_folder_with_fresh_ids_and_merges_environments() {
    let mut mine = Collection::new("Của tôi");
    mine.add_request(None, "Cũ", RequestSpec::get("http://a"))
        .unwrap();
    mine.add_environment("Dev").unwrap();
    let dev = mine.environment_mut("Dev").unwrap();
    dev.set("a", "1");
    dev.set("b", "cũ");

    let mut other = rich();
    let dev2 = other.environment_mut("Dev").unwrap();
    dev2.variables.clear();
    dev2.set("b", "mới");
    dev2.set("c", "3");

    let n_before = other.request_count();
    let folder = mine.merge(other.clone(), None).unwrap();
    // Id không trùng: lưu ra rồi đọc lại (from_json kiểm tra id trùng) vẫn được.
    let reloaded = Collection::from_json(&mine.to_json()).unwrap();
    assert_eq!(reloaded, mine);

    let Some(Item::Folder(f)) = mine.get(folder) else {
        panic!("phải là thư mục")
    };
    assert_eq!(f.name, other.name);
    assert_eq!(f.items.len(), other.items.len());
    assert_eq!(mine.request_count(), n_before + 1);
    let created = mine
        .request(
            mine.find_by_path(&[other.name.as_str(), "Người dùng", "Tạo"])
                .unwrap(),
        )
        .unwrap();
    assert_eq!(created.spec.method, "POST");

    let dev = mine.environment("Dev").unwrap();
    assert_eq!(dev.get("a"), Some("1"));
    assert_eq!(dev.get("b"), Some("mới"));
    assert_eq!(dev.get("c"), Some("3"));
    assert!(mine.environment("Trống").is_some());
    assert_eq!(mine.active_env.as_deref(), Some("Dev"));

    // Gộp vào thư mục con; parent không phải thư mục thì báo lỗi.
    let old = mine.find_by_path(&["Cũ"]).unwrap();
    assert!(mine.merge(Collection::new("x"), Some(old)).is_err());
    let sub = mine.merge(Collection::new("Con"), Some(folder)).unwrap();
    assert_eq!(mine.locate(sub).unwrap().0, Some(folder));
}

#[test]
fn file_helpers_write_and_read() {
    let dir = std::env::temp_dir().join(format!("rest_tool-exch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let c = rich();
    for f in Format::ALL {
        let path = dir.join(format!("out{}", f.extension()));
        let warnings = exchange::export_to_file(&c, f, &path).unwrap();
        assert_eq!(warnings.is_empty(), f != Format::Postman);
        let back = exchange::import_file(&path, None).unwrap();
        assert_eq!(back.collection.request_count(), c.request_count());
    }
    assert!(matches!(
        exchange::import_file(&dir.join("khong-co.xml"), None),
        Err(ExchangeError::Collection(_))
    ));
    std::fs::remove_dir_all(dir).unwrap();
}

fn with_socketio() -> Collection {
    let mut c = Collection::new("SIO");
    c.add_request(
        None,
        "Chat",
        RequestSpec {
            method: rest_tool_core::SOCKET_IO.into(),
            url: "{{base_url}}/chat".into(),
            headers: vec![Header::new("X-A", "1")],
            socketio: Some(Box::new(rest_tool_core::SocketIoSpec {
                path: "/io".into(),
                namespace: "/admin".into(),
                auth: "{\"token\": \"<bí mật>\"}".into(),
                event: "gửi tin".into(),
                args: vec![
                    rest_tool_core::SioArg::json("{\n  \"b\": 1,\n  \"a\": \"&\"\n}"),
                    rest_tool_core::SioArg::text("<chữ> & \"nháy\""),
                ],
                ack: true,
                listen: vec![
                    rest_tool_core::SioListen::new("tin mới"),
                    rest_tool_core::SioListen {
                        name: "tắt".into(),
                        enabled: false,
                    },
                ],
            })),
            ..Default::default()
        },
    )
    .unwrap();
    c.add_request(
        None,
        "Mặc định",
        RequestSpec {
            method: rest_tool_core::SOCKET_IO.into(),
            url: "http://h".into(),
            socketio: Some(Default::default()),
            ..Default::default()
        },
    )
    .unwrap();
    c
}

#[test]
fn socketio_requests_round_trip_json_and_xml() {
    let c = with_socketio();
    for f in [Format::Json, Format::Xml] {
        assert_eq!(round_trip(&c, f).items, c.items, "{f:?}");
    }
    let xml = exchange::export(&c, Format::Xml).unwrap().text;
    assert!(xml.contains("<socketio ack=\"true\">"), "{xml}");
    assert!(xml.contains("<namespace>/admin</namespace>"), "{xml}");
    assert!(xml.contains("<arg type=\"json\">"), "{xml}");
    assert!(
        xml.contains("<listen enabled=\"false\">tắt</listen>"),
        "{xml}"
    );
    assert!(xml.contains("<arg type=\"json\">"), "{xml}");
    assert!(
        xml.contains("<listen enabled=\"false\">tắt</listen>"),
        "{xml}"
    );
}

#[test]
fn postman_export_warns_about_socketio() {
    let out = exchange::export(&with_socketio(), Format::Postman).unwrap();
    assert!(
        out.warnings
            .iter()
            .any(|w| w.contains("2 request Socket.IO")),
        "{:?}",
        out.warnings
    );
}

#[test]
fn request_without_socketio_field_loads_and_is_not_written() {
    let spec: RequestSpec = serde_json::from_str(r#"{"method":"GET","url":"http://h"}"#).unwrap();
    assert_eq!(spec.socketio, None);
    let text = serde_json::to_string(&spec).unwrap();
    assert!(!text.contains("socketio"), "{text}");
    // Cấu hình rỗng chỉ ghi `{}`.
    let spec = RequestSpec {
        socketio: Some(Default::default()),
        ..spec
    };
    assert!(
        serde_json::to_string(&spec)
            .unwrap()
            .contains(r#""socketio":{}"#)
    );
}
