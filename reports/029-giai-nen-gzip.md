# 029 — Response nén gzip hiện ra byte nhị phân

- Nhánh: `claude/20261216-giai-nen-gzip` (từ dev @ 9d6bf6c)
- Task: [docs/tasks/029-giai-nen-gzip.md](../docs/tasks/029-giai-nen-gzip.md)
- Kết quả: **VERIFY: PASS**

## Phân tích CodeGraph (trước khi code)

- `scripts/codegraph-sync.ps1`: 10 file, 1116 dòng thay đổi (ngưỡng 200) → **đã sync**.
- `codegraph explore "HttpClient send read response body bytes into ResponseData"`:
  - `HttpClient` (http.rs:39): 14 caller (app `worker.rs`, CLI `main.rs`/`col.rs`), test `core/tests/http.rs`, `curl.rs`, `proxy.rs`, `socketio.rs`.
  - `ResponseData` (model.rs:308): 16 caller (app state/ui/worker, http.rs).
- Body response chỉ được dựng ở một chỗ: `HttpClient::execute` (http.rs:113-123, `String::from_utf8_lossy(&bytes)`)
  → sửa ở đây là GUI và CLI cùng đúng; không đổi struct `ResponseData` nên 16 chỗ dùng không phải sửa.
- `cargo tree -i flate2`: flate2 1.1.11 đã có trong GUI qua `png ← image ← arboard/eframe`, nên dùng
  thẳng flate2 thay vì bật feature `gzip` của reqwest (kéo thêm `async-compression`).

## Nguyên nhân

reqwest build `default-features = false`, không có feature `gzip` nên không tự giải nén. Lệnh curl của
người dùng có `accept-encoding: gzip`, server trả body gzip, core đổi thẳng byte nén thành chữ.

## Đã làm

- `crates/core/src/encoding.rs` (mới): `decode(content_encoding, body)` gỡ các lớp `gzip`/`x-gzip`/
  `deflate` (zlib, rơi về deflate thô), bỏ `identity`; `br`/`zstd`/… hoặc dữ liệu hỏng → lời nhắn rõ.
- `http.rs::execute`: dùng `decode`; `into_text` chuyển byte UTF-8 hợp lệ thành String không sao chép.
- `testkit`: route `/compressed/{gzip|deflate|rawdeflate|br|bad-gzip}` + `COMPRESSED_JSON`.
- `crates/core/Cargo.toml`, `crates/testkit/Cargo.toml`: `flate2 = { default-features = false, features = ["rust_backend"] }`.

## Tiêu chí chấp nhận

| # | Tiêu chí | Kết quả | Test |
|---|----------|---------|------|
| 1 | gzip/deflate (zlib, thô) với Accept-Encoding: body đúng JSON, size đúng, header gốc còn | PASS | `tests/http.rs::compressed_response_body_is_decoded` |
| 2 | `br`, gzip hỏng: lời nhắn rõ | PASS | như trên + `encoding::tests::unsupported_or_broken_body_gives_a_clear_message` |
| 3 | Không nén / identity / nhiều lớp | PASS | `encoding::tests::plain_and_identity_are_untouched`, `inflates_gzip_zlib_raw_deflate_and_stacked_layers` |
| 4 | Verify PASS, RAM/binary trong ngân sách | PASS | bảng dưới |

## Số đo

| Chỉ số | Trước (report 028) | Sau | Ngân sách |
|--------|-------------------|-----|-----------|
| binary rt | 2.49 MB | 2.55 MB (+2.4%) | 3 MB |
| binary rest-tool | 7.17 MB | 7.21 MB (+0.6%) | 8 MB |
| RAM đỉnh rt | 7.75 MB | 8.18 / 7.81 / 7.89 MB (3 lần đo) | 12 MB |

- RAM đỉnh `rt` lần verify +5.5%, hai lần đo lại `bench-mem.ps1` ngay sau đó 7.81 và 7.89 MB (+0.8–1.8%):
  dao động đo. Bench gửi body không nén nên không chạy flate2; phần tăng thật chỉ là ~60 KB code
  flate2/miniz_oxide trong binary `rt` (GUI vốn đã có). Đường không nén còn bớt một bản sao body
  (`into_text` dùng lại vùng nhớ khi UTF-8 hợp lệ).
- Khi có nén: bản nén bị bỏ ngay sau khi giải; trong lúc giải có cả hai bản trong RAM.
- bench-gui (ws_mb): idle 6.50, big 11.60, sent 6.90, json 7.70 — trong ngân sách.

## Dependency mới (và lý do)

- `flate2` 1.1.11 (`default-features = false`, `rust_backend` = miniz_oxide Rust thuần) cho core và testkit.
  Đã có sẵn trong binary GUI (qua png của eframe), cùng phiên bản; CLI `rt` +~60 KB. Không bật feature
  `gzip` của reqwest vì nó kéo thêm `async-compression`.

## Rủi ro / việc còn lại

- Chưa giải nén `br` (brotli) và `zstd`: hiện lời nhắn, gợi ý xoá Accept-Encoding.
- Không giới hạn kích thước sau giải nén (gzip bomb có thể ăn nhiều RAM); body vốn đã đọc hết vào RAM.
- Chưa thử lại với chính API của người dùng (request có token thật, không gọi ra ngoài); đã tái hiện bằng
  testkit trả gzip.

## Output verify

```text
==> bench
binary rt     : 2.55 MB (ngân sách 3 MB)
RAM đỉnh rt   : 8.18 MB (ngân sách 12 MB, 27 mẫu)
5000 request, trung bình 0.082 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      6.50      57.80  109.10      77
big      11.60      89.10   70.60      81
sent      6.90      96.70  110.10      80
json      7.70      91.00  111.90      83


binary rest-tool: 7.21 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.50
clippy    True    4.90
test      True   46.70
bench     True   49.90
bench-gui True  117.60


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Request có `accept-encoding: gzip` (dán từ curl) hiện response nhị phân thay vì JSON.

## Đã làm

- Core tự giải nén body theo `Content-Encoding`: gzip, x-gzip, deflate (zlib và thô), nhiều lớp.
- `br`/`zstd` hoặc dữ liệu hỏng: hiện lời nhắn rõ (gợi ý xoá Accept-Encoding) thay cho byte nhị phân.
- Dùng flate2 (Rust thuần, GUI đã có sẵn), không bật feature gzip của reqwest.
- testkit thêm route `/compressed/{enc}` để test.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp (nếu đổi giao diện)

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rt | 2.49 MB | 2.55 MB | 3 MB |
| binary rest-tool | 7.17 MB | 7.21 MB | 8 MB |
| RAM đỉnh rt | 7.75 MB | 7.81–8.18 MB (dao động) | 12 MB |

## Rủi ro / còn lại

Chưa hỗ trợ brotli/zstd.

## Cách tự thử

git fetch origin
git switch claude/20261216-giai-nen-gzip
cargo run --release -p rest-tool
```
