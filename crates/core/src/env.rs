//! Biến môi trường (task 007): `{{tên}}` trong URL, header, body, form và token được thay bằng
//! giá trị của môi trường đang chọn lúc gửi request.
//!
//! - Thay một lượt, không đệ quy: giá trị chứa `{{x}}` được giữ nguyên.
//! - Biến không có (hoặc đang tắt) thì giữ nguyên `{{tên}}` và được báo trong danh sách "thiếu".
//! - Chuỗi không chứa `{{` không bị cấp phát lại (RAM: không sao chép body khi không cần).

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::model::{Auth, RequestSpec};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}

impl Variable {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            enabled: true,
        }
    }
}

/// Một môi trường (ví dụ "Dev", "Staging") gồm danh sách biến.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Environment {
    pub name: String,
    #[serde(default)]
    pub variables: Vec<Variable>,
}

impl Environment {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            variables: Vec::new(),
        }
    }

    /// Giá trị của biến đang bật (tên trùng thì lấy biến bật đầu tiên).
    pub fn get(&self, name: &str) -> Option<&str> {
        lookup(&self.variables, name)
    }

    /// Đặt giá trị (và bật) biến; chưa có thì thêm vào cuối.
    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        match self.variables.iter_mut().find(|v| v.name == name) {
            Some(v) => {
                v.value = value.into();
                v.enabled = true;
            }
            None => self.variables.push(Variable::new(name, value)),
        }
    }

    /// Xoá mọi biến tên `name`. Trả về false nếu không có.
    pub fn unset(&mut self, name: &str) -> bool {
        let before = self.variables.len();
        self.variables.retain(|v| v.name != name);
        self.variables.len() != before
    }
}

/// Giá trị biến bật đầu tiên có tên `name`.
pub fn lookup<'v>(vars: &'v [Variable], name: &str) -> Option<&'v str> {
    vars.iter()
        .find(|v| v.enabled && v.name == name)
        .map(|v| v.value.as_str())
}

/// Tên biến hợp lệ trong `{{...}}`: không rỗng, không chứa ngoặc nhọn, dấu nháy hay xuống dòng
/// (để `{{` vô tình xuất hiện trong body không bị coi là biến).
fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['{', '}', '"', '\n', '\r'])
}

/// Gọi `f(start, end, tên)` cho mỗi chỗ dùng biến `{{tên}}` trong `text`, theo thứ tự.
/// `start..end` là vị trí byte, tính cả hai cặp ngoặc. Dùng chung cho việc thay biến và tô màu
/// biến trong giao diện, để hai nơi luôn hiểu giống nhau thế nào là một biến.
pub fn for_each_ref(text: &str, mut f: impl FnMut(usize, usize, &str)) {
    let mut pos = 0;
    while let Some(rel) = text[pos..].find("{{") {
        let after = pos + rel + 2;
        let Some(len) = text[after..].find("}}") else {
            return;
        };
        let name = text[after..after + len].trim();
        if !valid_name(name) {
            // Không phải biến: đọc tiếp ngay sau "{{" (bên trong có thể còn biến thật).
            pos = after;
            continue;
        }
        let end = after + len + 2;
        f(pos + rel, end, name);
        pos = end;
    }
}

/// Thay `{{tên}}` trong `text`. Tên biến không có được thêm vào `missing` (không trùng lặp).
pub fn substitute<'t>(text: &'t str, vars: &[Variable], missing: &mut Vec<String>) -> Cow<'t, str> {
    if !text.contains("{{") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for_each_ref(text, |start, end, name| {
        out.push_str(&text[last..start]);
        match lookup(vars, name) {
            Some(value) => out.push_str(value),
            None => {
                if !missing.iter().any(|m| m == name) {
                    missing.push(name.to_string());
                }
                out.push_str(&text[start..end]);
            }
        }
        last = end;
    });
    out.push_str(&text[last..]);
    Cow::Owned(out)
}

/// Danh sách tên biến được dùng trong request nhưng chưa có giá trị.
pub type Missing = Vec<String>;

fn apply(s: &mut String, vars: &[Variable], missing: &mut Missing) {
    if let Cow::Owned(new) = substitute(s, vars, missing) {
        *s = new;
    }
}

