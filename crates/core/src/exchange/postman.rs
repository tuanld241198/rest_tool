//! Postman Collection v2.1 (đọc được cả v2.0).
//!
//! Ánh xạ:
//! - folder ↔ `item` có `item`; request ↔ `item` có `request`.
//! - `variable` của collection ↔ một môi trường (export: môi trường đang dùng, không có thì môi
//!   trường đầu tiên; import: môi trường cùng tên collection, được chọn làm môi trường đang dùng).
//! - Body raw (`options.raw.language` json/xml/text), urlencoded ↔ form, formdata ↔ multipart.
//! - Auth bearer; auth của folder/collection được kế thừa xuống request như Postman.
//! - Không có tương đương (bỏ và cảnh báo): script (`event`), auth kiểu khác, body file/graphql,
//!   header đang tắt, timeout của request (khi export).
//!
//! Ghi bằng struct `Serialize` mượn `&str` từ collection (không chép body); đọc bằng
//! `serde_json::Value` vì file Postman có nhiều dạng (url chuỗi/object, header chuỗi/mảng...).

use serde::Serialize;
use serde_json::Value;

use crate::collection::{Collection, Folder, Item, SavedRequest};
use crate::env::{Environment, Variable};
use crate::model::{Auth, BodyKind, FormField, Header, RequestSpec};
use crate::prepare::effective_kind;

use super::{ExchangeError, Exported, Imported};

const SCHEMA: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";

// --- Ghi ------------------------------------------------------------------------------

#[derive(Serialize)]
struct PmCollection<'a> {
    info: PmInfo<'a>,
    item: Vec<PmItem<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    variable: Vec<PmKv<'a>>,
}

#[derive(Serialize)]
struct PmInfo<'a> {
    name: &'a str,
    schema: &'static str,
}

#[derive(Serialize)]
#[serde(untagged)]
enum PmItem<'a> {
    Folder {
        name: &'a str,
        item: Vec<PmItem<'a>>,
    },
    Request {
        name: &'a str,
        request: PmRequest<'a>,
    },
}

#[derive(Serialize)]
struct PmRequest<'a> {
    method: &'a str,
    header: Vec<PmKv<'a>>,
    url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<PmBody<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auth: Option<PmAuth<'a>>,
}

#[derive(Serialize)]
struct PmKv<'a> {
    key: &'a str,
    value: &'a str,
    #[serde(skip_serializing_if = "is_false")]
    disabled: bool,
}

#[derive(Serialize)]
struct PmFormField<'a> {
    key: &'a str,
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    src: Option<&'a str>,
    #[serde(skip_serializing_if = "is_false")]
    disabled: bool,
}

#[derive(Serialize)]
struct PmBody<'a> {
    mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    raw: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<PmOptions>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    urlencoded: Vec<PmKv<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    formdata: Vec<PmFormField<'a>>,
}

#[derive(Serialize)]
struct PmOptions {
    raw: PmRawOptions,
}

#[derive(Serialize)]
struct PmRawOptions {
    language: &'static str,
}

#[derive(Serialize)]
struct PmAuth<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    bearer: [PmAuthKv<'a>; 1],
}

#[derive(Serialize)]
struct PmAuthKv<'a> {
    key: &'static str,
    value: &'a str,
    #[serde(rename = "type")]
    kind: &'static str,
}

fn is_false(b: &bool) -> bool {
    !*b
}

pub fn write(col: &Collection) -> Exported {
    let mut warnings = Vec::new();
    let env = col
        .active_environment()
        .or_else(|| col.environments.first());
    if let Some(e) = env
        && col.environments.len() > 1
    {
        warnings.push(format!(
            "Postman chỉ lưu một bộ biến trong collection: đã xuất môi trường '{}', bỏ {} môi trường khác",
            e.name,
            col.environments.len() - 1
        ));
    }
    let variable = env
        .map(|e| {
            e.variables
                .iter()
                .map(|v| PmKv {
                    key: &v.name,
                    value: &v.value,
                    disabled: !v.enabled,
                })
                .collect()
        })
        .unwrap_or_default();
    let mut timeouts = 0;
    let doc = PmCollection {
        info: PmInfo {
            name: &col.name,
            schema: SCHEMA,
        },
        item: items(&col.items, &mut timeouts),
        variable,
    };
    if timeouts > 0 {
        warnings.push(format!(
            "Postman không có timeout cho từng request: bỏ timeout của {timeouts} request"
        ));
    }
    let sio = count_socketio(&col.items);
    if sio > 0 {
        warnings.push(format!(
            "file collection Postman không chứa được Socket.IO: {sio} request Socket.IO xuất với method SOCKET.IO, mất cấu hình namespace/event"
        ));
    }
    Exported {
        text: serde_json::to_string_pretty(&doc).expect("Postman collection luôn serialize được"),
        warnings,
    }
}

