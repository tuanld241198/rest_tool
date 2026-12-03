//! Chuyển `RequestSpec` ↔ lệnh curl.
//!
//! - [`to_curl`] xuất lệnh một dòng kiểu bash (nháy đơn), chạy được với curl thật.
//! - [`parse_curl`] đọc lệnh curl kiểu bash (Postman, Firefox, Chrome "Copy as cURL (bash)")
//!   hoặc kiểu cmd của Chrome trên Windows, và mô phỏng cách curl dựng request.
//!   Cờ không hỗ trợ không làm hỏng việc đọc mà được trả về trong `warnings`.

use thiserror::Error;

use crate::model::{Auth, BodyKind, FormField, Header, RequestSpec};
use crate::prepare::Payload;

/// Kết quả đọc một lệnh curl.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCurl {
    pub spec: RequestSpec,
    /// Những phần của lệnh bị bỏ qua hoặc chưa hỗ trợ.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CurlError {
    #[error("không phải lệnh curl")]
    NotCurl,
    #[error("lệnh curl không có URL")]
    MissingUrl,
    #[error("dấu nháy chưa được đóng")]
    UnterminatedQuote,
    #[error("cờ {0} thiếu giá trị")]
    MissingValue(String),
    #[error("giá trị không hợp lệ cho {flag}: {value}")]
    InvalidValue { flag: String, value: String },
}

// ---------------------------------------------------------------------------
// Xuất
// ---------------------------------------------------------------------------

/// Xuất request thành lệnh curl một dòng, quote kiểu bash.
pub fn to_curl(spec: &RequestSpec) -> String {
    let method = spec.method.trim().to_ascii_uppercase();
    // Xuất đúng những gì sẽ gửi: header tự động (Authorization, Content-Type) và body theo kiểu.
    let payload = crate::prepare::payload(spec);
    let has_body = !matches!(payload, Payload::None);
    let mut parts = vec!["curl".to_string()];

    if method == "HEAD" && !has_body {
        // `-X HEAD` làm curl chờ body mãi; `-I` mới đúng.
        parts.push("-I".into());
    } else {
        let default = if has_body { "POST" } else { "GET" };
        if method != default {
            parts.push("-X".into());
            parts.push(quote_if_needed(&method));
        }
    }

    parts.push(quote(&spec.url));

    for h in crate::prepare::final_headers(spec) {
        parts.push("-H".into());
        // `-H 'X:'` trong curl nghĩa là xoá header; header rỗng phải viết `X;`.
        let raw = if h.value.is_empty() {
            format!("{};", h.name)
        } else {
            format!("{}: {}", h.name, h.value)
        };
        parts.push(quote(&raw));
    }

    match payload {
        Payload::None => {}
        Payload::Raw(body) => {
            // --data-raw: không coi `@` ở đầu là tên file.
            parts.push("--data-raw".into());
            parts.push(quote(&body));
        }
        Payload::Multipart(fields) => {
            for f in fields {
                if f.file {
                    parts.push("-F".into());
                    parts.push(quote(&format!("{}=@{}", f.name, f.value)));
                } else {
                    // --form-string: giá trị gửi nguyên văn (không hiểu `@`, `<`, `;type=`).
                    parts.push("--form-string".into());
                    parts.push(quote(&format!("{}={}", f.name, f.value)));
                }
            }
        }
    }

    if let Some(ms) = spec.timeout_ms {
        parts.push("--max-time".into());
        parts.push(format_seconds(ms));
    }

    parts.join(" ")
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn quote_if_needed(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    {
        s.to_string()
    } else {
        quote(s)
    }
}

fn format_seconds(ms: u64) -> String {
    let (secs, frac) = (ms / 1000, ms % 1000);
    if frac == 0 {
        secs.to_string()
    } else {
        format!("{secs}.{frac:03}")
            .trim_end_matches('0')
            .to_string()
    }
}

// ---------------------------------------------------------------------------
// Đọc
// ---------------------------------------------------------------------------

/// Đọc một lệnh curl thành request.
pub fn parse_curl(input: &str) -> Result<ParsedCurl, CurlError> {
    let text = input.trim();
    let tokens = if looks_like_cmd(text) {
        cmd_tokenize(text)?
    } else {
        bash_tokenize(text)?
    };

    let mut iter = tokens.into_iter();
    match iter.next() {
        Some(first) if is_curl_program(&first) => {}
        _ => return Err(CurlError::NotCurl),
    }

    let mut b = Builder::default();
    let rest: Vec<String> = iter.collect();
    let mut i = 0;
    while i < rest.len() {
        let tok = &rest[i];
        i += 1;
        if let Some(long) = tok.strip_prefix("--").filter(|s| !s.is_empty()) {
            let value = if takes_value(long) {
                let v = rest
                    .get(i)
                    .cloned()
                    .ok_or_else(|| CurlError::MissingValue(format!("--{long}")))?;
                i += 1;
                Some(v)
            } else {
                None
            };
            b.apply(long, value)?;
        } else if tok.len() > 1 && tok.starts_with('-') {
            // Cụm cờ ngắn: `-sSL`, `-XPOST`, `-H` + giá trị ở token sau.
            let cluster: Vec<char> = tok[1..].chars().collect();
            let mut j = 0;
            while j < cluster.len() {
                let c = cluster[j];
                j += 1;
                let Some(long) = short_to_long(c) else {
                    b.warn(format!("bỏ qua cờ không biết -{c}"));
                    continue;
                };
                if takes_value(long) {
                    let attached: String = cluster[j..].iter().collect();
                    let value = if !attached.is_empty() {
                        attached
                    } else {
                        let v = rest
                            .get(i)
                            .cloned()
                            .ok_or_else(|| CurlError::MissingValue(format!("-{c}")))?;
                        i += 1;
                        v
                    };
                    b.apply(long, Some(value))?;
                    break;
                }
                b.apply(long, None)?;
            }
        } else {
            b.set_url(tok.clone());
        }
    }

    b.finish()
}

fn is_curl_program(tok: &str) -> bool {
    let name = tok.rsplit(['/', '\\']).next().unwrap_or(tok);
    name.eq_ignore_ascii_case("curl") || name.eq_ignore_ascii_case("curl.exe")
}

fn short_to_long(c: char) -> Option<&'static str> {
    Some(match c {
        'X' => "request",
        'H' => "header",
        'd' => "data",
        'u' => "user",
        'A' => "user-agent",
        'e' => "referer",
        'b' => "cookie",
        'm' => "max-time",
        'G' => "get",
        'I' => "head",
        'k' => "insecure",
        'F' => "form",
        'x' => "proxy",
        'o' => "output",
        'w' => "write-out",
        'T' => "upload-file",
        'c' => "cookie-jar",
        'E' => "cert",
        's' => "silent",
        'S' => "show-error",
        'L' => "location",
        'v' => "verbose",
        'i' => "include",
        'f' => "fail",
        'g' => "globoff",
        'N' => "no-buffer",
        '#' => "progress-bar",
        _ => return None,
    })
}

