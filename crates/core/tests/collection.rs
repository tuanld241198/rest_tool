//! Test cho collection (task 003).

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use rest_tool_core::{Collection, CollectionError, Header, Item, RequestSpec};

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "rest_tool-col-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

fn names(items: &[Item]) -> Vec<&str> {
    items.iter().map(Item::name).collect()
}

fn folder_items(c: &Collection, id: u64) -> &[Item] {
    match c.get(id) {
        Some(Item::Folder(f)) => &f.items,
        other => panic!("{id} không phải thư mục: {other:?}"),
    }
}

/// Gốc: [Users{List, Get}, Orders{Archive{}}, Ping]
fn sample() -> (Collection, [u64; 6]) {
    let mut c = Collection::new("Mẫu");
    let users = c.add_folder(None, "Users").unwrap();
    let list = c
        .add_request(Some(users), "List", RequestSpec::get("http://h/users"))
        .unwrap();
    let get = c
        .add_request(Some(users), "Get", RequestSpec::get("http://h/users/1"))
        .unwrap();
    let orders = c.add_folder(None, "Orders").unwrap();
    let archive = c.add_folder(Some(orders), "Archive").unwrap();
    let ping = c
        .add_request(None, "Ping", RequestSpec::get("http://h/ping"))
        .unwrap();
    (c, [users, list, get, orders, archive, ping])
}

// --- 1, 2: tạo, id, đổi tên, xoá, đường dẫn ----------------------------------------

#[test]
fn create_nested_with_unique_ids() {
    let (c, ids) = sample();
    let mut sorted = ids.to_vec();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 6);
    assert_eq!(names(&c.items), ["Users", "Orders", "Ping"]);
    assert_eq!(names(folder_items(&c, ids[0])), ["List", "Get"]);
    assert_eq!(c.request_count(), 3);
}

#[test]
fn add_into_request_or_missing_parent_fails() {
    let (mut c, [_, list, ..]) = sample();
    assert_eq!(
        c.add_folder(Some(list), "x"),
        Err(CollectionError::NotAFolder(list))
    );
    assert_eq!(
        c.add_folder(Some(999), "x"),
        Err(CollectionError::NotFound(999))
    );
}

#[test]
fn rename_remove_and_path() {
    let (mut c, [users, list, get, orders, archive, _]) = sample();
    c.rename(list, "Danh sách").unwrap();
    assert_eq!(
        c.path_of(list).unwrap(),
        ["Users".to_string(), "Danh sách".into()]
    );
    assert_eq!(
        c.path_of(archive).unwrap(),
        ["Orders".to_string(), "Archive".into()]
    );
    assert_eq!(c.rename(999, "x"), Err(CollectionError::NotFound(999)));

    let removed = c.remove(users).unwrap();
    assert_eq!(removed.name(), "Users");
    assert!(c.get(list).is_none() && c.get(get).is_none());
    assert_eq!(names(&c.items), ["Orders", "Ping"]);
    assert!(c.get(orders).is_some());
}

// --- 3: di chuyển --------------------------------------------------------------------

#[test]
fn move_between_folders_and_reorder() {
    let (mut c, [users, list, get, _orders, archive, ping]) = sample();
    c.move_item(ping, Some(archive), None).unwrap();
    assert_eq!(c.locate(ping), Some((Some(archive), 0)));

    c.move_item(get, Some(users), Some(0)).unwrap();
    assert_eq!(names(folder_items(&c, users)), ["Get", "List"]);

    c.move_item(list, None, Some(0)).unwrap();
    assert_eq!(names(&c.items), ["List", "Users", "Orders"]);

    // Vị trí quá lớn thì đặt cuối.
    c.move_item(list, None, Some(99)).unwrap();
    assert_eq!(names(&c.items), ["Users", "Orders", "List"]);
}

#[test]
fn cannot_move_folder_into_itself_or_descendant() {
    let (mut c, [users, list, _, orders, archive, ping]) = sample();
    assert_eq!(
        c.move_item(orders, Some(orders), None),
        Err(CollectionError::MoveIntoItself)
    );
    assert_eq!(
        c.move_item(orders, Some(archive), None),
        Err(CollectionError::MoveIntoItself)
    );
    assert_eq!(
        c.move_item(users, Some(list), None),
        Err(CollectionError::MoveIntoItself),
        "List nằm trong Users"
    );
    assert_eq!(
        c.move_item(users, Some(ping), None),
        Err(CollectionError::NotAFolder(ping))
    );
    // Thất bại thì cây không đổi.
    assert_eq!(names(&c.items), ["Users", "Orders", "Ping"]);
}

