//! XML của rest_tool. Ghi và đọc bằng code tự viết (vài trăm dòng) thay vì thêm crate XML.
//!
//! ```xml
//! <?xml version="1.0" encoding="UTF-8"?>
//! <collection version="1" name="API" active-env="Dev">
//!   <environment name="Dev">
//!     <variable name="base_url">http://h</variable>
//!     <variable name="old" enabled="false">x</variable>
//!   </environment>
//!   <folder name="Users">
//!     <request name="List" method="POST" timeout-ms="5000" body-kind="json">
//!       <url>{{base_url}}/users</url>
//!       <header name="Accept">*/*</header>
//!       <auth type="bearer">token</auth>
//!       <body>{"a":1}</body>
//!       <field name="avatar" file="true" enabled="false">C:/a.png</field>
//!     </request>
//!   </folder>
//! </collection>
//! ```
//!
//! Id không ghi ra XML; lúc đọc được cấp lại theo thứ tự.
//! Bộ đọc hỗ trợ đủ phần XML 1.0 cần cho file trên: khai báo `<?xml?>`, chú thích, `<!DOCTYPE>`
//! (bỏ qua), CDATA, thực thể chuẩn và `&#N;`/`&#xN;`, chuẩn hoá xuống dòng.

use crate::collection::{Collection, CollectionError, FORMAT_VERSION, Folder, Item, SavedRequest};
use crate::env::{Environment, Variable};
use crate::model::{
    Auth, FormField, Header, RequestSpec, SioArg, SioArgKind, SioListen, SocketIoSpec,
};

use super::{ExchangeError, Imported, kind_name, parse_kind};

// --- Ghi ----------------------------------------------------------------------------

pub fn write(col: &Collection) -> String {
    let mut w = Writer {
        out: String::with_capacity(4096),
    };
    w.out
        .push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<collection");
    w.attr("version", &col.version.to_string());
    w.attr("name", &col.name);
    if let Some(a) = &col.active_env {
        w.attr("active-env", a);
    }
    w.out.push_str(">\n");
    for e in &col.environments {
        w.indent(1);
        w.out.push_str("<environment");
        w.attr("name", &e.name);
        if e.variables.is_empty() {
            w.out.push_str("/>\n");
            continue;
        }
        w.out.push_str(">\n");
        for v in &e.variables {
            w.indent(2);
            w.out.push_str("<variable");
            w.attr("name", &v.name);
            if !v.enabled {
                w.attr("enabled", "false");
            }
            w.text_close(&v.value, "variable");
        }
        w.indent(1);
        w.out.push_str("</environment>\n");
    }
    w.items(&col.items, 1);
    w.out.push_str("</collection>\n");
    w.out
}

struct Writer {
    out: String,
}

impl Writer {
    fn indent(&mut self, depth: usize) {
        for _ in 0..depth {
            self.out.push_str("  ");
        }
    }

    /// ` name="giá trị"` (giá trị đã escape).
    fn attr(&mut self, name: &str, value: &str) {
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        escape(&mut self.out, value, true);
        self.out.push('"');
    }

    /// `>nội dung</tag>\n` sau một thẻ mở chưa đóng.
    fn text_close(&mut self, text: &str, tag: &str) {
        self.out.push('>');
        escape(&mut self.out, text, false);
        self.out.push_str("</");
        self.out.push_str(tag);
        self.out.push_str(">\n");
    }

    fn element(&mut self, depth: usize, tag: &str, text: &str) {
        self.indent(depth);
        self.out.push('<');
        self.out.push_str(tag);
        self.text_close(text, tag);
    }

    fn items(&mut self, items: &[Item], depth: usize) {
        for item in items {
            match item {
                Item::Folder(f) => {
                    self.indent(depth);
                    self.out.push_str("<folder");
                    self.attr("name", &f.name);
                    if f.items.is_empty() {
                        self.out.push_str("/>\n");
                    } else {
                        self.out.push_str(">\n");
                        self.items(&f.items, depth + 1);
                        self.indent(depth);
                        self.out.push_str("</folder>\n");
                    }
                }
                Item::Request(r) => self.request(r, depth),
            }
        }
    }

