//! Giải nén body response theo `Content-Encoding` (task 029).
//!
//! reqwest được build không có feature gzip (binary nhỏ hơn) nên không tự giải nén. Khi người dùng tự
//! đặt `Accept-Encoding: gzip` (hay gặp khi dán lệnh curl chép từ app/trình duyệt), server trả body nén
//! và giao diện hiện ra byte nhị phân. Ở đây giải nén `gzip`/`x-gzip`/`deflate` bằng flate2 (Rust thuần).
//! Kiểu chưa hỗ trợ (`br`, `zstd`…) hoặc dữ liệu hỏng: trả lời nhắn rõ ràng thay cho byte nhị phân.
//!
//! RAM: chỉ một bản body đã giải nén được giữ lại; bản nén bị bỏ ngay sau khi giải xong.

use std::io::Read;

/// Body sau khi xử lý `Content-Encoding`.
#[derive(Debug, PartialEq, Eq)]
pub enum Decoded {
    /// Không nén (hoặc `identity`): giữ nguyên.
    Plain(Vec<u8>),
    /// Đã giải nén.
    Inflated(Vec<u8>),
    /// Không giải nén được: lời nhắn thay cho body.
    Failed(String),
}

/// Giải nén `body` theo giá trị header `Content-Encoding` (có thể nhiều lớp, ví dụ `gzip, deflate`:
/// lớp áp dụng sau cùng được gỡ trước).
pub fn decode(content_encoding: Option<&str>, body: Vec<u8>) -> Decoded {
    let layers: Vec<String> = content_encoding
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "identity")
        .collect();
    if layers.is_empty() || body.is_empty() {
        return Decoded::Plain(body);
    }
    if let Some(bad) = layers
        .iter()
        .find(|l| !matches!(l.as_str(), "gzip" | "x-gzip" | "deflate"))
    {
        return Decoded::Failed(format!(
            "(Body nén kiểu \"{bad}\" ({} byte), rest_tool chưa giải nén được kiểu này. \
             Xoá header Accept-Encoding của request rồi gửi lại để nhận body thường.)",
            body.len()
        ));
    }
    let mut data = body;
    for layer in layers.iter().rev() {
        let out = if layer == "deflate" {
            inflate_deflate(&data)
        } else {
            read_all(flate2::read::MultiGzDecoder::new(&data[..]), data.len())
        };
        match out {
            Ok(v) => data = v,
            Err(e) => {
                return Decoded::Failed(format!(
                    "(Không giải nén được body {layer} ({} byte): {e})",
                    data.len()
                ));
            }
        }
    }
    Decoded::Inflated(data)
}

/// `deflate` theo chuẩn là zlib, nhưng nhiều server gửi deflate thô: thử zlib trước, lỗi thì thử thô.
fn inflate_deflate(data: &[u8]) -> std::io::Result<Vec<u8>> {
    read_all(flate2::read::ZlibDecoder::new(data), data.len())
        .or_else(|_| read_all(flate2::read::DeflateDecoder::new(data), data.len()))
}

fn read_all(mut r: impl Read, hint: usize) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(hint.saturating_mul(4));
    r.read_to_end(&mut out)?;
    out.shrink_to_fit();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};

    use super::*;

    const JSON: &[u8] = br#"{"a":1,"b":"chu"}"#;

    fn gz(d: &[u8]) -> Vec<u8> {
        let mut e = GzEncoder::new(Vec::new(), Compression::default());
        e.write_all(d).unwrap();
        e.finish().unwrap()
    }

    #[test]
    fn plain_and_identity_are_untouched() {
        assert_eq!(decode(None, JSON.to_vec()), Decoded::Plain(JSON.to_vec()));
        assert_eq!(
            decode(Some(" Identity "), JSON.to_vec()),
            Decoded::Plain(JSON.to_vec())
        );
        assert_eq!(decode(Some("gzip"), Vec::new()), Decoded::Plain(Vec::new()));
    }

    #[test]
    fn inflates_gzip_zlib_raw_deflate_and_stacked_layers() {
        assert_eq!(
            decode(Some("GZIP"), gz(JSON)),
            Decoded::Inflated(JSON.to_vec())
        );
        assert_eq!(
            decode(Some("x-gzip"), gz(JSON)),
            Decoded::Inflated(JSON.to_vec())
        );

        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(JSON).unwrap();
        assert_eq!(
            decode(Some("deflate"), z.finish().unwrap()),
            Decoded::Inflated(JSON.to_vec())
        );
        let mut d = DeflateEncoder::new(Vec::new(), Compression::default());
        d.write_all(JSON).unwrap();
        assert_eq!(
            decode(Some("deflate"), d.finish().unwrap()),
            Decoded::Inflated(JSON.to_vec()),
            "deflate thô"
        );
        // "gzip, gzip": nén hai lớp, gỡ lớp sau trước.
        assert_eq!(
            decode(Some("gzip, gzip"), gz(&gz(JSON))),
            Decoded::Inflated(JSON.to_vec())
        );
    }

    #[test]
    fn unsupported_or_broken_body_gives_a_clear_message() {
        let Decoded::Failed(m) = decode(Some("br"), vec![1, 2, 3]) else {
            panic!()
        };
        assert!(m.contains("\"br\"") && m.contains("Accept-Encoding"), "{m}");
        let Decoded::Failed(m) = decode(Some("gzip, zstd"), gz(JSON)) else {
            panic!()
        };
        assert!(m.contains("zstd"), "{m}");
        let Decoded::Failed(m) = decode(Some("gzip"), vec![0x1f, 0x8b, 8, 0, 1]) else {
            panic!()
        };
        assert!(m.contains("Không giải nén được body gzip"), "{m}");
    }
}