/// Cờ dài nào lấy giá trị ở token tiếp theo.
fn takes_value(long: &str) -> bool {
    matches!(
        long,
        "request"
            | "header"
            | "data"
            | "data-ascii"
            | "data-binary"
            | "data-raw"
            | "data-urlencode"
            | "json"
            | "user"
            | "user-agent"
            | "referer"
            | "cookie"
            | "url"
            | "max-time"
            | "form"
            | "form-string"
            | "proxy"
            | "output"
            | "write-out"
            | "upload-file"
            | "cookie-jar"
            | "cert"
            | "key"
            | "cacert"
            | "connect-timeout"
            | "retry"
            | "resolve"
            | "max-redirs"
            | "limit-rate"
            | "proxy-user"
            | "oauth2-bearer"
    )
}

/// Cờ không ảnh hưởng tới request; bỏ qua không cần cảnh báo.
fn is_harmless(long: &str) -> bool {
    matches!(
        long,
        "silent"
            | "show-error"
            | "location"
            | "verbose"
            | "include"
            | "compressed"
            | "fail"
            | "globoff"
            | "no-buffer"
            | "progress-bar"
            | "http1.1"
            | "http2"
            | "http2-prior-knowledge"
            | "no-progress-meter"
    )
}

#[derive(Default)]
struct Builder {
    method: Option<String>,
    url: Option<String>,
    headers: Vec<Header>,
    data: Vec<String>,
    json: bool,
    get: bool,
    head: bool,
    timeout_ms: Option<u64>,
    warnings: Vec<String>,
    auth: Option<Auth>,
    form: Vec<FormField>,
}

