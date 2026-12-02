//! Import file export của Yaak (`yaak.<workspace>.json`, `yaakSchema` 4). Chỉ đọc, không ghi.
//!
//! Ánh xạ:
//! - workspace → collection (nhiều workspace: mỗi workspace một thư mục ở gốc).
//! - folder lồng nhau theo `folderId`; anh em xếp theo `sortPriority` (folder và request trộn lẫn).
//! - header và auth của workspace/folder kế thừa xuống request (`authenticationType` null = kế thừa).
//! - `urlParameters`: tên `:x` thay vào path, còn lại nối thành query.
//! - `${[ tên ]}` → `{{tên}}`; template phức tạp (hàm, `secure(...)`) giữ nguyên, có cảnh báo.
//! - môi trường base → một môi trường (đang dùng); môi trường con → môi trường gộp biến base.
//! - Bỏ và cảnh báo: websocket/grpc request, auth kiểu khác, body binary, môi trường của folder,
//!   header/biến/param đang tắt.
//!
//! RAM: đọc bằng struct serde có kiểu (trường không cần bị bỏ qua, không dựng `Value`), chuỗi được
//! chuyển *bằng move* sang `Collection`.

use std::collections::{HashMap, HashSet};

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer};

use crate::collection::{Collection, Folder, Item, ItemId, SavedRequest};
use crate::env::{Environment, Variable};
use crate::model::{Auth, BodyKind, FormField, Header, RequestSpec};

use super::{ExchangeError, Imported};

// --- Cấu trúc file Yaak (chỉ các trường cần) ------------------------------------------

