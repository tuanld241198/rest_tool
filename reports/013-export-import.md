# 013 — Export / import collection: JSON, XML, Postman

- Ngày: 2026-12-02
- Nhánh: `claude/20261202-export-import` (tách từ dev @ f6a8576)
- Kết quả verify: **PASS**
- Task: [docs/tasks/013-export-import.md](../docs/tasks/013-export-import.md)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (7 file, 166 dòng thay đổi ≥ ngưỡng 5 file); 31 file, 795 node.
- Lệnh: `codegraph explore "collection open save file dialog GUI menu"`.
- Symbol bị ảnh hưởng: `Collection` (crates/core/src/collection.rs:47) có 15 chỗ dùng trong
  `app/state.rs`, `app/ui.rs`, `cli/col.rs`, `core/lib.rs`; test `core/tests/collection.rs`,
  `core/tests/environments.rs`. `dialogs` (ui.rs) có 1 caller.
- Quyết định rút ra: **không đổi** struct `Collection`/`RequestSpec` (format JSON lưu trên đĩa giữ
  nguyên, 15 chỗ dùng không phải sửa). Chỉ thêm: module mới `exchange`, `Collection::merge`, tách phần
  kiểm tra của `from_json` thành `validate()` (hành vi giữ nguyên, test collection cũ vẫn pass).
  GUI thêm biến thể `Dialog::{ImportCollection, ExportCollection}` và `PickTarget::Import` → đã sửa
  mọi `match` trong ui.rs/state.rs (compiler kiểm tra đủ nhánh).

## Đã làm

- `crates/core/src/exchange/mod.rs`: `Format` (json/xml/postman, `detect`, `parse`, đuôi file),
  `export`, `import`, `export_to_file` (ghi an toàn file tạm + đổi tên), `import_file`, bỏ BOM.
- `exchange/xml.rs`: XML riêng của rest_tool (1-1 với collection). Bộ đọc/ghi tự viết (~300 dòng):
  khai báo, chú thích, DOCTYPE, CDATA, thực thể chuẩn + `&#N;`, chuẩn hoá CRLF, giới hạn độ sâu 200,
  báo lỗi kèm số dòng.
- `exchange/postman.rs`: Postman Collection v2.1 (đọc cả v2.0): folder lồng nhau, url chuỗi/object,
  header mảng/chuỗi, body raw (json/xml/text)/urlencoded/formdata (file), bearer v2.0/v2.1, auth kế thừa
  từ collection/folder, `noauth`, biến collection ↔ môi trường. Bỏ và cảnh báo: script, auth khác
  bearer, body file/graphql, header tắt, timeout (khi export), môi trường ngoài môi trường đang dùng.
- `Collection::merge(other, parent)`: thêm thành thư mục mới, cấp lại id, gộp môi trường cùng tên.
- CLI: `rt col export <file> <out> --format json|xml|postman`,
  `rt col import <file> <src> [--format ...] [--into thư/mục]` (file chưa có → tạo mới).
- GUI: nút **Import…** / **Export…** trên thanh trên cùng. Export: chọn định dạng (đổi đuôi đường
  dẫn tự động), xuất cả thay đổi chưa lưu. Import: tự nhận diện hoặc chọn định dạng, nút "Chọn file…",
  nhập thành thư mục mới, đánh dấu "chưa lưu"; cảnh báo hiện trên dòng trạng thái (tối đa 3).

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Round-trip JSON/XML giữ toàn bộ | Đạt | `core/tests/exchange.rs::json_and_xml_round_trip_keep_everything` |
| 2 | XML ký tự đặc biệt, CR, tab, tiếng Việt; XML hỏng báo lỗi | Đạt | `xml_output_is_readable_and_escaped`, `xml_written_by_hand_with_crlf_bom_comments_and_cdata_imports`, `broken_xml_reports_line`, unit `xml::tests::*` (3) |
| 3 | Postman export v2.1 / import nhiều dạng, cảnh báo | Đạt | `postman_export_is_valid_v21`, `postman_round_trip_keeps_requests_and_active_variables`, `postman_import_handles_real_world_shapes`, `postman_rejects_garbage_and_v1` |
| 4 | Tự nhận diện định dạng | Đạt | `json_and_xml_round_trip_keep_everything`, `postman_export_is_valid_v21`, `file_helpers_write_and_read` |
| 5 | Import vào collection có sẵn: thư mục mới, id không trùng, môi trường gộp | Đạt | `merge_adds_folder_with_fresh_ids_and_merges_environments` |
| 6 | CLI export/import, output JSON | Đạt | `cli/tests/cli.rs::col_export_import_three_formats` |
| 7 | GUI Import…/Export…, chưa lưu, picker | Đạt | `state::tests::export_then_import_adds_folder_and_marks_dirty`, `warnings_are_shortened_for_status_line`, `ui::tests::every_screen_state_renders_without_panic` (thêm 2 hộp thoại) |
| 8 | Không thêm crate, trong ngân sách | Đạt | bench trong verify |