impl Builder {
    fn warn(&mut self, msg: String) {
        self.warnings.push(msg);
    }

    /// Bearer token từ `-H 'Authorization: Bearer …'` hoặc `--oauth2-bearer`: đưa vào tab Auth.
    fn set_bearer(&mut self, token: &str) {
        if self.auth.is_some() {
            self.warn("có nhiều Bearer token, chỉ dùng token đầu tiên".into());
        } else {
            self.auth = Some(Auth::Bearer {
                token: token.trim().to_string(),
            });
        }
    }

    /// `-F 'tên=giá trị'`, `-F 'tên=@đường/dẫn;type=…'`; `--form-string` giữ nguyên giá trị.
    fn add_form(&mut self, raw: &str, literal: bool) {
        let Some((name, value)) = raw.split_once('=') else {
            self.warn(format!("-F thiếu dấu '=': {raw}, bỏ qua"));
            return;
        };
        if literal {
            self.form.push(FormField::text(name, value));
            return;
        }
        // Bỏ các tuỳ chọn kèm theo của curl: `;type=…`, `;filename=…`, `;headers=…`.
        let cut = [";type=", ";filename=", ";headers=", ";encoder="]
            .iter()
            .filter_map(|k| value.find(k))
            .min()
            .unwrap_or(value.len());
        let value = &value[..cut];
        if let Some(path) = value.strip_prefix('@') {
            self.form.push(FormField::file(name, path));
        } else if value.starts_with('<') {
            self.warn(format!(
                "chưa hỗ trợ đọc nội dung phần multipart từ file (-F {raw}), bỏ qua"
            ));
        } else {
            self.form.push(FormField::text(name, value));
        }
    }

    fn set_url(&mut self, url: String) {
        if self.url.is_some() {
            self.warn(format!(
                "có nhiều URL, chỉ dùng URL đầu tiên (bỏ qua {url})"
            ));
        } else {
            self.url = Some(url);
        }
    }

    fn apply(&mut self, long: &str, value: Option<String>) -> Result<(), CurlError> {
        let v = value.unwrap_or_default();
        match long {
            "request" => self.method = Some(v),
            "header" => self.add_header_raw(&v),
            "data" | "data-ascii" | "data-binary" => {
                if v.starts_with('@') {
                    self.warn(format!("không đọc được dữ liệu từ file ({v}), bỏ qua"));
                } else {
                    self.data.push(v);
                }
            }
            "data-raw" => self.data.push(v),
            "data-urlencode" => self.add_urlencoded(&v),
            "json" => {
                if v.starts_with('@') {
                    self.warn(format!("không đọc được dữ liệu từ file ({v}), bỏ qua"));
                } else {
                    self.data.push(v);
                }
                self.json = true;
            }
            "get" => self.get = true,
            "head" => self.head = true,
            "user" => {
                if !v.contains(':') {
                    self.warn(format!("-u {v} không có mật khẩu, dùng mật khẩu rỗng"));
                }
                let creds = if v.contains(':') { v } else { format!("{v}:") };
                self.headers.push(Header::new(
                    "Authorization",
                    format!("Basic {}", base64(creds.as_bytes())),
                ));
            }
            "oauth2-bearer" => self.set_bearer(&v),
            "user-agent" => self.headers.push(Header::new("User-Agent", v)),
            "referer" => self.headers.push(Header::new("Referer", v)),
            "cookie" => {
                if v.contains('=') {
                    self.headers.push(Header::new("Cookie", v));
                } else {
                    self.warn(format!("không đọc được cookie từ file ({v}), bỏ qua"));
                }
            }
            "url" => self.set_url(v),
            "max-time" => {
                let secs: f64 = v.trim().parse().map_err(|_| CurlError::InvalidValue {
                    flag: "--max-time".into(),
                    value: v.clone(),
                })?;
                if !secs.is_finite() || secs < 0.0 {
                    return Err(CurlError::InvalidValue {
                        flag: "--max-time".into(),
                        value: v,
                    });
                }
                self.timeout_ms = Some((secs * 1000.0).round() as u64);
            }
            "insecure" => self.warn("chưa hỗ trợ -k/--insecure (bỏ qua kiểm tra TLS)".into()),
            "form" => self.add_form(&v, false),
            "form-string" => self.add_form(&v, true),
            other if is_harmless(other) => {}
            other if takes_value(other) => self.warn(format!("bỏ qua --{other} {v}")),
            other => self.warn(format!("bỏ qua cờ không biết --{other}")),
        }
        Ok(())
    }

