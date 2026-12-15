//! JSON cho giao diện: tách token để tô màu, và định dạng đẹp (re-indent).
//!
//! Tự viết thay vì dùng `serde_json::Value` vì `Value` sắp xếp lại key theo thứ tự chữ cái và có thể
//! làm mất độ chính xác của số lớn. Ở đây mọi giá trị (chuỗi, số) được giữ nguyên từng byte; chỉ
//! khoảng trắng giữa các token thay đổi. Tokenizer chịu được JSON dở dang/bị cắt (không panic).

/// Loại token để tô màu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Key,
    Str,
    Num,
    /// true / false / null
    Lit,
    Punct,
    /// Comment dòng `//` tới cuối dòng (task 026: Ctrl+/ trong body request).
    Comment,
    /// Khoảng trắng hoặc ký tự lạ.
    Other,
}

/// Như `tokenize`, nhưng `in_str` = `text` bắt đầu ở giữa một chuỗi (phần xuống dòng của chuỗi dài):
/// đoạn tới dấu `"` đóng (hoặc hết `text`) là phần tiếp của chuỗi, phần còn lại tách như thường.
/// Phần tiếp là key nếu sau dấu đóng là `:`; chưa thấy dấu đóng thì coi là giá trị chuỗi.
pub fn tokenize_from(text: &str, in_str: bool, mut f: impl FnMut(usize, usize, Kind)) {
    if !in_str {
        return tokenize(text, f);
    }
    let b = text.as_bytes();
    let n = b.len();
    let mut i = 0;
    let mut closed = false;
    while i < n {
        match b[i] {
            b'\\' => i += 2,
            b'"' => {
                i += 1;
                closed = true;
                break;
            }
            _ => i += 1,
        }
    }
    let i = i.min(n);
    let mut j = i;
    while j < n && b[j].is_ascii_whitespace() {
        j += 1;
    }
    let kind = if closed && j < n && b[j] == b':' {
        Kind::Key
    } else {
        Kind::Str
    };
    if i > 0 {
        f(0, i, kind);
    }
    tokenize(&text[i..], |s, e, k| f(s + i, e + i, k));
}

/// Duyệt `text` và gọi `f(start, end, kind)` cho từng đoạn liên tiếp, phủ kín toàn bộ `text`.
pub fn tokenize(text: &str, mut f: impl FnMut(usize, usize, Kind)) {
    let b = text.as_bytes();
    let n = b.len();
    let mut i = 0;
    while i < n {
        let start = i;
        let c = b[i];
        let kind = match c {
            b'"' => {
                i += 1;
                while i < n {
                    match b[i] {
                        b'\\' => i += 2,
                        b'"' => {
                            i += 1;
                            break;
                        }
                        _ => i += 1,
                    }
                }
                i = i.min(n);
                // Là key nếu ký tự không trắng kế tiếp là ':'.
                let mut j = i;
                while j < n && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < n && b[j] == b':' {
                    Kind::Key
                } else {
                    Kind::Str
                }
            }
            b'-' | b'0'..=b'9' => {
                i += 1;
                while i < n && matches!(b[i], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') {
                    i += 1;
                }
                Kind::Num
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < n && b[i] != b'\n' {
                    i += 1;
                }
                Kind::Comment
            }
            b'{' | b'}' | b'[' | b']' | b',' | b':' => {
                i += 1;
                Kind::Punct
            }
            b'a'..=b'z' => {
                while i < n && b[i].is_ascii_alphabetic() {
                    i += 1;
                }
                if matches!(&text[start..i], "true" | "false" | "null") {
                    Kind::Lit
                } else {
                    Kind::Other
                }
            }
            _ => {
                // Gom khoảng trắng / ký tự lạ tới token kế tiếp; luôn dừng ở ranh giới ký tự UTF-8.
                i += 1;
                while i < n
                    && !matches!(
                        b[i],
                        b'"' | b'-' | b'0'..=b'9' | b'{' | b'}' | b'[' | b']' | b',' | b':' | b'a'..=b'z' | b'/'
                    )
                {
                    i += 1;
                }
                Kind::Other
            }
        };
        f(start, i, kind);
    }
}

