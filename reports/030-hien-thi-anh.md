# 030 — Hiển thị ảnh trong response

- Nhánh: `claude/20261221-hien-thi-anh` (từ dev @ 9d6bf6c; chưa gồm task 029 gzip đang ở nhánh riêng)
- Task: [docs/tasks/030-hien-thi-anh.md](../docs/tasks/030-hien-thi-anh.md)
- Kết quả: **VERIFY: PASS**

## Phân tích CodeGraph (trước khi code)

- `scripts/codegraph-sync.ps1`: 10 file, 1116 dòng thay đổi (ngưỡng 200) → **đã sync**.
- `codegraph explore "GUI response body view display bytes binary content-type"`: body response đi
  `ResponseData.body: String` (core, `String::from_utf8_lossy` ở http.rs) → `ResponseView::from_data`
  (state.rs:657) → `response_panel`/`response_body` (ui.rs). Ảnh bị biến thành chuỗi lossy ngay ở core.
- `codegraph impact ResponseData`: 72 symbol, hầu hết là test dựng literal ở state.rs/ui.rs (7 literal);
  `codegraph callers from_data`: 11 (`receive` + test).
- Quyết định: thêm field `image` (serde skip) thay vì đổi kiểu `body` (giữ CLI/collection nguyên);
  giải mã ở UI vì `state.rs` không phụ thuộc egui; texture giữ trong bộ nhớ tạm egui theo `response_gen`
  (một texture sống mỗi lúc).

## Đã làm

- core `model.rs`: `ResponseData.image: Option<Vec<u8>>` (`#[serde(skip)]`), `is_binary_image`,
  `is_image_response`, `has_image_signature` (PNG/JPEG/GIF/WebP/BMP).
- core `http.rs`: response ảnh → `image = Some(Vec::from(bytes))` (không sao chép), `body` rỗng.
  Nhận ảnh cả khi `application/octet-stream`/không có Content-Type nhờ chữ ký bytes — đúng trường hợp
  URL người dùng gửi (CDN trả `application/octet-stream`). Text/JSON/XML/HTML/SVG không bao giờ thành ảnh.
- app `image_view.rs` (mới): giải mã bằng crate `image`, từ chối > 8 MP trước khi giải mã, thu nhỏ
  trung bình khối để cạnh ≤ 2048.
- app `ui.rs`: `image_body` vẽ ảnh vừa khung (không phóng quá cỡ thật), dòng "Ảnh R×C"; ẩn Copy body/Tìm,
  Ctrl+F bỏ qua với ảnh; bỏ texture khi response hiện tại không còn là ảnh; ảnh hỏng hiện lỗi.
- app `state.rs`: `ResponseView.image`; `ResponseState::Done(Box<ResponseView>)` (clippy
  large_enum_variant; mỗi tab đang giữ trạng thái khác `Done` cũng nhỏ đi).
- testkit: `/image/png`, `/image/octet`, `/image/svg`, `png_2x1()` tự mã hoá PNG (không thêm crate).
- Đã thử với đúng ảnh người dùng gửi: CLI nhận `body` rỗng, 95 405 byte ảnh; bộ giải mã cho 640×360
  (test tạm, đã xoá). Chưa mở app thật bằng tay.

## Tiêu chí chấp nhận

| # | Tiêu chí | Kết quả | Test |
|---|----------|---------|------|
| 1 | image/png giữ bytes, body rỗng, không ra JSON; SVG/văn bản giữ nguyên | PASS | `core/tests/http.rs::image_response_keeps_raw_bytes` |
| 2 | octet-stream/không Content-Type + chữ ký → ảnh; văn bản/JSON không bao giờ | PASS | `image_response_keeps_raw_bytes`, `binary_image_content_types` |
| 3 | PNG/GIF/WebP đúng màu, JPEG, thu nhỏ ≤ 2048, từ chối > 8 MP, rác báo lỗi | PASS | `image_view::tests::*` (5 test) |
| 4 | GUI một texture đúng cỡ, không giải mã lại, không Copy/Tìm, Ctrl+F bỏ qua, bỏ texture khi đổi response; ảnh hỏng báo lỗi | PASS | `ui::tests::image_response_renders_as_texture`, `broken_image_shows_error` |
| 5 | Verify PASS, trong ngân sách | PASS | bảng dưới |

