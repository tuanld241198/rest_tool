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

## Đã làm

- `crates/app/src/query.rs` (mới): `parse`, `write`, `count` (không cấp phát, dùng cho nhãn tab mỗi
  khung hình). Giữ nguyên văn (không giải mã `%xx`), giữ `{{biến}}`, `#fragment`, phân biệt `?flag`/`?flag=`.
  Ký tự `&`, `#` (và `=` trong tên) gõ vào ô được mã hoá `%26 %23 %3D` để không làm vỡ query.
- `crates/app/src/ui.rs`: `EditorTab::Params`; tab "Params (n)" — HTTP: Params, Auth, Headers, Body
  (như Postman); Socket.IO: Message, Params, Headers, Auth, Settings, Events. `params_editor`: các dòng
  Tên/Giá trị (có tô `{{biến}}` như Headers), nút "x" xoá, "+ Param" thêm dòng. Tab mặc định vẫn là Headers.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Tách query nguyên văn, giữ biến, `?flag` ≠ `?flag=` | PASS | `query::tests::parse_keeps_raw_text_vars_and_flags` |
| 2 | Không query / `?` trong fragment → rỗng | PASS | `no_query_and_question_in_fragment` |
| 3 | Tách rồi ghép không đổi URL | PASS | `round_trip_is_unchanged` |
| 4 | Sửa/thêm/xoá chỉ đổi query, giữ fragment | PASS | `edit_add_remove_rewrites_query_only` |
| 5 | Dòng mới / đang xoá tên không biến mất | PASS | `new_empty_row_survives_reparse` |
| 6 | `& # =` gõ vào được mã hoá | PASS | `special_chars_typed_are_escaped` |

## Số đo

| Chỉ số | Trước (015) | Sau | Ngân sách |
|--------|-------------|-----|-----------|
| binary rt | 2.43 MB | 2.45 MB | 3 MB |
| RAM đỉnh rt | 7.72 MB | 7.13 MB | 12 MB |
| binary rest-tool | 7.01 MB | 7.02 MB | 8 MB |
| GUI ws idle / big / sent | 6.7 / 9.8 / 6.9 MB | 10.5 / 6.6 / 6.2 MB (đo lại) | — |

Lần verify đầu đo idle ws 29.1 MB; đo lại `bench-gui.ps1` ngay sau đó còn 10.5 MB. Report 015 cũng ghi
idle dao động 6.7–10.8 MB giữa các lần đo. Thay đổi này không chạy khi idle (tab mặc định là Headers;
`count` không cấp phát; `parse` chỉ chạy khi tab Params mở) → tăng là nhiễu đo, không phải do code.
Binary GUI +0.01 MB.

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Chưa có checkbox bật/tắt param (Postman có): cần lưu param đang tắt ngoài URL → thêm dữ liệu
  vào model; để sau nếu cần.
- Chưa thử bằng tay trên app thật (chỉ có unit test cho phần tách/ghép).

## Output verify

```text
==> bench
binary rt     : 2.45 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.13 MB (ngân sách 12 MB, 15 mẫu)
5000 request, trung bình 0.076 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     29.10      81.40  109.60      76
big      13.70      87.80   68.00      83
sent      6.10      77.90  110.20      78


binary rest-tool: 7.02 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.30
clippy    True    5.50
test      True   34.80
bench     True   48.50
bench-gui True  109.00


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Có mục hiển thị các biến query của request giống mục Headers.

## Đã làm

- Tab "Params (n)" trong editor (HTTP và Socket.IO): mỗi biến query một dòng Tên/Giá trị, sửa/thêm/xoá ghi thẳng vào URL.
- URL là nguồn duy nhất (không thêm dữ liệu vào model, không bản sao). Giữ nguyên văn `%xx`, `{{biến}}`, `#fragment`.
- Module `crates/app/src/query.rs` + 6 unit test.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rest-tool | 7.01 MB | 7.02 MB | 8 MB |
| RAM đỉnh rt | 7.72 MB | 7.13 MB | 12 MB |

## Rủi ro / còn lại

- Chưa có checkbox bật/tắt từng param.

## Cách tự thử

    git fetch origin
    git switch claude/20261203-query-params
    cargo run --release -p rest-tool

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