    fn request(&mut self, r: &SavedRequest, depth: usize) {
        let s = &r.spec;
        self.indent(depth);
        self.out.push_str("<request");
        self.attr("name", &r.name);
        self.attr("method", &s.method);
        if let Some(t) = s.timeout_ms {
            self.attr("timeout-ms", &t.to_string());
        }
        if let Some(k) = s.body_kind {
            self.attr("body-kind", kind_name(k));
        }
        self.out.push_str(">\n");
        self.element(depth + 1, "url", &s.url);
        for h in &s.headers {
            self.indent(depth + 1);
            self.out.push_str("<header");
            self.attr("name", &h.name);
            self.text_close(&h.value, "header");
        }
        if let Some(Auth::Bearer { token }) = &s.auth {
            self.indent(depth + 1);
            self.out.push_str("<auth");
            self.attr("type", "bearer");
            self.text_close(token, "auth");
        }
        if let Some(b) = &s.body {
            self.element(depth + 1, "body", b);
        }
        for f in &s.form {
            self.indent(depth + 1);
            self.out.push_str("<field");
            self.attr("name", &f.name);
            if f.file {
                self.attr("file", "true");
            }
            if !f.enabled {
                self.attr("enabled", "false");
            }
            self.text_close(&f.value, "field");
        }
        if let Some(io) = &s.socketio {
            self.indent(depth + 1);
            self.out.push_str("<socketio");
            if io.ack {
                self.attr("ack", "true");
            }
            self.out.push_str(">\n");
            for (tag, v) in [
                ("path", &io.path),
                ("namespace", &io.namespace),
                ("auth", &io.auth),
                ("event", &io.event),
            ] {
                if !v.is_empty() {
                    self.element(depth + 2, tag, v);
                }
            }
            for a in &io.args {
                self.indent(depth + 2);
                self.out.push_str("<arg");
                if a.kind == SioArgKind::Json {
                    self.attr("type", "json");
                }
                self.text_close(&a.value, "arg");
            }
            for l in &io.listen {
                self.indent(depth + 2);
                self.out.push_str("<listen");
                if !l.enabled {
                    self.attr("enabled", "false");
                }
                self.text_close(&l.name, "listen");
            }
            self.indent(depth + 1);
            self.out.push_str("</socketio>\n");
        }
        self.indent(depth);
        self.out.push_str("</request>\n");
    }
}

/// Escape cho XML. CR và ký tự điều khiển ghi dạng `&#N;` để đọc lại đúng (trình đọc XML chuẩn
/// hoá CR thành LF). Trong thuộc tính, cả LF và tab cũng phải escape.
fn escape(out: &mut String, s: &str, attr: bool) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\n' | '\t' if !attr => out.push(c),
            c if (c as u32) < 0x20 => {
                out.push_str("&#");
                out.push_str(&(c as u32).to_string());
                out.push(';');
            }
            c => out.push(c),
        }
    }
}

// --- Đọc: XML → cây phần tử ------------------------------------------------------------

#[derive(Debug, Default)]
struct Element {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Element>,
    /// Ghép mọi đoạn chữ trực tiếp bên trong (đã giải mã thực thể).
    text: String,
}

impl Element {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn take_attr(&mut self, name: &str) -> Option<String> {
        let i = self.attrs.iter().position(|(n, _)| n == name)?;
        Some(self.attrs.swap_remove(i).1)
    }
}

/// Lồng sâu hơn mức này thì báo lỗi thay vì tràn stack.
const MAX_DEPTH: usize = 200;

struct Parser<'a> {
    s: &'a str,
    pos: usize,
}