fn count_socketio(list: &[Item]) -> usize {
    list.iter()
        .map(|i| match i {
            Item::Folder(f) => count_socketio(&f.items),
            Item::Request(r) => usize::from(r.spec.is_socketio()),
        })
        .sum()
}

fn items<'a>(list: &'a [Item], timeouts: &mut usize) -> Vec<PmItem<'a>> {
    list.iter()
        .map(|i| match i {
            Item::Folder(f) => PmItem::Folder {
                name: &f.name,
                item: items(&f.items, timeouts),
            },
            Item::Request(r) => {
                *timeouts += usize::from(r.spec.timeout_ms.is_some());
                PmItem::Request {
                    name: &r.name,
                    request: request(&r.spec),
                }
            }
        })
        .collect()
}

fn request(s: &RequestSpec) -> PmRequest<'_> {
    let raw = |language: Option<&'static str>| PmBody {
        mode: "raw",
        raw: Some(s.body.as_deref().unwrap_or("")),
        options: language.map(|language| PmOptions {
            raw: PmRawOptions { language },
        }),
        urlencoded: Vec::new(),
        formdata: Vec::new(),
    };
    let body = match effective_kind(s) {
        BodyKind::None => None,
        BodyKind::Text => Some(raw(Some("text"))),
        BodyKind::Json => Some(raw(Some("json"))),
        BodyKind::Xml => Some(raw(Some("xml"))),
        BodyKind::Form => Some(PmBody {
            mode: "urlencoded",
            raw: None,
            options: None,
            urlencoded: s
                .form
                .iter()
                .map(|f| PmKv {
                    key: &f.name,
                    value: &f.value,
                    disabled: !f.enabled,
                })
                .collect(),
            formdata: Vec::new(),
        }),
        BodyKind::Multipart => Some(PmBody {
            mode: "formdata",
            raw: None,
            options: None,
            urlencoded: Vec::new(),
            formdata: s
                .form
                .iter()
                .map(|f| PmFormField {
                    key: &f.name,
                    kind: if f.file { "file" } else { "text" },
                    value: (!f.file).then_some(f.value.as_str()),
                    src: f.file.then_some(f.value.as_str()),
                    disabled: !f.enabled,
                })
                .collect(),
        }),
    };
    PmRequest {
        method: &s.method,
        header: s
            .headers
            .iter()
            .map(|h| PmKv {
                key: &h.name,
                value: &h.value,
                disabled: false,
            })
            .collect(),
        url: &s.url,
        body,
        auth: s.auth.as_ref().map(|Auth::Bearer { token }| PmAuth {
            kind: "bearer",
            bearer: [PmAuthKv {
                key: "token",
                value: token,
                kind: "string",
            }],
        }),
    }
}

// --- Đọc ------------------------------------------------------------------------------

fn bad(msg: impl Into<String>) -> ExchangeError {
    ExchangeError::Postman(msg.into())
}