/// `null` trong file được coi như giá trị mặc định (Yaak hay ghi `null` thay vì bỏ trường).
fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct Root {
    resources: Option<Resources>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Resources {
    #[serde(deserialize_with = "nullable")]
    workspaces: Vec<YWorkspace>,
    #[serde(deserialize_with = "nullable")]
    environments: Vec<YEnv>,
    #[serde(deserialize_with = "nullable")]
    folders: Vec<YFolder>,
    #[serde(deserialize_with = "nullable")]
    http_requests: Vec<YRequest>,
    #[serde(deserialize_with = "nullable")]
    websocket_requests: Vec<IgnoredAny>,
    #[serde(deserialize_with = "nullable")]
    grpc_requests: Vec<IgnoredAny>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct YWorkspace {
    #[serde(deserialize_with = "nullable")]
    id: String,
    #[serde(deserialize_with = "nullable")]
    name: String,
    #[serde(deserialize_with = "nullable")]
    headers: Vec<YKv>,
    authentication_type: Option<String>,
    #[serde(deserialize_with = "nullable")]
    authentication: YAuth,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct YFolder {
    #[serde(deserialize_with = "nullable")]
    id: String,
    #[serde(deserialize_with = "nullable")]
    workspace_id: String,
    folder_id: Option<String>,
    #[serde(deserialize_with = "nullable")]
    name: String,
    #[serde(deserialize_with = "nullable")]
    headers: Vec<YKv>,
    authentication_type: Option<String>,
    #[serde(deserialize_with = "nullable")]
    authentication: YAuth,
    #[serde(deserialize_with = "nullable")]
    sort_priority: f64,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct YRequest {
    #[serde(deserialize_with = "nullable")]
    workspace_id: String,
    folder_id: Option<String>,
    #[serde(deserialize_with = "nullable")]
    name: String,
    #[serde(deserialize_with = "nullable")]
    method: String,
    #[serde(deserialize_with = "nullable")]
    url: String,
    #[serde(deserialize_with = "nullable")]
    url_parameters: Vec<YKv>,
    #[serde(deserialize_with = "nullable")]
    headers: Vec<YKv>,
    body_type: Option<String>,
    #[serde(deserialize_with = "nullable")]
    body: YBody,
    authentication_type: Option<String>,
    #[serde(deserialize_with = "nullable")]
    authentication: YAuth,
    #[serde(deserialize_with = "nullable")]
    sort_priority: f64,
    setting_request_timeout: Option<YTimeout>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct YKv {
    #[serde(default = "yes", deserialize_with = "enabled")]
    enabled: bool,
    #[serde(deserialize_with = "nullable")]
    name: String,
    #[serde(deserialize_with = "nullable")]
    value: String,
}

/// `enabled` thiếu hoặc `null` = bật.
fn enabled<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(d)?.unwrap_or(true))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct YAuth {
    token: Option<String>,
    prefix: Option<String>,
    #[serde(deserialize_with = "nullable")]
    disabled: bool,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct YBody {
    text: Option<String>,
    #[serde(deserialize_with = "nullable")]
    form: Vec<YFormField>,
    query: Option<String>,
    variables: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct YFormField {
    #[serde(default = "yes", deserialize_with = "enabled")]
    enabled: bool,
    #[serde(deserialize_with = "nullable")]
    name: String,
    #[serde(deserialize_with = "nullable")]
    value: String,
    file: Option<String>,
}

/// Request: `{"enabled": bool, "value": ms}`; schema cũ có thể là số.
#[derive(Deserialize)]
#[serde(untagged)]
enum YTimeout {
    Plain(u64),
    Toggle {
        #[serde(default)]
        enabled: bool,
        #[serde(default)]
        value: u64,
    },
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct YEnv {
    #[serde(deserialize_with = "nullable")]
    workspace_id: String,
    #[serde(deserialize_with = "nullable")]
    name: String,
    #[serde(deserialize_with = "nullable")]
    base: bool,
    parent_model: Option<String>,
    #[serde(deserialize_with = "nullable")]
    variables: Vec<YKv>,
}

// --- Chuyển đổi ------------------------------------------------------------------------

/// Auth sau khi kế thừa. `Header` = prefix khác `Bearer` (rest_tool chỉ có bearer chuẩn).
#[derive(Clone)]
enum Inh {
    None,
    Bearer(String),
    Header(String),
}

enum Node {
    Folder(YFolder),
    Request(YRequest),
}

impl Node {
    fn priority(&self) -> f64 {
        match self {
            Node::Folder(f) => f.sort_priority,
            Node::Request(r) => r.sort_priority,
        }
    }
}

#[derive(Default)]
struct Reader {
    next: ItemId,
    warnings: Vec<String>,
    complex_templates: usize,
    disabled: usize,
    multipart_ct: usize,
}

/// Khoá cha của các mục ở gốc workspace khi chỉ có một workspace.
const ROOT: &str = "";

pub fn read(text: &str) -> Result<Imported, ExchangeError> {
    let root: Root = serde_json::from_str(text).map_err(|e| ExchangeError::Yaak(e.to_string()))?;
    let res = root.resources.ok_or_else(|| {
        ExchangeError::Yaak("thiếu 'resources' — không phải file export của Yaak".into())
    })?;
    let Resources {
        workspaces,
        environments,
        folders,
        http_requests,
        websocket_requests,
        grpc_requests,
    } = res;

    let mut r = Reader {
        next: 1,
        ..Reader::default()
    };
    let single = workspaces.len() <= 1;
    let folder_ids: HashSet<String> = folders.iter().map(|f| f.id.clone()).collect();
    // Khoá cha: folder cha (nếu tồn tại), không thì workspace (một workspace: ROOT).
    let parent_key = |folder_id: &Option<String>, ws: &str| -> String {
        match folder_id {
            Some(id) if folder_ids.contains(id) => id.clone(),
            _ if single => ROOT.into(),
            _ => ws.to_string(),
        }
    };
    let mut children: HashMap<String, Vec<Node>> = HashMap::new();
    for f in folders {
        let key = parent_key(&f.folder_id, &f.workspace_id);
        children.entry(key).or_default().push(Node::Folder(f));
    }
    for q in http_requests {
        let key = parent_key(&q.folder_id, &q.workspace_id);
        children.entry(key).or_default().push(Node::Request(q));
    }

    let name = match workspaces.as_slice() {
        [w] if !w.name.is_empty() => w.name.clone(),
        _ => "Yaak".to_string(),
    };
    let mut col = Collection::new(name);
    let ws_ctx = |r: &mut Reader, w: &YWorkspace| {
        let auth = r.auth(
            w.authentication_type.as_deref(),
            &w.authentication,
            &Inh::None,
            &w.name,
        );
        let headers = r.headers(&w.headers, &[]);
        (headers, auth)
    };
    if single {
        let (headers, auth) = match workspaces.first() {
            Some(w) => ws_ctx(&mut r, w),
            None => (Vec::new(), Inh::None),
        };
        col.items = r.build(&mut children, ROOT, &headers, &auth);
    } else {
        for w in &workspaces {
            let (headers, auth) = ws_ctx(&mut r, w);
            let items = r.build(&mut children, &w.id, &headers, &auth);
            let id = r.id();
            col.items.push(Item::Folder(Folder {
                id,
                name: w.name.clone(),
                items,
            }));
        }
    }
    let lost: usize = children.values().map(Vec::len).sum();
    if lost > 0 {
        r.warnings.push(format!(
            "bỏ qua {lost} mục không nối được vào cây (folder cha vòng lặp hoặc workspace lạ)"
        ));
    }

    r.environments(&mut col, environments, &workspaces);

    let skipped = websocket_requests.len() + grpc_requests.len();
    if skipped > 0 {
        r.warnings.push(format!(
            "bỏ qua {skipped} websocket/grpc request — collection chỉ lưu request HTTP"
        ));
    }
    if r.disabled > 0 {
        r.warnings
            .push(format!("bỏ qua {} header/param đang tắt", r.disabled));
    }
    if r.multipart_ct > 0 {
        r.warnings.push(format!(
            "bỏ {} header Content-Type multipart thiếu boundary (thư viện HTTP tự đặt)",
            r.multipart_ct
        ));
    }
    if r.complex_templates > 0 {
        r.warnings.push(format!(
            "giữ nguyên {} template Yaak không phải biến đơn (hàm, secure...) — rest_tool không chạy được",
            r.complex_templates
        ));
    }
    col.validate()?;
    Ok(Imported {
        collection: col,
        warnings: r.warnings,
    })
}

impl Reader {
    fn id(&mut self) -> ItemId {
        let id = self.next;
        self.next += 1;
        id
    }

    fn build(
        &mut self,
        children: &mut HashMap<String, Vec<Node>>,
        key: &str,
        headers: &[Header],
        auth: &Inh,
    ) -> Vec<Item> {
        let Some(mut list) = children.remove(key) else {
            return Vec::new();
        };
        // Sắp ổn định: cùng sortPriority thì giữ thứ tự trong file.
        list.sort_by(|a, b| a.priority().total_cmp(&b.priority()));
        let mut out = Vec::with_capacity(list.len());
        for node in list {
            match node {
                Node::Folder(f) => {
                    let auth = self.auth(
                        f.authentication_type.as_deref(),
                        &f.authentication,
                        auth,
                        &f.name,
                    );
                    let headers = self.headers(&f.headers, headers);
                    let items = self.build(children, &f.id, &headers, &auth);
                    let id = self.id();
                    out.push(Item::Folder(Folder {
                        id,
                        name: f.name,
                        items,
                    }));
                }
                Node::Request(q) => {
                    let id = self.id();
                    let name = if !q.name.is_empty() {
                        q.name.clone()
                    } else if !q.url.is_empty() {
                        q.url.clone()
                    } else {
                        "(không tên)".to_string()
                    };
                    let spec = self.request(q, headers, auth, &name);
                    out.push(Item::Request(SavedRequest { id, name, spec }));
                }
            }
        }
        out
    }

    /// Header của cha (đã kế thừa) + header bật của mục này.
    fn headers(&mut self, own: &[YKv], parent: &[Header]) -> Vec<Header> {
        let mut out = parent.to_vec();
        for h in own {
            if h.name.trim().is_empty() {
                continue;
            }
            if !h.enabled {
                self.disabled += 1;
                continue;
            }
            out.push(Header::new(self.tpl(&h.name), self.tpl(&h.value)));
        }
        out
    }

    fn auth(&mut self, kind: Option<&str>, a: &YAuth, inherited: &Inh, where_: &str) -> Inh {
        let Some(kind) = kind else {
            return inherited.clone();
        };
        if a.disabled {
            return Inh::None;
        }
        match kind {
            "none" | "" => Inh::None,
            "bearer" => {
                let token = self.tpl(a.token.as_deref().unwrap_or(""));
                match a.prefix.as_deref().map(str::trim) {
                    None => Inh::Bearer(token),
                    Some(p) if p.eq_ignore_ascii_case("bearer") => Inh::Bearer(token),
                    Some("") => Inh::Header(token),
                    Some(p) => Inh::Header(format!("{p} {token}")),
                }
            }
            other => {
                self.warnings.push(format!(
                    "'{where_}': bỏ qua auth kiểu '{other}' (chưa hỗ trợ)"
                ));
                Inh::None
            }
        }
    }

    fn request(&mut self, q: YRequest, parent: &[Header], auth: &Inh, name: &str) -> RequestSpec {
        let mut spec = RequestSpec {
            method: if q.method.trim().is_empty() {
                "GET".into()
            } else {
                q.method.trim().to_ascii_uppercase()
            },
            url: self.url(q.url, &q.url_parameters),
            headers: self.headers(&q.headers, parent),
            ..RequestSpec::default()
        };
        match self.auth(
            q.authentication_type.as_deref(),
            &q.authentication,
            auth,
            name,
        ) {
            Inh::None => {}
            Inh::Bearer(token) => spec.auth = Some(Auth::Bearer { token }),
            Inh::Header(v) => {
                if !spec
                    .headers
                    .iter()
                    .any(|h| h.name.eq_ignore_ascii_case("authorization"))
                {
                    spec.headers.push(Header::new("Authorization", v));
                }
            }
        }
        if let Some(t) = q.setting_request_timeout {
            spec.timeout_ms = match t {
                YTimeout::Plain(ms)
                | YTimeout::Toggle {
                    enabled: true,
                    value: ms,
                } if ms > 0 => Some(ms),
                _ => None,
            };
        }
        self.body(
            q.body_type.as_deref().unwrap_or(""),
            q.body,
            &mut spec,
            name,
        );
        spec
    }

    fn body(&mut self, kind: &str, b: YBody, spec: &mut RequestSpec, name: &str) {
        let kind = kind.trim().to_ascii_lowercase();
        match kind.as_str() {
            "" | "none" => {}
            "application/x-www-form-urlencoded" => {
                spec.body_kind = Some(BodyKind::Form);
                spec.form = self.form(b.form, false);
            }
            "multipart/form-data" => {
                spec.body_kind = Some(BodyKind::Multipart);
                spec.form = self.form(b.form, true);
                // Yaak lưu sẵn header "multipart/form-data" không boundary; gửi nguyên sẽ hỏng.
                let before = spec.headers.len();
                spec.headers.retain(|h| {
                    !(h.name.eq_ignore_ascii_case("content-type")
                        && h.value.to_ascii_lowercase().starts_with("multipart/")
                        && !h.value.contains("boundary="))
                });
                self.multipart_ct += before - spec.headers.len();
            }
            "graphql" => {
                let mut doc = serde_json::Map::new();
                doc.insert(
                    "query".into(),
                    self.tpl(b.query.as_deref().unwrap_or("")).into(),
                );
                if let Some(v) = b
                    .variables
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    let v = self.tpl(v);
                    let value = serde_json::from_str(&v).unwrap_or(serde_json::Value::String(v));
                    doc.insert("variables".into(), value);
                }
                spec.body_kind = Some(BodyKind::Json);
                spec.body =
                    Some(serde_json::to_string_pretty(&doc).expect("map JSON luôn serialize được"));
            }
            "binary" => self.warnings.push(format!(
                "'{name}': bỏ qua body kiểu binary (file) — chưa hỗ trợ"
            )),
            k => {
                spec.body_kind = Some(if k.contains("json") {
                    BodyKind::Json
                } else if k.contains("xml") {
                    BodyKind::Xml
                } else {
                    BodyKind::Text
                });
                spec.body = Some(self.tpl(b.text.as_deref().unwrap_or("")));
            }
        }
    }

    fn form(&mut self, list: Vec<YFormField>, multipart: bool) -> Vec<FormField> {
        list.into_iter()
            .filter(|f| !(f.name.is_empty() && f.value.is_empty() && f.file.is_none()))
            .map(|f| {
                let file = multipart && f.file.as_deref().is_some_and(|p| !p.is_empty());
                let value = if file {
                    f.file.unwrap_or_default()
                } else {
                    self.tpl(&f.value)
                };
                FormField {
                    name: self.tpl(&f.name),
                    value,
                    file,
                    enabled: f.enabled,
                }
            })
            .collect()
    }

    /// URL + `urlParameters`: `:x` thay vào path, còn lại nối thành query (`?`/`&`).
    fn url(&mut self, url: String, params: &[YKv]) -> String {
        let mut url = self.tpl(&url);
        let mut query = Vec::new();
        for p in params {
            if p.name.is_empty() {
                continue;
            }
            if !p.enabled {
                self.disabled += 1;
                continue;
            }
            let value = self.tpl(&p.value);
            if let Some(path_name) = p.name.strip_prefix(':') {
                replace_path_param(&mut url, path_name, &value);
            } else {
                query.push(format!("{}={value}", self.tpl(&p.name)));
            }
        }
        if !query.is_empty() {
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(&query.join("&"));
        }
        url
    }

    /// Đổi `${[ tên ]}` thành `{{tên}}`. Template không phải tên biến đơn được giữ nguyên.
    fn tpl(&mut self, s: &str) -> String {
        if !s.contains("${[") {
            return s.to_string();
        }
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(start) = rest.find("${[") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 3..];
            let Some(end) = after.find("]}") else {
                out.push_str(&rest[start..]);
                return out;
            };
            let inner = after[..end].trim();
            if is_simple_name(inner) {
                out.push_str("{{");
                out.push_str(inner);
                out.push_str("}}");
            } else {
                self.complex_templates += 1;
                out.push_str(&rest[start..start + 3 + end + 2]);
            }
            rest = &after[end + 2..];
        }
        out.push_str(rest);
        out
    }

    fn environments(&mut self, col: &mut Collection, envs: Vec<YEnv>, workspaces: &[YWorkspace]) {
        let prefix = |ws: &str| -> String {
            if workspaces.len() <= 1 {
                return String::new();
            }
            let name = workspaces
                .iter()
                .find(|w| w.id == ws)
                .map_or(ws, |w| w.name.as_str());
            format!("{name}/")
        };
        let (bases, rest): (Vec<YEnv>, Vec<YEnv>) = envs.into_iter().partition(|e| e.base);
        let mut folder_envs = 0;
        let mut out: Vec<Environment> = Vec::new();
        let mut base_vars: HashMap<String, Vec<Variable>> = HashMap::new();
        for b in bases {
            let vars = self.vars(&b.variables);
            let name = format!(
                "{}{}",
                prefix(&b.workspace_id),
                or(&b.name, "Base Environment")
            );
            base_vars.insert(b.workspace_id.clone(), vars.clone());
            push_env(&mut out, name, vars);
        }
        for e in rest {
            if e.parent_model.as_deref() == Some("folder") {
                folder_envs += 1;
                continue;
            }
            let mut vars = base_vars.get(&e.workspace_id).cloned().unwrap_or_default();
            for v in self.vars(&e.variables) {
                match vars.iter_mut().find(|o| o.name == v.name) {
                    Some(o) => *o = v,
                    None => vars.push(v),
                }
            }
            let name = format!("{}{}", prefix(&e.workspace_id), or(&e.name, "Environment"));
            push_env(&mut out, name, vars);
        }
        if folder_envs > 0 {
            self.warnings.push(format!(
                "bỏ qua {folder_envs} môi trường gắn với folder (rest_tool chỉ có môi trường của collection)"
            ));
        }
        col.active_env = out.first().map(|e| e.name.clone());
        col.environments = out;
    }

    fn vars(&mut self, list: &[YKv]) -> Vec<Variable> {
        list.iter()
            .filter(|v| !v.name.trim().is_empty())
            .map(|v| Variable {
                name: v.name.trim().to_string(),
                value: self.tpl(&v.value),
                enabled: v.enabled,
            })
            .collect()
    }
}

fn or<'a>(s: &'a str, default: &'a str) -> &'a str {
    if s.trim().is_empty() { default } else { s }
}

/// Thêm môi trường, đổi tên nếu trùng (`tên (2)`).
fn push_env(out: &mut Vec<Environment>, name: String, variables: Vec<Variable>) {
    let mut unique = name.clone();
    let mut n = 2;
    while out.iter().any(|e| e.name == unique) {
        unique = format!("{name} ({n})");
        n += 1;
    }
    let mut env = Environment::new(unique);
    env.variables = variables;
    out.push(env);
}

/// Tên biến đơn của Yaak: chữ, số, `_`, `-`, `.` (không có ngoặc hay dấu cách bên trong).
fn is_simple_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Thay đoạn path `:name` (cả đoạn, kết thúc bằng `/`, `?`, `#` hoặc hết chuỗi) bằng `value`.
fn replace_path_param(url: &mut String, name: &str, value: &str) {
    let needle = format!(":{name}");
    let mut from = 0;
    while let Some(rel) = url[from..].find(&needle) {
        let start = from + rel;
        let end = start + needle.len();
        let boundary_before = url[..start].ends_with('/');
        let boundary_after = url[end..]
            .chars()
            .next()
            .is_none_or(|c| matches!(c, '/' | '?' | '#'));
        if boundary_before && boundary_after {
            url.replace_range(start..end, value);
            from = start + value.len();
        } else {
            from = end;
        }
    }
}