    fn add_header_raw(&mut self, raw: &str) {
        if raw.starts_with('@') {
            self.warn(format!("không đọc được header từ file ({raw}), bỏ qua"));
            return;
        }
        if let Some((name, value)) = raw.split_once(':') {
            let (name, value) = (name.trim(), value.trim());
            if name.is_empty() {
                self.warn(format!("header không có tên: {raw}"));
            } else if value.is_empty() {
                self.warn(format!(
                    "header '{name}:' trong curl nghĩa là xoá header mặc định, bỏ qua"
                ));
            } else if name.eq_ignore_ascii_case("authorization")
                && value.len() > 7
                && value[..7].eq_ignore_ascii_case("bearer ")
            {
                // Curl đã có token: dùng token đó cho tab Auth (không giữ thêm header trùng).
                self.set_bearer(&value[7..]);
            } else {
                self.headers.push(Header::new(name, value));
            }
        } else if let Some(name) = raw.trim().strip_suffix(';') {
            // `X;` là cách curl gửi header có giá trị rỗng.
            let name = name.trim();
            if name.is_empty() {
                self.warn(format!("header không có tên: {raw}"));
            } else {
                self.headers.push(Header::new(name, ""));
            }
        } else {
            self.warn(format!("header không hợp lệ: {raw}"));
        }
    }

    fn add_urlencoded(&mut self, v: &str) {
        // Các dạng: `nội dung`, `=nội dung`, `tên=nội dung`, `@file`, `tên@file`.
        if let Some(pos) = v.find(['=', '@']) {
            let (name, rest) = v.split_at(pos);
            if rest.starts_with('@') {
                self.warn(format!("không đọc được dữ liệu từ file ({v}), bỏ qua"));
                return;
            }
            let content = &rest[1..];
            if name.is_empty() {
                self.data.push(percent_encode(content));
            } else {
                self.data
                    .push(format!("{name}={}", percent_encode(content)));
            }
        } else {
            self.data.push(percent_encode(v));
        }
    }

    fn has_header(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case(name))
    }

    fn finish(mut self) -> Result<ParsedCurl, CurlError> {
        let mut url = self.url.take().ok_or(CurlError::MissingUrl)?;
        // URL bắt đầu bằng biến (`{{base_url}}/x`) đã có scheme trong giá trị biến.
        if !url.contains("://") && !url.starts_with("{{") {
            url = format!("http://{url}");
        }

        let mut body = if self.data.is_empty() {
            None
        } else {
            Some(self.data.join("&"))
        };

        let mut body_kind = None;
        if !self.form.is_empty() {
            if body.take().is_some() {
                self.warn("curl không cho dùng -d cùng -F; dùng phần -F (multipart)".into());
            }
            body_kind = Some(BodyKind::Multipart);
        } else if self.json && body.is_some() {
            body_kind = Some(BodyKind::Json);
        }

        if self.get
            && let Some(q) = body.take()
        {
            let sep = if url.contains('?') { '&' } else { '?' };
            url = format!("{url}{sep}{q}");
        }

        if body.is_some() {
            if self.json {
                if !self.has_header("content-type") {
                    self.headers
                        .push(Header::new("Content-Type", "application/json"));
                }
                if !self.has_header("accept") {
                    self.headers.push(Header::new("Accept", "application/json"));
                }
            } else if !self.has_header("content-type") {
                self.headers.push(Header::new(
                    "Content-Type",
                    "application/x-www-form-urlencoded",
                ));
            }
        }

        let method = match self.method.take() {
            Some(m) => m,
            None if self.head => "HEAD".into(),
            None if body.is_some() || !self.form.is_empty() => "POST".into(),
            None => "GET".into(),
        };

        Ok(ParsedCurl {
            spec: RequestSpec {
                method,
                url,
                headers: self.headers,
                body,
                timeout_ms: self.timeout_ms,
                auth: self.auth,
                body_kind,
                form: self.form,
                socketio: None,
                disabled: None,
            },
            warnings: self.warnings,
        })
    }
}