## Số đo

| Chỉ số | Trước (report 028) | Sau | Ngân sách |
|--------|-------------------|-----|-----------|
| binary rest-tool | 7.17 MB | 7.75 MB | 8 MB |
| binary rt | 2.49 MB | 2.49 MB | 3 MB |
| RAM đỉnh rt | 7.75 MB | 6.54 MB | 12 MB |

bench-gui ws_mb: idle 5.9 / big 10.7 / sent 11.0 / json 11.5 (028: 14.8 / 7.3 / 12.7 / 8.3; lần đo jpeg-only:
9.0 / 6.8 / 6.3 / 10.3). Dao động đo, không theo hướng nào; bench không mở ảnh nên code mới không chạy.

Binary GUI +0.58 MB (+8%): JPEG (zune-jpeg) +0.28 MB, GIF+WebP thêm +0.30 MB. Bản đầu chỉ bật JPEG;
**người dùng chọn bật GIF/WebP** (2026-12-21). Còn 0.25 MB tới ngân sách 8 MB. Muốn giảm lại: bỏ feature
`gif`/`webp` (hai định dạng đó sẽ báo lỗi định dạng thay vì hiện ảnh).

RAM khi xem ảnh (không có trong bench): bytes nén (một bản) + texture ≤ 4 byte/điểm ảnh, tối đa
2048×2048 = 16 MB; lúc giải mã có bộ đệm tạm ≤ 8 MP × 4 byte, giải phóng ngay. Texture bỏ khi chuyển
sang response không phải ảnh.

## Dependency mới (và lý do)

`image 0.25.10` khai báo trực tiếp trong `crates/app` — đã có sẵn trong cây (qua eframe/arboard, png+bmp);
bật thêm feature `jpeg` (kéo `zune-jpeg`, `zune-core`), `gif` (`gif`, `weezl`, `color_quant`), `webp` (`image-webp`). Viết bộ giải mã JPEG tay là vài nghìn dòng.

## Rủi ro / việc còn lại

- GIF động chỉ hiện khung đầu.
- Ảnh > 8 MP không hiển thị (chặn RAM); ảnh > 2048 px hiển thị bản thu nhỏ.
- CLI: với ảnh `body` là `""` (trước là chuỗi vỡ); chưa có lệnh lưu ảnh ra file.
- Chưa thử bằng tay trên app thật; test giao diện kiểm texture qua egui headless.

## Output verify

```text
binary rt     : 2.49 MB (ngân sách 3 MB)
RAM đỉnh rt   : 6.54 MB (ngân sách 12 MB, 15 mẫu)
5000 request, trung bình 0.083 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      5.90      90.50  109.00      82
big      10.70      92.70   49.60      79
sent     11.00      84.80   51.30      80
json     11.50      54.00   53.00      83


binary rest-tool: 7.75 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    1.60
test      True   26.10
bench     True    1.00
bench-gui True  111.70


VERIFY: PASS
```

## Gợi ý mô tả PR

## Yêu cầu

"Tôi muốn có thể hiển thị được ảnh thay vì bytecode" (URL JPEG trả `application/octet-stream`).

## Đã làm

- core: response ảnh (image/* hoặc octet-stream có chữ ký PNG/JPEG/GIF/WebP/BMP) giữ bytes trong
  `ResponseData.image`, body rỗng (không còn chuỗi lossy)
- GUI: tab Body hiện ảnh PNG/JPEG/GIF/WebP/BMP vừa khung, ghi kích thước; giải mã một lần, một texture, thu nhỏ ≤ 2048, chặn > 8 MP
- `ResponseState::Done` box hoá (clippy large_enum_variant)

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rest-tool | 7.17 MB | 7.75 MB | 8 MB |
| RAM đỉnh rt | 7.75 MB | 6.54 MB | 12 MB |

## Rủi ro / còn lại

Binary +0.58 MB (GIF/WebP theo lựa chọn người dùng, còn 0.25 MB tới ngân sách); GIF động chỉ khung đầu; ảnh > 8 MP không hiển thị.

## Cách tự thử

```powershell
git fetch origin
git switch claude/20261221-hien-thi-anh
cargo run --release -p rest-tool
```
Gửi GET tới một URL ảnh JPEG/PNG, tab Body hiện ảnh.
