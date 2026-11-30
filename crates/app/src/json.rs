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
    /// Khoảng trắng hoặc ký tự lạ.
    Other,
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
                        b'"' | b'-' | b'0'..=b'9' | b'{' | b'}' | b'[' | b']' | b',' | b':' | b'a'..=b'z'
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