type PResult<T> = Result<T, (usize, String)>;

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.pos..]
    }

    fn err<T>(&self, msg: impl Into<String>) -> PResult<T> {
        Err((self.pos, msg.into()))
    }

    fn eat(&mut self, prefix: &str) -> bool {
        if self.rest().starts_with(prefix) {
            self.pos += prefix.len();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, prefix: &str) -> PResult<()> {
        if self.eat(prefix) {
            Ok(())
        } else {
            self.err(format!("cần '{prefix}'"))
        }
    }

    fn skip_ws(&mut self) {
        let r = self.rest();
        self.pos += r.len() - r.trim_start_matches([' ', '\t', '\r', '\n']).len();
    }

    /// Bỏ qua tới hết `end` (gồm cả `end`).
    fn skip_past(&mut self, end: &str, what: &str) -> PResult<&'a str> {
        match self.rest().find(end) {
            Some(i) => {
                let inner = &self.rest()[..i];
                self.pos += i + end.len();
                Ok(inner)
            }
            None => self.err(format!("{what} chưa đóng (thiếu '{end}')")),
        }
    }

    /// Bỏ qua khoảng trắng, chú thích, `<?...?>`, `<!DOCTYPE ...>` (ngoài phần tử gốc).
    fn skip_misc(&mut self) -> PResult<()> {
        loop {
            self.skip_ws();
            if self.eat("<!--") {
                self.skip_past("-->", "chú thích")?;
            } else if self.eat("<?") {
                self.skip_past("?>", "khai báo <?")?;
            } else if self.eat("<!DOCTYPE") {
                self.skip_past(">", "<!DOCTYPE")?;
            } else {
                return Ok(());
            }
        }
    }

    fn name(&mut self) -> PResult<String> {
        let r = self.rest();
        let len = r
            .find(|c: char| c.is_whitespace() || matches!(c, '>' | '/' | '=' | '<'))
            .unwrap_or(r.len());
        if len == 0 {
            return self.err("thiếu tên thẻ/thuộc tính");
        }
        self.pos += len;
        Ok(r[..len].to_string())
    }

    fn document(&mut self) -> PResult<Element> {
        self.skip_misc()?;
        if !self.rest().starts_with('<') {
            return self.err("không thấy phần tử gốc");
        }
        let root = self.element(0)?;
        self.skip_misc()?;
        if !self.rest().is_empty() {
            return self.err("còn nội dung sau phần tử gốc");
        }
        Ok(root)
    }

    fn element(&mut self, depth: usize) -> PResult<Element> {
        if depth > MAX_DEPTH {
            return self.err("lồng quá sâu");
        }
        self.expect("<")?;
        let mut el = Element {
            name: self.name()?,
            ..Element::default()
        };
        loop {
            self.skip_ws();
            if self.eat("/>") {
                return Ok(el);
            }
            if self.eat(">") {
                break;
            }
            let name = self.name()?;
            self.skip_ws();
            self.expect("=")?;
            self.skip_ws();
            let quote = match self.rest().chars().next() {
                Some(q @ ('"' | '\'')) => q,
                _ => return self.err("giá trị thuộc tính phải nằm trong dấu nháy"),
            };
            self.pos += 1;
            let Some(end) = self.rest().find(quote) else {
                return self.err("thuộc tính chưa đóng nháy");
            };
            let raw = &self.rest()[..end];
            if raw.contains('<') {
                return self.err("thuộc tính không được chứa '<'");
            }
            let mut value = String::with_capacity(raw.len());
            decode(raw, true, &mut value).map_err(|m| (self.pos, m))?;
            self.pos += end + 1;
            if el.attrs.iter().any(|(n, _)| *n == name) {
                return self.err(format!("thuộc tính '{name}' bị lặp"));
            }
            el.attrs.push((name, value));
        }
        // Nội dung.
        loop {
            if self.eat("</") {
                let name = self.name()?;
                if name != el.name {
                    return self.err(format!("thẻ đóng </{name}> không khớp <{}>", el.name));
                }
                self.skip_ws();
                self.expect(">")?;
                return Ok(el);
            }
            if self.eat("<!--") {
                self.skip_past("-->", "chú thích")?;
            } else if self.eat("<![CDATA[") {
                let raw = self.skip_past("]]>", "CDATA")?;
                push_newlines_normalized(raw, &mut el.text);
            } else if self.eat("<?") {
                self.skip_past("?>", "khai báo <?")?;
            } else if self.rest().starts_with('<') {
                el.children.push(self.element(depth + 1)?);
            } else if self.rest().is_empty() {
                return self.err(format!("thẻ <{}> chưa đóng", el.name));
            } else {
                let end = self.rest().find('<').unwrap_or(self.rest().len());
                let raw = &self.rest()[..end];
                decode(raw, false, &mut el.text).map_err(|m| (self.pos, m))?;
                self.pos += end;
            }
        }
    }
}

/// CRLF và CR đứng một mình thành LF (quy tắc XML 1.0).
fn push_newlines_normalized(raw: &str, out: &mut String) {
    let mut rest = raw;
    while let Some(i) = rest.find('\r') {
        out.push_str(&rest[..i]);
        out.push('\n');
        rest = &rest[i + 1..];
        if rest.starts_with('\n') {
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
}

/// Giải mã thực thể; trong thuộc tính, xuống dòng/tab viết thẳng thành dấu cách (XML 1.0).
fn decode(raw: &str, attr: bool, out: &mut String) -> Result<(), String> {
    let push_raw = |seg: &str, out: &mut String| {
        if attr {
            let start = out.len();
            push_newlines_normalized(seg, out);
            if out[start..].contains(['\n', '\t']) {
                let fixed = out[start..].replace(['\n', '\t'], " ");
                out.truncate(start);
                out.push_str(&fixed);
            }
        } else {
            push_newlines_normalized(seg, out);
        }
    };
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        push_raw(&rest[..i], out);
        rest = &rest[i + 1..];
        let end = rest.find(';').ok_or("thiếu ';' sau '&'")?;
        let ent = &rest[..end];
        let c = match ent {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = if let Some(h) = ent.strip_prefix("#x").or(ent.strip_prefix("#X")) {
                    u32::from_str_radix(h, 16).ok()
                } else if let Some(d) = ent.strip_prefix('#') {
                    d.parse().ok()
                } else {
                    None
                };
                code.and_then(char::from_u32)
                    .ok_or_else(|| format!("thực thể không hỗ trợ: &{ent};"))?
            }
        };
        out.push(c);
        rest = &rest[end + 1..];
    }
    push_raw(rest, out);
    Ok(())
}