// ---------------------------------------------------------------------------
// Tách token
// ---------------------------------------------------------------------------

/// Lệnh "Copy as cURL (cmd)" của Chrome dùng `^` để escape và xuống dòng.
fn looks_like_cmd(text: &str) -> bool {
    text.contains("^\"") || text.contains("^\n") || text.contains("^\r\n")
}

/// Tách token theo quy tắc bash: nháy đơn, nháy kép, `$'...'`, `\` và `\` xuống dòng.
pub(crate) fn bash_tokenize(s: &str) -> Result<Vec<String>, CurlError> {
    let chars: Vec<char> = s.chars().collect();
    let mut tokens = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut in_token = false;
    let mut i = 0;

    let push_char = |buf: &mut Vec<u8>, c: char| {
        let mut tmp = [0u8; 4];
        buf.extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
    };

    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' | '\n' | '\r' => {
                if in_token {
                    tokens.push(String::from_utf8_lossy(&cur).into_owned());
                    cur.clear();
                    in_token = false;
                }
                i += 1;
            }
            '\\' => match chars.get(i + 1) {
                Some('\n') => i += 2,
                Some('\r') if chars.get(i + 2) == Some(&'\n') => i += 3,
                Some(&n) => {
                    push_char(&mut cur, n);
                    in_token = true;
                    i += 2;
                }
                None => i += 1,
            },
            '\'' => {
                in_token = true;
                i += 1;
                loop {
                    match chars.get(i) {
                        None => return Err(CurlError::UnterminatedQuote),
                        Some('\'') => {
                            i += 1;
                            break;
                        }
                        Some(&ch) => {
                            push_char(&mut cur, ch);
                            i += 1;
                        }
                    }
                }
            }
            '$' if chars.get(i + 1) == Some(&'\'') => {
                in_token = true;
                i += 2;
                i = read_ansi_c(&chars, i, &mut cur)?;
            }
            '"' => {
                in_token = true;
                i += 1;
                loop {
                    match chars.get(i) {
                        None => return Err(CurlError::UnterminatedQuote),
                        Some('"') => {
                            i += 1;
                            break;
                        }
                        Some('\\') => match chars.get(i + 1) {
                            Some('\n') => i += 2,
                            Some(&n @ ('"' | '\\' | '$' | '`')) => {
                                push_char(&mut cur, n);
                                i += 2;
                            }
                            _ => {
                                push_char(&mut cur, '\\');
                                i += 1;
                            }
                        },
                        Some(&ch) => {
                            push_char(&mut cur, ch);
                            i += 1;
                        }
                    }
                }
            }
            _ => {
                push_char(&mut cur, c);
                in_token = true;
                i += 1;
            }
        }
    }
    if in_token {
        tokens.push(String::from_utf8_lossy(&cur).into_owned());
    }
    Ok(tokens)
}

/// Đọc nội dung `$'...'` (đã qua `$'`), trả về vị trí sau dấu `'` đóng.
fn read_ansi_c(chars: &[char], mut i: usize, out: &mut Vec<u8>) -> Result<usize, CurlError> {
    let push_char = |buf: &mut Vec<u8>, c: char| {
        let mut tmp = [0u8; 4];
        buf.extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
    };
    loop {
        match chars.get(i) {
            None => return Err(CurlError::UnterminatedQuote),
            Some('\'') => return Ok(i + 1),
            Some('\\') => {
                let Some(&e) = chars.get(i + 1) else {
                    return Err(CurlError::UnterminatedQuote);
                };
                i += 2;
                match e {
                    'n' => out.push(b'\n'),
                    't' => out.push(b'\t'),
                    'r' => out.push(b'\r'),
                    'a' => out.push(0x07),
                    'b' => out.push(0x08),
                    'e' | 'E' => out.push(0x1b),
                    'f' => out.push(0x0c),
                    'v' => out.push(0x0b),
                    '\\' | '\'' | '"' | '?' => out.push(e as u8),
                    'x' => {
                        let (v, used) = read_hex(chars, i, 2);
                        if used == 0 {
                            out.extend_from_slice(b"\\x");
                        } else {
                            out.push(v as u8);
                            i += used;
                        }
                    }
                    'u' | 'U' => {
                        let max = if e == 'u' { 4 } else { 8 };
                        let (v, used) = read_hex(chars, i, max);
                        match char::from_u32(v).filter(|_| used > 0) {
                            Some(ch) => {
                                push_char(out, ch);
                                i += used;
                            }
                            None => {
                                out.push(b'\\');
                                push_char(out, e);
                            }
                        }
                    }
                    '0'..='7' => {
                        let mut v = e.to_digit(8).unwrap_or(0);
                        let mut used = 0;
                        while used < 2 {
                            match chars.get(i).and_then(|c| c.to_digit(8)) {
                                Some(d) => {
                                    v = v * 8 + d;
                                    i += 1;
                                    used += 1;
                                }
                                None => break,
                            }
                        }
                        out.push((v & 0xff) as u8);
                    }
                    other => {
                        out.push(b'\\');
                        push_char(out, other);
                    }
                }
            }
            Some(&ch) => {
                push_char(out, ch);
                i += 1;
            }
        }
    }
}