fn take_str(v: &mut Value, key: &str) -> Option<String> {
    match v.get_mut(key)?.take() {
        Value::String(s) => Some(s),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn is_disabled(v: &Value) -> bool {
    v.get("disabled").and_then(Value::as_bool).unwrap_or(false)
}

fn take_array(v: &mut Value, key: &str) -> Vec<Value> {
    match v.get_mut(key).map(Value::take) {
        Some(Value::Array(a)) => a,
        _ => Vec::new(),
    }
}

struct Reader {
    next: u64,
    warnings: Vec<String>,
    scripts: usize,
    disabled_headers: usize,
}

/// Auth kế thừa từ cha: `None` = cha không đặt (request dùng auth của cha nữa, tức không có).
type Inherited = Option<Auth>;

pub fn read(text: &str) -> Result<Imported, ExchangeError> {
    let mut root: Value = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
    if !root.is_object() {
        return Err(bad("gốc phải là object"));
    }
    if root.get("requests").is_some() && root.get("item").is_none() {
        return Err(bad(
            "định dạng Postman v1 không được hỗ trợ, hãy xuất lại bằng v2.1",
        ));
    }
    let mut info = root.get_mut("info").map(Value::take).unwrap_or_default();
    let name = take_str(&mut info, "name").unwrap_or_else(|| "Postman".into());

    let mut r = Reader {
        next: 1,
        warnings: Vec::new(),
        scripts: 0,
        disabled_headers: 0,
    };
    r.count_scripts(&root);
    let auth = r.auth(&mut root, &None, &name);
    let items = r.items(take_array(&mut root, "item"), &auth)?;

    let mut col = Collection::new(name);
    col.items = items;
    let vars: Vec<Variable> = take_array(&mut root, "variable")
        .into_iter()
        .filter_map(|mut v| {
            let enabled = !is_disabled(&v);
            let key = take_str(&mut v, "key")?;
            Some(Variable {
                name: key,
                value: take_str(&mut v, "value").unwrap_or_default(),
                enabled,
            })
        })
        .collect();
    if !vars.is_empty() {
        let mut env = Environment::new(col.name.clone());
        env.variables = vars;
        col.active_env = Some(env.name.clone());
        col.environments.push(env);
    }

    if r.scripts > 0 {
        r.warnings.push(format!(
            "bỏ qua {} script (pre-request/test) — rest_tool không chạy script",
            r.scripts
        ));
    }
    if r.disabled_headers > 0 {
        r.warnings
            .push(format!("bỏ qua {} header đang tắt", r.disabled_headers));
    }
    col.validate()?;
    Ok(Imported {
        collection: col,
        warnings: r.warnings,
    })
}

impl Reader {
    fn count_scripts(&mut self, v: &Value) {
        if let Some(Value::Array(events)) = v.get("event") {
            self.scripts += events.len();
        }
    }

    /// Auth đặt ở `v` (folder/collection/request); không đặt thì dùng `inherited`.
    fn auth(&mut self, v: &mut Value, inherited: &Inherited, where_: &str) -> Inherited {
        let Some(mut a) = v.get_mut("auth").map(Value::take).filter(|a| !a.is_null()) else {
            return inherited.clone();
        };
        let kind = take_str(&mut a, "type").unwrap_or_default();
        match kind.as_str() {
            "noauth" => None,
            "bearer" => {
                // v2.1: [{"key":"token","value":"..."}]; v2.0: {"token":"..."}.
                let token = match a.get_mut("bearer").map(Value::take) {
                    Some(Value::Array(list)) => list
                        .into_iter()
                        .find(|kv| kv.get("key").and_then(Value::as_str) == Some("token"))
                        .and_then(|mut kv| take_str(&mut kv, "value")),
                    Some(mut obj @ Value::Object(_)) => take_str(&mut obj, "token"),
                    _ => None,
                };
                Some(Auth::Bearer {
                    token: token.unwrap_or_default(),
                })
            }
            other => {
                self.warnings.push(format!(
                    "'{where_}': bỏ qua auth kiểu '{other}' (chưa hỗ trợ)"
                ));
                None
            }
        }
    }

    fn items(&mut self, list: Vec<Value>, auth: &Inherited) -> Result<Vec<Item>, ExchangeError> {
        let mut out = Vec::with_capacity(list.len());
        for mut v in list {
            self.count_scripts(&v);
            let id = self.next;
            self.next += 1;
            let name = take_str(&mut v, "name").unwrap_or_default();
            if v.get("item").is_some_and(Value::is_array) {
                let auth = self.auth(&mut v, auth, &name);
                let items = self.items(take_array(&mut v, "item"), &auth)?;
                out.push(Item::Folder(Folder { id, name, items }));
            } else if let Some(req) = v.get_mut("request").map(Value::take) {
                let spec = self.request(req, auth, &name)?;
                out.push(Item::Request(SavedRequest { id, name, spec }));
            } else {
                self.warnings
                    .push(format!("bỏ qua '{name}': không phải thư mục hay request"));
            }
        }
        Ok(out)
    }

    fn request(
        &mut self,
        req: Value,
        inherited: &Inherited,
        name: &str,
    ) -> Result<RequestSpec, ExchangeError> {
        let mut req = match req {
            // v2: request có thể chỉ là chuỗi URL.
            Value::String(url) => {
                return Ok(RequestSpec {
                    auth: inherited.clone(),
                    ..RequestSpec::get(url)
                });
            }
            v @ Value::Object(_) => v,
            _ => return Err(bad(format!("'{name}': request phải là object hoặc chuỗi"))),
        };
        let mut spec = RequestSpec {
            method: take_str(&mut req, "method")
                .map(|m| m.to_ascii_uppercase())
                .unwrap_or_else(|| "GET".into()),
            url: req
                .get_mut("url")
                .map(Value::take)
                .map(url)
                .unwrap_or_default(),
            ..RequestSpec::default()
        };
        match req.get_mut("header").map(Value::take) {
            Some(Value::Array(list)) => {
                for mut h in list {
                    if is_disabled(&h) {
                        self.disabled_headers += 1;
                        continue;
                    }
                    if let Some(k) = take_str(&mut h, "key") {
                        spec.headers.push(Header::new(
                            k,
                            take_str(&mut h, "value").unwrap_or_default(),
                        ));
                    }
                }
            }
            // v2.0 cho phép header là chuỗi "K: V\nK2: V2".
            Some(Value::String(s)) => spec.headers.extend(s.lines().filter_map(Header::parse)),
            _ => {}
        }
        spec.auth = self.auth(&mut req, inherited, name);
        if let Some(body) = req
            .get_mut("body")
            .map(Value::take)
            .filter(|b| !b.is_null())
        {
            self.body(body, &mut spec, name);
        }
        Ok(spec)
    }

    fn body(&mut self, mut b: Value, spec: &mut RequestSpec, name: &str) {
        if is_disabled(&b) {
            return;
        }
        let fields = |list: Vec<Value>, multipart: bool| -> Vec<FormField> {
            list.into_iter()
                .filter_map(|mut f| {
                    let enabled = !is_disabled(&f);
                    let file = multipart && f.get("type").and_then(Value::as_str) == Some("file");
                    let key = take_str(&mut f, "key")?;
                    let value = if file {
                        match f.get_mut("src").map(Value::take) {
                            Some(Value::String(s)) => s,
                            Some(Value::Array(a)) => a
                                .into_iter()
                                .find_map(|s| s.as_str().map(str::to_string))
                                .unwrap_or_default(),
                            _ => String::new(),
                        }
                    } else {
                        take_str(&mut f, "value").unwrap_or_default()
                    };
                    Some(FormField {
                        name: key,
                        value,
                        file,
                        enabled,
                    })
                })
                .collect()
        };
        let mode = take_str(&mut b, "mode").unwrap_or_default();
        match mode.as_str() {
            "raw" => {
                let language = b
                    .pointer("/options/raw/language")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                spec.body_kind = match language {
                    "json" => Some(BodyKind::Json),
                    "xml" => Some(BodyKind::Xml),
                    "" => None,
                    _ => Some(BodyKind::Text),
                };
                spec.body = take_str(&mut b, "raw");
            }
            "urlencoded" => {
                spec.body_kind = Some(BodyKind::Form);
                spec.form = fields(take_array(&mut b, "urlencoded"), false);
            }
            "formdata" => {
                spec.body_kind = Some(BodyKind::Multipart);
                spec.form = fields(take_array(&mut b, "formdata"), true);
            }
            "" | "none" => {}
            other => self.warnings.push(format!(
                "'{name}': bỏ qua body kiểu '{other}' (chưa hỗ trợ)"
            )),
        }
    }
}

/// URL Postman: chuỗi, hoặc object có `raw`, hoặc object chỉ có các phần (protocol/host/path/query).
fn url(v: Value) -> String {
    let mut o = match v {
        Value::String(s) => return s,
        o @ Value::Object(_) => o,
        _ => return String::new(),
    };
    if let Some(raw) = take_str(&mut o, "raw") {
        return raw;
    }
    let join = |v: Option<&Value>, sep: &str| -> String {
        match v {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(parts)) => parts
                .iter()
                .filter_map(|p| match p {
                    Value::String(s) => Some(s.as_str()),
                    p => p.get("value").and_then(Value::as_str),
                })
                .collect::<Vec<_>>()
                .join(sep),
            _ => String::new(),
        }
    };
    let mut out = String::new();
    if let Some(p) = o.get("protocol").and_then(Value::as_str) {
        out.push_str(p);
        out.push_str("://");
    }
    out.push_str(&join(o.get("host"), "."));
    if let Some(port) = o.get("port").and_then(Value::as_str) {
        out.push(':');
        out.push_str(port);
    }
    let path = join(o.get("path"), "/");
    if !path.is_empty() {
        out.push('/');
        out.push_str(&path);
    }
    if let Some(Value::Array(q)) = o.get("query") {
        let parts: Vec<String> = q
            .iter()
            .filter(|kv| !is_disabled(kv))
            .filter_map(|kv| {
                let k = kv.get("key").and_then(Value::as_str)?;
                Some(match kv.get("value").and_then(Value::as_str) {
                    Some(v) => format!("{k}={v}"),
                    None => k.to_string(),
                })
            })
            .collect();
        if !parts.is_empty() {
            out.push('?');
            out.push_str(&parts.join("&"));
        }
    }
    out
}