/// Ctrl+/ (task 026): bật/tắt comment `// ` cho các dòng chứa vùng chọn `[a, b]` (chỉ số ký tự, thứ
/// tự bất kỳ). Mọi dòng có chữ đã comment → bỏ `//` (và một dấu cách sau nó); không thì thêm `// `
/// ở cột thụt lề nhỏ nhất. Dòng trống không đổi. Vùng chọn kết thúc ở đầu dòng thì không tính dòng đó.
/// Trả văn bản mới và (a, b) mới (chỉ số ký tự) để giữ vùng chọn trên cùng các dòng.
pub fn toggle_line_comment(text: &str, a: usize, b: usize) -> (String, usize, usize) {
    let byte_at = |ci: usize| text.char_indices().nth(ci).map_or(text.len(), |(i, _)| i);
    let (ba, bb) = (byte_at(a), byte_at(b));
    let (s, e) = (ba.min(bb), ba.max(bb));
    let first = text[..s].rfind('\n').map_or(0, |i| i + 1);
    let e_line = if e > s && e > first && text.as_bytes()[e - 1] == b'\n' {
        e - 1
    } else {
        e
    };
    let last = text[e_line..].find('\n').map_or(text.len(), |i| e_line + i);

    // Các dòng [first, last]: (vị trí đầu dòng, dòng).
    let mut lines = Vec::new();
    let mut at = first;
    for line in text[first..last].split('\n') {
        lines.push((at, line));
        at += line.len() + 1;
    }
    let indent = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
    let filled = || lines.iter().filter(|(_, l)| !l.trim().is_empty());
    let uncomment = filled().count() > 0 && filled().all(|(_, l)| l.trim_start().starts_with("//"));
    let col = filled().map(|(_, l)| indent(l)).min().unwrap_or(0);

    // Sửa đổi: (vị trí byte trong `text`, số byte bỏ, chuỗi chèn).
    let mut edits: Vec<(usize, usize, &str)> = Vec::new();
    for &(pos, l) in filled() {
        if uncomment {
            let i = indent(l);
            let drop = if l[i + 2..].starts_with(' ') { 3 } else { 2 };
            edits.push((pos + i, drop, ""));
        } else {
            edits.push((pos + col, 0, "// "));
        }
    }
    let mut out = String::with_capacity(text.len() + edits.len() * 3);
    let mut at = 0;
    for &(pos, drop, ins) in &edits {
        out.push_str(&text[at..pos]);
        out.push_str(ins);
        at = pos + drop;
    }
    out.push_str(&text[at..]);

    // Đổi vị trí byte cũ → mới. `after`: con trỏ đứng đúng chỗ chèn thì nhảy ra sau phần chèn.
    let map = |o: usize, after: bool| {
        let mut n = o as isize;
        for &(pos, drop, ins) in &edits {
            if o > pos + drop || (o == pos + drop && (drop > 0 || after)) {
                n += ins.len() as isize - drop as isize;
            } else if o > pos {
                n -= (o - pos) as isize; // trong đoạn bị bỏ: về đầu đoạn
            }
        }
        n as usize
    };
    let caret = s == e;
    let (na, nb) = if ba <= bb {
        (map(ba, caret), map(bb, true))
    } else {
        (map(ba, true), map(bb, caret))
    };
    let (ca, cb) = (out[..na].chars().count(), out[..nb].chars().count());
    (out, ca, cb)
}

/// `text` có phải JSON hợp lệ không. Không dựng cây dữ liệu nên gần như không tốn RAM.
pub fn is_valid(text: &str) -> bool {
    let t = text.trim_start();
    matches!(t.as_bytes().first(), Some(b'{' | b'['))
        && serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok()
}

