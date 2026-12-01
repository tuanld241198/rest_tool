//! Test cho biến môi trường trong collection (task 007).

use rest_tool_core::{Auth, Collection, CollectionError, RequestSpec, Variable, to_curl};

fn with_envs() -> Collection {
    let mut c = Collection::new("API");
    c.add_environment("Dev").unwrap();
    c.add_environment("Prod").unwrap();
    let dev = c.environment_mut("Dev").unwrap();
    dev.set("base_url", "http://127.0.0.1:3000");
    dev.set("token", "dev-token");
    c.environment_mut("Prod")
        .unwrap()
        .set("base_url", "https://api.example.com");
    c
}

#[test]
fn old_collection_file_without_environments_still_loads_and_saves_unchanged() {
    let old = r#"{
  "version": 1,
  "name": "Cũ",
  "items": []
}"#;
    let c = Collection::from_json(old).unwrap();
    assert!(c.environments.is_empty());
    assert_eq!(c.active_env, None);
    assert_eq!(c.to_json(), old, "không thêm trường môi trường khi rỗng");
}

#[test]
fn environments_and_active_env_round_trip_through_json() {
    let mut c = with_envs();
    c.set_active_env(Some("Dev")).unwrap();
    c.environment_mut("Dev").unwrap().variables.push(Variable {
        enabled: false,
        ..Variable::new("tắt", "x")
    });
    let json = c.to_json();
    assert!(json.contains(r#""active_env": "Dev""#), "{json}");
    assert_eq!(Collection::from_json(&json).unwrap(), c);
}

#[test]
fn add_remove_and_select_environment() {
    let mut c = with_envs();
    assert_eq!(
        c.add_environment("Dev"),
        Err(CollectionError::EnvExists("Dev".into()))
    );
    assert_eq!(c.add_environment("  "), Err(CollectionError::EnvNameEmpty));
    assert_eq!(
        c.set_active_env(Some("Không có")),
        Err(CollectionError::EnvNotFound("Không có".into()))
    );
    c.set_active_env(Some("Prod")).unwrap();
    assert_eq!(c.active_environment().unwrap().name, "Prod");
    c.remove_environment("Prod").unwrap();
    assert_eq!(c.active_env, None, "xoá môi trường đang dùng thì bỏ chọn");
    assert!(c.variables().is_empty());
    c.set_active_env(None).unwrap();
}

#[test]
fn duplicate_environment_names_in_file_are_rejected() {
    let text = r#"{"version":1,"name":"x","environments":[{"name":"A"},{"name":"A"}],"items":[]}"#;
    assert!(matches!(
        Collection::from_json(text),
        Err(CollectionError::Parse(m)) if m.contains("'A'")
    ));
}

#[test]
fn resolve_uses_active_environment_and_switching_changes_result() {
    let mut c = with_envs();
    let spec = RequestSpec {
        url: "{{base_url}}/users".into(),
        auth: Some(Auth::Bearer {
            token: "{{token}}".into(),
        }),
        ..Default::default()
    };

    let (none, missing) = c.resolve(spec.clone());
    assert_eq!(none.url, "{{base_url}}/users", "chưa chọn môi trường");
    assert_eq!(missing, ["base_url", "token"]);

    c.set_active_env(Some("Dev")).unwrap();
    let (dev, missing) = c.resolve(spec.clone());
    assert_eq!(dev.url, "http://127.0.0.1:3000/users");
    assert!(missing.is_empty());
    assert!(to_curl(&dev).contains("Authorization: Bearer dev-token"));

    c.set_active_env(Some("Prod")).unwrap();
    let (prod, missing) = c.resolve(spec);
    assert_eq!(prod.url, "https://api.example.com/users");
    assert_eq!(missing, ["token"]);
}
