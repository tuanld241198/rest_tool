# 029 — Response nén gzip hiện ra byte nhị phân

Người dùng (2026-12-16): dán lệnh curl có `-H 'accept-encoding: gzip'`, response hiện dữ liệu nhị phân
thay vì JSON.

## Nguyên nhân

reqwest build với `default-features = false`, không bật `gzip`, nên không tự giải nén. Header
`Accept-Encoding: gzip` do người dùng đặt khiến server nén body; core đổi thẳng byte nén thành chữ.

## Thiết kế

- `core::encoding::decode(content_encoding, body)`: gỡ từng lớp `gzip`/`x-gzip`/`deflate` (zlib, rơi về
  deflate thô), bỏ qua `identity`. Kiểu chưa hỗ trợ (`br`, `zstd`…) hoặc dữ liệu hỏng → body là lời nhắn
  rõ ràng (kèm gợi ý xoá Accept-Encoding) thay cho byte nhị phân.
- `HttpClient::execute` dùng nó (GUI và CLI cùng hưởng). Header `content-encoding` gốc vẫn hiện.
  `size_bytes` = kích thước sau giải nén (không giải nén được: kích thước bản nén).
- flate2 `default-features = false, features = ["rust_backend"]`: GUI đã có sẵn crate (qua png);
  không bật feature gzip của reqwest (kéo thêm async-compression).
- RAM: chỉ giữ bản đã giải nén; UTF-8 hợp lệ thì chuyển thành String không sao chép (trước đây luôn sao chép).

## Tiêu chí chấp nhận

1. Response gzip/deflate (zlib và thô) với Accept-Encoding: body đúng JSON, size đúng, header gốc còn —
   `tests/http.rs::compressed_response_body_is_decoded`.
2. `br` và gzip hỏng: lời nhắn rõ — cùng test trên, `encoding::tests::unsupported_or_broken_body_gives_a_clear_message`.
3. Không nén / identity / nhiều lớp — `encoding::tests::*`.
4. Verify PASS, RAM/binary trong ngân sách.
