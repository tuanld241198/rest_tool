//! Comment dòng `//` trong body JSON (task 026).
//!
//! Người dùng tắt tạm một phần body bằng Ctrl+/ (thêm `// ` đầu dòng). JSON chuẩn không có comment
//! nên trước khi gửi phải bỏ đi: `strip` xoá mọi đoạn `//…` (ngoài chuỗi) tới cuối dòng, rồi xoá dấu
//! phẩy thừa đứng ngay trước `}`/`]` (comment dòng cuối của object/mảng để lại dấu phẩy đó).
//! Không có comment thì trả lại chính `text` (không cấp phát).

use std::borrow::Cow;

/// Vị trí bắt đầu các comment `//` ngoài chuỗi. Gọi `f(start)`; comment kéo tới trước `\n` kế tiếp.
fn comments(text: &str, mut f: impl FnMut(usize)) {
    let b = text.as_bytes();
    let n = b.len();
    let mut i = 0;
    while i < n {
        match b[i] {
            b'"' => {
                i += 1;
                while i < n {
                    match b[i] {
                        b'\\' => i += 2,
                        b'"' => break,
                        // Chuỗi không có xuống dòng: dòng sau không còn là chuỗi (JSON đang gõ dở).
                        b'\n' => break,
                        _ => i += 1,
                    }
                }
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                f(i);
                while i < n && b[i] != b'\n' {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
}

/// `text` có comment `//` (ngoài chuỗi) không.
pub fn has_comments(text: &str) -> bool {
    let mut found = false;
    comments(text, |_| found = true);
    found
}

/// Body JSON sẽ gửi: bỏ comment `//` và dấu phẩy thừa do comment để lại. Không có comment → `text`.
pub fn strip(text: &str) -> Cow<'_, str> {
    if !has_comments(text) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    comments(text, |s| {
        out.push_str(&text[at..s]);
        at = text[s..].find('\n').map_or(text.len(), |e| s + e);
    });
    out.push_str(&text[at..]);
    Cow::Owned(drop_trailing_commas(&out))
}

/// Xoá dấu phẩy (ngoài chuỗi) mà sau nó chỉ còn khoảng trắng rồi tới `}`, `]` hoặc hết văn bản.
fn drop_trailing_commas(text: &str) -> String {
    let b = text.as_bytes();
    let n = b.len();
    let mut out = String::with_capacity(n);
    let mut at = 0;
    let mut i = 0;
    while i < n {
        match b[i] {
            b'"' => {
                i += 1;
                while i < n {
                    match b[i] {
                        b'\\' => i += 2,
                        b'"' | b'\n' => break,
                        _ => i += 1,
                    }
                }
                i += 1;
            }
            b',' => {
                let mut j = i + 1;
                while j < n && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j == n || matches!(b[j], b'}' | b']') {
                    out.push_str(&text[at..i]);
                    at = i + 1;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    out.push_str(&text[at.min(n)..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(t: &str) -> bool {
        serde_json::from_str::<serde::de::IgnoredAny>(t).is_ok()
    }

    #[test]
    fn no_comment_returns_same_text_without_copy() {
        let t = r#"{"url": "http://a.b/c//d", "x": 1}"#;
        assert!(!has_comments(t), "// trong chuỗi không phải comment");
        assert!(matches!(strip(t), Cow::Borrowed(s) if s == t));
    }

    #[test]
    fn strips_line_comments_and_left_over_commas() {
        let t = "{\n  \"a\": 1,\n  // \"b\": 2,\n  \"c\": \"x//y\", // cuối dòng\n  // \"d\": 4\n}";
        let s = strip(t);
        assert!(valid(&s), "{s}");
        assert_eq!(s, "{\n  \"a\": 1,\n  \n  \"c\": \"x//y\" \n  \n}");

        // Comment phần tử cuối mảng / cả object.
        let t = "[\n  1,\n  2,\n  // 3\n]";
        assert_eq!(strip(t), "[\n  1,\n  2\n  \n]");
        let t = "{\n  \"o\": {\n    // \"k\": 1\n  },\n  // \"p\": [1]\n}";
        assert!(valid(&strip(t)), "{}", strip(t));
    }

    #[test]
    fn odd_input_does_not_panic() {
        for t in ["//", "\"chưa đóng // x", "{\"a\\", ",", "// đ\n,", "\"\\"] {
            let _ = strip(t);
        }
        assert_eq!(strip("// hết"), "");
    }
}