## Số đo

| Chỉ số | Trước (report 010/011) | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rt | 2.16 MB | 2.28 MB (+0.12) | 3 MB |
| RAM đỉnh rt (5000 request) | 7.71 MB | 8.69 MB trong verify; đo lại 3 lần: 7.73 / 7.70 / 7.70 MB | 12 MB |
| binary rest-tool (GUI) | 6.37 MB | 6.49 MB (+0.12) | 8 MB |
| GUI ws idle / big / sent | 6.5 / 7.3 / 12.2 MB | 9.3 / 9.7 / 11.1 MB | 40 MB |
| GUI private idle / big / sent | 109.2 / 110.3 / 53.2 MB | 51.0 / 51.7 / 49.7 MB | 125 MB |

- RAM đỉnh rt 8.69 MB (+12.7%) trong lần verify là dao động lấy mẫu: bench chỉ chạy `rt send`, không
  đụng code export/import. Chạy lại `bench-mem.ps1` 3 lần ra 7.70–7.73 MB (±0% so với trước).
- GUI ws idle/big tăng 2–3 MB, nhưng private giảm một nửa; các số này dao động mạnh giữa các lần chạy
  (report 010 ghi priv 52–110 MB), hộp thoại mới chỉ tốn RAM khi mở. Không có thay đổi ở đường vẽ
  thường xuyên ngoài 2 nút trên thanh trên cùng.
- Binary +0.12 MB mỗi binary: code XML + Postman (serde derive cho struct Postman).
- RAM khi import: cây tạm (phần tử XML / `serde_json::Value` cho Postman) tồn tại trong lúc đọc, rồi
  chuỗi được **move** sang collection (không chép body). Export ghi thẳng ra một `String`; Postman
  dùng struct mượn `&str`.

## Dependency mới (và lý do)

Không có. XML tự viết thay vì thêm `quick-xml`.

## Rủi ro / việc còn lại

- Postman: auth khác bearer (basic, apikey, oauth2…), script, body file/graphql chưa hỗ trợ → bỏ và
  cảnh báo. Môi trường Postman (file `.postman_environment.json` riêng) chưa nhập được.
- Header của rest_tool chưa có cờ bật/tắt nên header tắt trong Postman bị bỏ (có cảnh báo).
- XML là định dạng riêng của rest_tool (không phải chuẩn XML của công cụ khác).
- Ô đường dẫn Export là ô gõ tay (hộp thoại hệ điều hành hiện chỉ có kiểu "mở file").
- Chưa thử bấm trên app thật; GUI được kiểm bằng test render egui + test state.

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Thêm tính năng export/import theo 3 chuẩn json / xml / postman.

## Đã làm

- core: module `exchange` (JSON gốc, XML riêng tự viết, Postman v2.1/v2.0), `Collection::merge`
- CLI: `rt col export <file> <out> --format json|xml|postman`, `rt col import <file> <src> [--format] [--into]`
- GUI: nút Import… / Export… trên thanh trên cùng, chọn định dạng, nhập thành thư mục mới
- Không thêm crate

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp (nếu đổi giao diện)

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rt | 2.16 MB | 2.28 MB | 3 MB |
| RAM đỉnh rt | 7.71 MB | 7.70–7.73 MB (đo lại 3 lần) | 12 MB |
| binary rest-tool | 6.37 MB | 6.49 MB | 8 MB |
| GUI ws idle / big / sent | 6.5 / 7.3 / 12.2 MB | 9.3 / 9.7 / 11.1 MB | 40 MB |

## Rủi ro / còn lại

Postman: auth khác bearer, script, body file/graphql, header tắt bị bỏ (có cảnh báo). Chưa nhập file môi trường Postman.

## Cách tự thử

    git fetch origin
    git switch claude/20261202-export-import
    cargo run --release -p rest-tool
    cargo run -p rt -- col export my.json out.postman_collection.json --format postman
```

## Output verify

```text
==> bench
binary rt     : 2.28 MB (ngân sách 3 MB)
RAM đỉnh rt   : 8.69 MB (ngân sách 12 MB, 18 mẫu)
5000 request, trung bình 0.104 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      9.30      87.80   51.00      85
big       9.70      95.90   51.70      77
sent     11.10      88.30   49.70      74


binary rest-tool: 6.49 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.70
clippy    True    8.60
test      True   33.30
bench     True   56.10
bench-gui True  123.40


VERIFY: PASS
```

Đo lại `scripts/bench-mem.ps1` (3 lần):

```text
RAM đỉnh rt   : 7.73 MB (ngân sách 12 MB, 37 mẫu)
RAM đỉnh rt   : 7.7 MB (ngân sách 12 MB, 32 mẫu)
RAM đỉnh rt   : 7.7 MB (ngân sách 12 MB, 52 mẫu)
```