// --- 4, 5: thứ tự và round-trip -------------------------------------------------------

#[test]
fn save_and_load_round_trip_keeps_order_and_fields() {
    let (mut c, [_, list, ..]) = sample();
    let r = c.request_mut(list).unwrap();
    r.spec.method = "POST".into();
    r.spec.headers = vec![
        Header::new("Content-Type", "application/json"),
        Header::new("X-Empty", ""),
    ];
    r.spec.body = Some("{\"tên\":\"Hà Nội\"}\n".into());
    r.spec.timeout_ms = Some(2500);

    let dir = temp_dir("roundtrip");
    let path = dir.join("api.json");
    c.save(&path).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\n  \"items\""), "JSON phải có thụt lề");
    assert!(text.contains("\"type\": \"folder\""));

    let back = Collection::load(&path).unwrap();
    assert_eq!(back, c);
    fs::remove_dir_all(dir).unwrap();
}

// --- 7: file hỏng --------------------------------------------------------------------

#[test]
fn bad_files_give_clear_errors() {
    assert!(matches!(
        Collection::from_json("{ không phải json"),
        Err(CollectionError::Parse(_))
    ));
    assert_eq!(
        Collection::from_json(r#"{"version": 2, "name": "x", "items": []}"#),
        Err(CollectionError::UnsupportedVersion(2))
    );
    assert_eq!(
        Collection::from_json(
            r#"{"version":1,"name":"x","items":[
                {"type":"folder","id":1,"name":"a","items":[
                    {"type":"request","id":1,"name":"r","url":"http://h"}]}]}"#
        ),
        Err(CollectionError::DuplicateId(1))
    );
    assert!(matches!(
        Collection::load(std::path::Path::new("khong-ton-tai.json")),
        Err(CollectionError::Io(_))
    ));
}

#[test]
fn minimal_hand_written_file_uses_defaults() {
    let c = Collection::from_json(
        r#"{"version":1,"name":"x","items":[{"type":"request","id":7,"name":"r","url":"http://h"}]}"#,
    )
    .unwrap();
    let r = c.request(7).unwrap();
    assert_eq!(r.spec, RequestSpec::get("http://h"));
}

// --- 8: tìm theo đường dẫn ------------------------------------------------------------

#[test]
fn find_by_path_and_ensure_folder_path() {
    let (mut c, [users, list, _, _, archive, ping]) = sample();
    assert_eq!(c.find_by_path(&["Users", "List"]), Some(list));
    assert_eq!(c.find_by_path(&["Orders", "Archive"]), Some(archive));
    assert_eq!(c.find_by_path(&["Ping"]), Some(ping));
    assert_eq!(c.find_by_path(&["Users", "Nope"]), None);
    assert_eq!(c.find_by_path(&["Ping", "x"]), None);
    assert_eq!(c.find_by_path::<&str>(&[]), None);

    assert_eq!(c.ensure_folder_path(&["Users"]).unwrap(), Some(users));
    let deep = c
        .ensure_folder_path(&["Users", "Admin", "Roles"])
        .unwrap()
        .unwrap();
    assert_eq!(c.path_of(deep).unwrap(), ["Users", "Admin", "Roles"]);
    assert_eq!(
        c.ensure_folder_path(&["Ping", "x"]),
        Err(CollectionError::NotAFolder(ping))
    );
}

// --- 10: hiệu năng ----------------------------------------------------------------------

#[test]
fn thousand_requests_save_and_load_fast_and_small() {
    let mut c = Collection::new("Lớn");
    for f in 0..50 {
        let folder = c.add_folder(None, format!("Folder {f}")).unwrap();
        for r in 0..20 {
            let mut spec = RequestSpec::get(format!("https://api.example.com/v1/items/{f}/{r}"));
            spec.headers.push(Header::new("Accept", "application/json"));
            c.add_request(Some(folder), format!("Request {r}"), spec)
                .unwrap();
        }
    }
    assert_eq!(c.request_count(), 1000);

    let dir = temp_dir("perf");
    let path = dir.join("big.json");
    let started = Instant::now();
    c.save(&path).unwrap();
    let back = Collection::load(&path).unwrap();
    let elapsed = started.elapsed();
    let size = fs::metadata(&path).unwrap().len();
    fs::remove_dir_all(dir).unwrap();

    assert_eq!(back.request_count(), 1000);
    assert!(elapsed.as_millis() < 1000, "lưu + đọc mất {elapsed:?}");
    assert!(size < 500 * 1024, "file {size} byte");
    println!("1000 request: {size} byte, lưu + đọc {elapsed:?}");
}