/// Thay biến trong mọi trường chữ của request: URL, header (tên và giá trị), body,
/// form (tên, giá trị, đường dẫn file), token Bearer và cấu hình Socket.IO. Nhận `spec` theo giá trị để sửa tại chỗ,
/// không tạo thêm bản sao.
pub fn resolve(mut spec: RequestSpec, vars: &[Variable]) -> (RequestSpec, Missing) {
    let mut missing = Vec::new();
    let m = &mut missing;
    apply(&mut spec.url, vars, m);
    for h in &mut spec.headers {
        apply(&mut h.name, vars, m);
        apply(&mut h.value, vars, m);
    }
    if let Some(body) = &mut spec.body {
        apply(body, vars, m);
    }
    for f in &mut spec.form {
        apply(&mut f.name, vars, m);
        apply(&mut f.value, vars, m);
    }
    if let Some(Auth::Bearer { token }) = &mut spec.auth {
        apply(token, vars, m);
    }
    if let Some(io) = &mut spec.socketio {
        for f in [&mut io.path, &mut io.namespace, &mut io.auth, &mut io.event] {
            apply(f, vars, m);
        }
        for a in &mut io.args {
            apply(&mut a.value, vars, m);
        }
        for l in &mut io.listen {
            apply(&mut l.name, vars, m);
        }
    }
    (spec, missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FormField, Header};

    fn vars() -> Vec<Variable> {
        vec![
            Variable::new("base_url", "http://127.0.0.1:8080"),
            Variable::new("token", "abc"),
            Variable {
                enabled: false,
                ..Variable::new("off", "x")
            },
            Variable::new("token", "bị che bởi biến đầu"),
        ]
    }

    fn sub(text: &str) -> (String, Vec<String>) {
        let mut missing = Vec::new();
        let out = substitute(text, &vars(), &mut missing).into_owned();
        (out, missing)
    }

    #[test]
    fn replaces_known_variables_and_trims_spaces_in_braces() {
        assert_eq!(
            sub("{{base_url}}/u?t={{ token }}").0,
            "http://127.0.0.1:8080/u?t=abc"
        );
    }

    #[test]
    fn unknown_or_disabled_variables_stay_and_are_reported_once() {
        let (out, missing) = sub("{{a}}-{{off}}-{{a}}");
        assert_eq!(out, "{{a}}-{{off}}-{{a}}");
        assert_eq!(missing, ["a", "off"]);
    }

    #[test]
    fn text_without_braces_is_borrowed_not_copied() {
        let mut m = Vec::new();
        assert!(matches!(
            substitute("http://h/x", &vars(), &mut m),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn non_variable_braces_are_kept() {
        assert_eq!(sub("{{").0, "{{");
        assert_eq!(sub("a {{ b").0, "a {{ b");
        assert_eq!(sub("{{}}").0, "{{}}");
        assert_eq!(sub(r#"{{"k": 1}}"#).0, r#"{{"k": 1}}"#);
        // Biến thật nằm sau "{{" lạc vẫn được thay.
        assert_eq!(sub("{{ {{token}} }}").0, "{{ abc }}");
        assert!(sub("{{").1.is_empty());
    }

    #[test]
    fn for_each_ref_reports_byte_ranges_including_braces() {
        let text = "Ả{{ a }}x{{b}}{{";
        let mut found = Vec::new();
        for_each_ref(text, |s, e, n| found.push((s, e, n.to_string())));
        assert_eq!(found, [(3, 10, "a".into()), (11, 16, "b".into())]);
        assert_eq!(&text[3..10], "{{ a }}");
    }

    #[test]
    fn substitution_is_single_pass() {
        let vars = vec![Variable::new("a", "{{b}}"), Variable::new("b", "x")];
        let mut m = Vec::new();
        assert_eq!(substitute("{{a}}", &vars, &mut m), "{{b}}");
    }

    #[test]
    fn resolve_touches_every_text_field() {
        let spec = RequestSpec {
            url: "{{base_url}}/u".into(),
            headers: vec![Header::new("X-{{token}}", "v={{token}}")],
            body: Some(r#"{"t":"{{token}}","n":"{{nope}}"}"#.into()),
            form: vec![FormField::text("{{token}}", "{{token}}")],
            auth: Some(Auth::Bearer {
                token: "{{token}}".into(),
            }),
            socketio: Some(Box::new(crate::model::SocketIoSpec {
                path: "/{{token}}".into(),
                namespace: "/{{token}}".into(),
                auth: r#"{"t":"{{token}}"}"#.into(),
                event: "e-{{token}}".into(),
                args: vec![
                    crate::model::SioArg::text("m-{{token}}"),
                    crate::model::SioArg::json(r#"{"t":"{{token}}"}"#),
                ],
                ack: true,
                listen: vec![crate::model::SioListen::new("l-{{token}}")],
            })),
            ..Default::default()
        };
        let (out, missing) = resolve(spec, &vars());
        let io = out.socketio.as_ref().unwrap();
        assert_eq!(
            [
                &io.path,
                &io.namespace,
                &io.auth,
                &io.event,
                &io.args[0].value,
                &io.args[1].value,
                &io.listen[0].name
            ],
            [
                "/abc",
                "/abc",
                r#"{"t":"abc"}"#,
                "e-abc",
                "m-abc",
                r#"{"t":"abc"}"#,
                "l-abc"
            ]
        );
        assert_eq!(out.url, "http://127.0.0.1:8080/u");
        assert_eq!(out.headers, vec![Header::new("X-abc", "v=abc")]);
        assert_eq!(out.body.as_deref(), Some(r#"{"t":"abc","n":"{{nope}}"}"#));
        assert_eq!(out.form, vec![FormField::text("abc", "abc")]);
        assert_eq!(
            out.auth,
            Some(Auth::Bearer {
                token: "abc".into()
            })
        );
        assert_eq!(missing, ["nope"]);
    }

    #[test]
    fn environment_set_get_unset() {
        let mut e = Environment::new("Dev");
        e.set("a", "1");
        e.set("a", "2");
        assert_eq!(e.variables.len(), 1);
        assert_eq!(e.get("a"), Some("2"));
        e.variables[0].enabled = false;
        assert_eq!(e.get("a"), None);
        e.set("a", "3");
        assert_eq!(e.get("a"), Some("3"), "set bật lại biến");
        assert!(e.unset("a"));
        assert!(!e.unset("a"));
    }

    #[test]
    fn variable_serializes_without_enabled_when_on() {
        let json = serde_json::to_string(&Variable::new("a", "1")).unwrap();
        assert_eq!(json, r#"{"name":"a","value":"1"}"#);
        let off: Variable = serde_json::from_str(r#"{"name":"a","enabled":false}"#).unwrap();
        assert!(!off.enabled);
        assert_eq!(off.value, "");
    }
}