/// Định dạng đẹp (thụt 2 dấu cách). Trả `None` nếu không phải JSON object/array hợp lệ.
pub fn pretty(text: &str) -> Option<String> {
    if !is_valid(text) {
        return None;
    }
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let mut depth = 0usize;
    // Vừa mở { hoặc [: nếu ngay sau là } hoặc ] thì viết liền "{}" / "[]".
    let mut just_opened = false;
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        for _ in 0..depth {
            out.push_str("  ");
        }
    };
    tokenize(text, |s, e, kind| {
        let tok = &text[s..e];
        match kind {
            Kind::Other => {} // khoảng trắng giữa token: bỏ
            Kind::Punct => match tok {
                "{" | "[" => {
                    if just_opened {
                        newline(&mut out, depth);
                    }
                    out.push_str(tok);
                    depth += 1;
                    just_opened = true;
                }
                "}" | "]" => {
                    depth = depth.saturating_sub(1);
                    if !just_opened {
                        newline(&mut out, depth);
                    }
                    out.push_str(tok);
                    just_opened = false;
                }
                "," => {
                    out.push(',');
                    newline(&mut out, depth);
                }
                ":" => out.push_str(": "),
                _ => out.push_str(tok),
            },
            _ => {
                if just_opened {
                    newline(&mut out, depth);
                    just_opened = false;
                }
                out.push_str(tok);
            }
        }
    });
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(String, Kind)> {
        let mut v = Vec::new();
        tokenize(text, |s, e, k| {
            if k != Kind::Other {
                v.push((text[s..e].to_string(), k));
            }
        });
        v
    }

    fn kinds_from(text: &str, in_str: bool) -> Vec<(String, Kind)> {
        let mut v = Vec::new();
        let mut at = 0;
        tokenize_from(text, in_str, |s, e, k| {
            assert_eq!(s, at, "phủ kín, liên tiếp");
            at = e;
            if k != Kind::Other {
                v.push((text[s..e].to_string(), k));
            }
        });
        assert_eq!(at, text.len());
        v
    }

    /// Task 026: Ctrl+/ thêm/bỏ `// ` theo dòng, giữ vùng chọn trên cùng các dòng.
    #[test]
    fn toggle_line_comment_adds_and_removes_on_selected_lines() {
        let t = "{\n  \"a\": 1,\n    \"bé\": 2\n}";
        // Con trỏ (không chọn) ở giữa dòng 2: chỉ dòng đó, con trỏ dịch theo.
        let at = t.find("1,").unwrap();
        let (c, a, b) = toggle_line_comment(t, at, at);
        assert_eq!(c, "{\n  // \"a\": 1,\n    \"bé\": 2\n}");
        assert_eq!((a, b), (at + 3, at + 3));
        // Bấm lần nữa: về như cũ.
        let (u, a2, _) = toggle_line_comment(&c, a, b);
        assert_eq!(u, t);
        assert_eq!(a2, at);

        // Chọn 2 dòng (từ đầu dòng 2 tới hết dòng 3): `// ` ở cột thụt lề nhỏ nhất.
        let s = t.find("  \"a\"").unwrap();
        let e = t.chars().count() - 2; // trước "\n}"
        let (c, a, b) = toggle_line_comment(t, e, s); // chọn ngược chiều cũng được
        assert_eq!(c, "{\n  // \"a\": 1,\n  //   \"bé\": 2\n}");
        assert_eq!(a, c.chars().count() - 2, "đầu chọn cuối vẫn ở cuối dòng 3");
        assert_eq!(b, s, "đầu chọn ở đầu dòng giữ nguyên");
        assert_eq!(toggle_line_comment(&c, a, b).0, t);

        // Vùng chọn kết thúc ở đầu dòng 3: dòng 3 không bị comment.
        let s3 = t.find("    \"bé\"").unwrap();
        assert_eq!(
            toggle_line_comment(t, s, s3).0,
            "{\n  // \"a\": 1,\n    \"bé\": 2\n}"
        );

        // Một dòng đã comment, một dòng chưa: comment cả hai. `//x` (không dấu cách) bỏ đúng `//`.
        let m = "  //x\n  y";
        assert_eq!(toggle_line_comment(m, 0, 9).0, "  // //x\n  // y");
        assert_eq!(toggle_line_comment("//x", 0, 0).0, "x");
        // Dòng trống giữ nguyên; văn bản rỗng không panic.
        assert_eq!(toggle_line_comment("a\n\nb", 0, 4).0, "// a\n\n// b");
        assert_eq!(toggle_line_comment("", 0, 0), (String::new(), 0, 0));
    }

    #[test]
    fn tokenize_marks_line_comments() {
        let k = kinds("{\n  // \"a\": 1,\n  \"b\": 2 // cuối\n}");
        assert_eq!(k[1], ("// \"a\": 1,".into(), Kind::Comment));
        assert_eq!(k[2], ("\"b\"".into(), Kind::Key));
        assert_eq!(k[5], ("// cuối".into(), Kind::Comment));
        // `//` trong chuỗi không phải comment; một dấu `/` lẻ không làm hỏng việc tách.
        let k = kinds(r#"{"u": "http://x", "d": 1/2}"#);
        assert!(k.iter().all(|(_, k)| *k != Kind::Comment));
    }

    /// Task 025: phần xuống dòng bắt đầu giữa chuỗi vẫn là chuỗi (hoặc key nếu sau đó là `:`).
    #[test]
    fn tokenize_from_inside_string_continues_the_string() {
        let k = kinds_from(r#"c7_640_360.jpg", "n": 1"#, true);
        assert_eq!(k[0], ("c7_640_360.jpg\"".into(), Kind::Str));
        assert_eq!(k[1], (",".into(), Kind::Punct));
        assert_eq!(k[2], ("\"n\"".into(), Kind::Key));

        let k = kinds_from(r#"ey_dai": {"#, true);
        assert_eq!(k[0], ("ey_dai\"".into(), Kind::Key));

        // Chưa thấy dấu đóng (chuỗi còn xuống dòng tiếp): cả đoạn là chuỗi.
        assert_eq!(kinds_from("abc: 1", true), [("abc: 1".into(), Kind::Str)]);
        // \" trong chuỗi không đóng chuỗi.
        let k = kinds_from(r#"a\"b", 2"#, true);
        assert_eq!(k[0], (r#"a\"b""#.into(), Kind::Str));
        assert_eq!(k[2], ("2".into(), Kind::Num));
        // Không ở trong chuỗi: như tokenize.
        assert_eq!(kinds_from("\"x\": 1", false), kinds("\"x\": 1"));
        assert!(kinds_from("", true).is_empty());
    }

    #[test]
    fn tokenize_marks_keys_strings_numbers_literals() {
        let k = kinds(r#"{"tên": "Hà Nội", "n": -1.5e3, "ok": true, "x": null, "a": ["k", 2]}"#);
        let get = |s: &str| k.iter().find(|(t, _)| t == s).map(|(_, k)| *k);
        assert_eq!(get("\"tên\""), Some(Kind::Key));
        assert_eq!(get("\"Hà Nội\""), Some(Kind::Str));
        assert_eq!(get("-1.5e3"), Some(Kind::Num));
        assert_eq!(get("true"), Some(Kind::Lit));
        assert_eq!(get("null"), Some(Kind::Lit));
        assert_eq!(
            get("\"k\""),
            Some(Kind::Str),
            "chuỗi trong mảng không phải key"
        );
        assert_eq!(get("\"a\""), Some(Kind::Key));
    }

    #[test]
    fn tokenize_covers_whole_text_even_when_truncated_or_odd() {
        for text in [
            r#"{"a": "chưa đóng"#,
            r#"{"esc\"aped": "x\\"}"#,
            "  ¿qué? {\"đ\" :1}",
            "",
            "\"",
            "{\"k\\",
        ] {
            let mut pos = 0;
            tokenize(text, |s, e, _| {
                assert_eq!(s, pos, "bỏ sót đoạn trong {text:?}");
                assert!(e > s && text.is_char_boundary(e), "{text:?} {s}..{e}");
                pos = e;
            });
            assert_eq!(pos, text.len());
        }
    }

    #[test]
    fn escaped_quote_in_key_still_key() {
        let k = kinds(r#"{"a\"b": 1}"#);
        assert_eq!(k[1], (r#""a\"b""#.to_string(), Kind::Key));
    }

    #[test]
    fn pretty_keeps_key_order_numbers_and_escapes() {
        // Dấu "\" + "u00e9" ghép rời để chắc chắn là chuỗi escape thô, không phải ký tự é.
        let src = [
            r#"{"z":1,"a":{"m":[1,2.50,12345678901234567890123],"e":{}},"s":"x\"y"#,
            "\\",
            r#"u00e9 ✓","l":[]}"#,
        ]
        .concat();
        let src = src.as_str();
        let want = "{\n  \"z\": 1,\n  \"a\": {\n    \"m\": [\n      1,\n      2.50,\n      12345678901234567890123\n    ],\n    \"e\": {}\n  },\n  \"s\": \"x\\\"y\\u00e9 ✓\",\n  \"l\": []\n}";
        assert_eq!(pretty(src).unwrap(), want);
    }

    #[test]
    fn pretty_is_idempotent_and_valid() {
        let src = r#"[ {"a" : [ ] , "b":true} , null , "s" ]"#;
        let once = pretty(src).unwrap();
        assert_eq!(pretty(&once).unwrap(), once);
        assert!(is_valid(&once));
        assert_eq!(
            once,
            "[\n  {\n    \"a\": [],\n    \"b\": true\n  },\n  null,\n  \"s\"\n]"
        );
    }

    #[test]
    fn invalid_or_scalar_json_is_not_formatted() {
        for s in ["", "abc", "{\"a\":}", "[1,2", "42", "\"chuỗi\"", "a=1&b=2"] {
            assert_eq!(pretty(s), None, "{s:?}");
        }
    }
}