fn read_hex(chars: &[char], start: usize, max: usize) -> (u32, usize) {
    let mut v = 0u32;
    let mut used = 0;
    while used < max {
        match chars.get(start + used).and_then(|c| c.to_digit(16)) {
            Some(d) => {
                v = v * 16 + d;
                used += 1;
            }
            None => break,
        }
    }
    (v, used)
}

/// Tách token kiểu cmd của Windows: bỏ lớp escape `^` của cmd, rồi tách theo quy tắc
/// argv của C runtime (nháy kép, `\"`, `""`).
fn cmd_tokenize(s: &str) -> Result<Vec<String>, CurlError> {
    let mut unescaped = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '^' {
            match chars.next() {
                Some('\r') => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                }
                Some('\n') => {}
                Some(n) => unescaped.push(n),
                None => {}
            }
        } else {
            unescaped.push(c);
        }
    }

    let chars: Vec<char> = unescaped.chars().collect();
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut in_quotes = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' => {
                let mut n = 0;
                while chars.get(i + n) == Some(&'\\') {
                    n += 1;
                }
                if chars.get(i + n) == Some(&'"') {
                    cur.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        cur.push('"');
                        i += n + 1;
                    } else {
                        i += n;
                    }
                } else {
                    cur.extend(std::iter::repeat_n('\\', n));
                    i += n;
                }
                in_token = true;
            }
            '"' => {
                in_token = true;
                if in_quotes && chars.get(i + 1) == Some(&'"') {
                    cur.push('"');
                    i += 2;
                } else {
                    in_quotes = !in_quotes;
                    i += 1;
                }
            }
            ' ' | '\t' | '\n' | '\r' if !in_quotes => {
                if in_token {
                    tokens.push(std::mem::take(&mut cur));
                    in_token = false;
                }
                i += 1;
            }
            _ => {
                cur.push(c);
                in_token = true;
                i += 1;
            }
        }
    }
    if in_quotes {
        return Err(CurlError::UnterminatedQuote);
    }
    if in_token {
        tokens.push(cur);
    }
    Ok(tokens)
}

/// Tách lệnh curl kiểu bash thành danh sách đối số (dùng trong test để chạy curl thật).
pub fn split_bash_args(command: &str) -> Result<Vec<String>, CurlError> {
    bash_tokenize(command)
}

// ---------------------------------------------------------------------------
// Mã hoá nhỏ, tự viết để core không thêm dependency
// ---------------------------------------------------------------------------

fn base64(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Percent-encode như `curl --data-urlencode`: giữ nguyên `A-Z a-z 0-9 - . _ ~`.
pub(crate) fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (input, want) in cases {
            assert_eq!(base64(input.as_bytes()), want, "input {input:?}");
        }
    }

    #[test]
    fn percent_encode_keeps_unreserved() {
        assert_eq!(percent_encode("a b&c=d~-._"), "a%20b%26c%3Dd~-._");
        assert_eq!(percent_encode("đ"), "%C4%91");
    }

    #[test]
    fn format_seconds_trims_zeros() {
        assert_eq!(format_seconds(2000), "2");
        assert_eq!(format_seconds(1500), "1.5");
        assert_eq!(format_seconds(1234), "1.234");
        assert_eq!(format_seconds(5), "0.005");
    }
}
