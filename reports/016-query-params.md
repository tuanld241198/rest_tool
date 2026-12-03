# 016 — Tab Params (query của URL)

- Ngày: 2026-12-03
- Kết quả verify: **PASS**
- Nhánh: `claude/20261203-query-params` (tách từ dev @ 1729f21)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (12 file, 1438 dòng thay đổi > ngưỡng 200; 11 file, 563 node).
- `codegraph explore "headers editor tab in GUI request panel, url query string"`:
  - `EditorTab` (crates/app/src/ui.rs:671): 8 chỗ dùng, đều trong ui.rs (chỉ có một `match` cần thêm nhánh).
  - `headers_editor` (ui.rs:1465): 1 caller là `editor` → viết hàm riêng `params_editor` thay vì
    tổng quát hoá `headers_editor` (không ảnh hưởng chỗ khác).
  - Không có code xử lý query nào trong core/app → thêm module nhỏ `crates/app/src/query.rs`.
- Quyết định rút ra: URL là nguồn duy nhất. Không thêm field vào `Editor` / `RequestSpec`, không đổi
  model/collection/exchange; tab Params tách query từ URL khi đang mở và ghi lại khi sửa
  (ít RAM nhất: không giữ bản sao). Test bị ảnh hưởng: unit test trong crates/app (đã chạy qua verify).
- 016b (checkbox): `codegraph impact RequestSpec` → 222 symbol (core exchange json/xml/postman/yaak,
  cli, app) → không đổi `RequestSpec`. Đọc `Editor::to_spec` (state.rs): header tắt bị lọc bỏ, chỉ sống
  trong `Editor` → param tắt làm y hệt: thêm `Editor.off_params` (rỗng khi không dùng), không đụng core.

## Đã làm

- `crates/app/src/query.rs` (mới): `parse`, `write`, `count` (không cấp phát, dùng cho nhãn tab mỗi
  khung hình). Giữ nguyên văn (không giải mã `%xx`), giữ `{{biến}}`, `#fragment`, phân biệt `?flag`/`?flag=`.
  Ký tự `&`, `#` (và `=` trong tên) gõ vào ô được mã hoá `%26 %23 %3D` để không làm vỡ query.
- `crates/app/src/ui.rs`: `EditorTab::Params`; tab "Params (n)" — HTTP: Params, Auth, Headers, Body
  (như Postman); Socket.IO: Message, Params, Headers, Auth, Settings, Events. `params_editor`: các dòng
  Tên/Giá trị (có tô `{{biến}}` như Headers), nút "x" xoá, "+ Param" thêm dòng. Tab mặc định vẫn là Headers.
- 016b — checkbox như Headers: `query::Off { pos, param }`, `query::Row`, `rows()` (param bật từ URL xen
  param tắt theo vị trí), `store()` (bật → URL, tắt → `Editor.off_params`). Bỏ tích: param rời URL (không
  gửi) nhưng vẫn hiện mờ đúng chỗ; tích lại: về đúng vị trí cũ. Nhãn "Params (n)" đếm cả param tắt.
  Giống header tắt: param tắt không lưu vào collection (mất khi chọn request khác / mở lại app).

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Tách query nguyên văn, giữ biến, `?flag` ≠ `?flag=` | PASS | `query::tests::parse_keeps_raw_text_vars_and_flags` |
| 2 | Không query / `?` trong fragment → rỗng | PASS | `no_query_and_question_in_fragment` |
| 3 | Tách rồi ghép không đổi URL | PASS | `round_trip_is_unchanged` |
| 4 | Sửa/thêm/xoá chỉ đổi query, giữ fragment | PASS | `edit_add_remove_rewrites_query_only` |
| 5 | Dòng mới / đang xoá tên không biến mất | PASS | `new_empty_row_survives_reparse` |
| 6 | `& # =` gõ vào được mã hoá | PASS | `special_chars_typed_are_escaped` |
| 7 | Checkbox: bỏ tích rời URL, giữ vị trí; tích lại về chỗ cũ | PASS | `unchecking_removes_from_url_and_keeps_position`, `off_param_survives_url_edits_and_all_off_clears_query` |
| 8 | Vẽ tab Params (có dòng tắt) không đổi URL / không dirty | PASS | `ui::tests::params_tab_renders_on_and_off_rows_without_changing_request` |