// --- Đọc: cây phần tử → Collection -------------------------------------------------------

pub fn read(text: &str) -> Result<Imported, ExchangeError> {
    let root = Parser { s: text, pos: 0 }
        .document()
        .map_err(|(pos, msg)| ExchangeError::Xml {
            line: text[..pos.min(text.len())].matches('\n').count() + 1,
            msg,
        })?;
    let mut warnings = Vec::new();
    let col = to_collection(root, &mut warnings)?;
    Ok(Imported {
        collection: col,
        warnings,
    })
}

fn bad(msg: impl Into<String>) -> ExchangeError {
    ExchangeError::Xml {
        line: 0,
        msg: msg.into(),
    }
}

fn parse_bool(v: Option<&str>, default: bool, what: &str) -> Result<bool, ExchangeError> {
    match v.map(str::trim) {
        None => Ok(default),
        Some("true" | "1") => Ok(true),
        Some("false" | "0") => Ok(false),
        Some(o) => Err(bad(format!("{what}=\"{o}\" phải là true/false"))),
    }
}

fn to_collection(
    mut root: Element,
    warnings: &mut Vec<String>,
) -> Result<Collection, ExchangeError> {
    if root.name != "collection" {
        return Err(bad(format!(
            "phần tử gốc phải là <collection>, gặp <{}>",
            root.name
        )));
    }
    if let Some(v) = root.attr("version") {
        let v: u32 = v
            .trim()
            .parse()
            .map_err(|_| bad(format!("version=\"{v}\" không phải số")))?;
        if v != FORMAT_VERSION {
            return Err(CollectionError::UnsupportedVersion(v).into());
        }
    }
    let mut col = Collection::new(
        root.take_attr("name")
            .unwrap_or_else(|| "Collection".into()),
    );
    col.active_env = root.take_attr("active-env");
    let mut next = 1;
    for child in std::mem::take(&mut root.children) {
        match child.name.as_str() {
            "environment" => col.environments.push(to_env(child)?),
            "folder" | "request" => col.items.push(to_item(child, &mut next, warnings)?),
            other => warnings.push(format!("bỏ qua <{other}> không hỗ trợ")),
        }
    }
    if let Some(a) = &col.active_env
        && col.environment(a).is_none()
    {
        warnings.push(format!(
            "môi trường đang dùng '{a}' không có trong file: bỏ chọn"
        ));
        col.active_env = None;
    }
    col.validate()?;
    Ok(col)
}

fn to_env(mut el: Element) -> Result<Environment, ExchangeError> {
    let name = el
        .take_attr("name")
        .ok_or_else(|| bad("<environment> thiếu name"))?;
    let mut env = Environment::new(name);
    for mut v in std::mem::take(&mut el.children) {
        if v.name != "variable" {
            continue;
        }
        let enabled = parse_bool(v.attr("enabled"), true, "enabled")?;
        let name = v
            .take_attr("name")
            .ok_or_else(|| bad("<variable> thiếu name"))?;
        env.variables.push(Variable {
            name,
            value: v.text,
            enabled,
        });
    }
    Ok(env)
}