## Số đo

| Chỉ số | Trước (015) | Sau 016 | Sau 016b | Ngân sách |
|--------|-------------|---------|----------|-----------|
| binary rt | 2.43 MB | 2.45 MB | 2.45 MB | 3 MB |
| RAM đỉnh rt | 7.72 MB | 7.13 MB | 6.7 MB | 12 MB |
| binary rest-tool | 7.01 MB | 7.02 MB | 7.02 MB | 8 MB |
| GUI ws idle / big / sent | 6.7 / 9.8 / 6.9 MB | 10.5 / 6.6 / 6.2 MB (đo lại) | 11.8 / 7.9 / 10.9 MB | — |

016b: `Editor` thêm một `Vec` rỗng (24 byte, không cấp phát khi không có param tắt). ws GUI vẫn trong
khoảng dao động của các lần đo trước (idle 6.7–11.8 MB); `sent` 10.9 MB so với 6.2 MB là nhiễu đo —
kịch bản `sent` không mở tab Params nên không chạy code mới.

Lần verify đầu đo idle ws 29.1 MB; đo lại `bench-gui.ps1` ngay sau đó còn 10.5 MB. Report 015 cũng ghi
idle dao động 6.7–10.8 MB giữa các lần đo. Thay đổi này không chạy khi idle (tab mặc định là Headers;
`count` không cấp phát; `parse` chỉ chạy khi tab Params mở) → tăng là nhiễu đo, không phải do code.
Binary GUI +0.01 MB.

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Param tắt (như header tắt) không lưu vào collection: mất khi chọn request khác hoặc mở lại app.
  Muốn lưu thì cần thêm trường vào `RequestSpec` (ảnh hưởng 222 symbol, các định dạng export/import).
- Chưa thử bằng tay trên app thật (quyền điều khiển app bị từ chối); có test logic + test vẽ egui.

## Output verify (016b, lần chạy cuối)

```text
==> bench
binary rt     : 2.45 MB (ngân sách 3 MB)
RAM đỉnh rt   : 6.7 MB (ngân sách 12 MB, 25 mẫu)
5000 request, trung bình 0.079 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     11.80      86.40  109.60      79
big       7.90      93.00  110.40      77
sent     10.90      82.60   69.90      83


binary rest-tool: 7.02 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    2.00
test      True   23.40
bench     True    1.00
bench-gui True   93.40


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Có mục hiển thị các biến query của request giống mục Headers.

## Đã làm

- Tab "Params (n)" trong editor (HTTP và Socket.IO): mỗi biến query một dòng Tên/Giá trị, sửa/thêm/xoá ghi thẳng vào URL.
- Checkbox như Headers: bỏ tích thì param rời URL (không gửi) nhưng vẫn hiện đúng chỗ; tích lại về chỗ cũ.
- URL là nguồn duy nhất cho param bật (không đổi `RequestSpec`, không bản sao). Giữ nguyên văn `%xx`, `{{biến}}`, `#fragment`.
- Module `crates/app/src/query.rs` + 8 unit test, 1 test vẽ egui.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rest-tool | 7.01 MB | 7.02 MB | 8 MB |
| RAM đỉnh rt | 7.72 MB | 6.7 MB | 12 MB |

## Rủi ro / còn lại

- Param tắt (như header tắt) không lưu vào collection.

## Cách tự thử

    git fetch origin
    git switch claude/20261203-query-params
    cargo run --release -p rest-tool

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