fn to_item(
    mut el: Element,
    next: &mut u64,
    warnings: &mut Vec<String>,
) -> Result<Item, ExchangeError> {
    let id = *next;
    *next += 1;
    let tag = el.name.clone();
    let name = el
        .take_attr("name")
        .ok_or_else(|| bad(format!("<{tag}> thiếu name")))?;
    if el.name == "folder" {
        let mut items = Vec::new();
        for c in std::mem::take(&mut el.children) {
            match c.name.as_str() {
                "folder" | "request" => items.push(to_item(c, next, warnings)?),
                other => warnings.push(format!("bỏ qua <{other}> trong thư mục '{name}'")),
            }
        }
        return Ok(Item::Folder(Folder { id, name, items }));
    }

    let mut spec = RequestSpec::default();
    if let Some(m) = el.take_attr("method") {
        spec.method = m;
    }
    if let Some(t) = el.attr("timeout-ms") {
        spec.timeout_ms = Some(
            t.trim()
                .parse()
                .map_err(|_| bad(format!("timeout-ms=\"{t}\" không phải số")))?,
        );
    }
    if let Some(k) = el.attr("body-kind") {
        spec.body_kind = Some(
            parse_kind(k.trim()).ok_or_else(|| bad(format!("body-kind=\"{k}\" không hợp lệ")))?,
        );
    }
    for mut c in std::mem::take(&mut el.children) {
        match c.name.as_str() {
            "url" => spec.url = c.text,
            "header" => {
                let n = c
                    .take_attr("name")
                    .ok_or_else(|| bad("<header> thiếu name"))?;
                spec.headers.push(Header::new(n, c.text));
            }
            "auth" => match c.attr("type").unwrap_or("bearer") {
                "bearer" => spec.auth = Some(Auth::Bearer { token: c.text }),
                other => warnings.push(format!("'{name}': bỏ qua auth kiểu '{other}'")),
            },
            "body" => spec.body = Some(c.text),
            "field" => {
                let file = parse_bool(c.attr("file"), false, "file")?;
                let enabled = parse_bool(c.attr("enabled"), true, "enabled")?;
                let n = c
                    .take_attr("name")
                    .ok_or_else(|| bad("<field> thiếu name"))?;
                spec.form.push(FormField {
                    name: n,
                    value: c.text,
                    file,
                    enabled,
                });
            }
            "socketio" => {
                let mut io = SocketIoSpec {
                    ack: parse_bool(c.attr("ack"), false, "ack")?,
                    ..Default::default()
                };
                for f in std::mem::take(&mut c.children) {
                    let slot = match f.name.as_str() {
                        "path" => &mut io.path,
                        "namespace" => &mut io.namespace,
                        "auth" => &mut io.auth,
                        "event" => &mut io.event,
                        "arg" => {
                            let kind = match f.attr("type").unwrap_or("text") {
                                "json" => SioArgKind::Json,
                                "text" => SioArgKind::Text,
                                t => return Err(bad(format!("<arg type=\"{t}\"> không hợp lệ"))),
                            };
                            io.args.push(SioArg {
                                kind,
                                value: f.text,
                            });
                            continue;
                        }
                        "listen" => {
                            let enabled = parse_bool(f.attr("enabled"), true, "enabled")?;
                            io.listen.push(SioListen {
                                name: f.text,
                                enabled,
                            });
                            continue;
                        }
                        other => {
                            warnings.push(format!("'{name}': bỏ qua <socketio><{other}>"));
                            continue;
                        }
                    };
                    *slot = f.text;
                }
                spec.socketio = Some(Box::new(io));
            }
            other => warnings.push(format!("'{name}': bỏ qua <{other}>")),
        }
    }
    Ok(Item::Request(SavedRequest { id, name, spec }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> PResult<Element> {
        Parser { s, pos: 0 }.document()
    }

    #[test]
    fn parses_cdata_comments_entities_and_normalizes_newlines() {
        let el = parse(
            "<?xml version=\"1.0\"?>\n<!-- c --><a x='1 &amp; 2' y=\"a\nb\">t&lt;&#x1F600;\r\n<![CDATA[<raw>&]]><!-- z --></a>\n",
        )
        .unwrap();
        assert_eq!(el.attr("x"), Some("1 & 2"));
        assert_eq!(el.attr("y"), Some("a b"));
        assert_eq!(el.text, "t<😀\n<raw>&");
    }

    #[test]
    fn rejects_broken_xml() {
        for bad in [
            "<a>",
            "<a></b>",
            "<a x=1/>",
            "<a>&nope;</a>",
            "<a/><b/>",
            "",
            "<a x='1' x='2'/>",
        ] {
            assert!(parse(bad).is_err(), "{bad:?} phải lỗi");
        }
        let deep = "<a>".repeat(MAX_DEPTH + 5);
        assert!(parse(&deep).is_err());
    }

    #[test]
    fn escape_round_trips_control_chars() {
        let s = "a\r\nb\t\"<&>\u{1}";
        let mut text = String::new();
        escape(&mut text, s, false);
        let mut attr = String::new();
        escape(&mut attr, s, true);
        let el = parse(&format!("<a v=\"{attr}\">{text}</a>")).unwrap();
        assert_eq!(el.text, s);
        assert_eq!(el.attr("v"), Some(s));
    }
}
