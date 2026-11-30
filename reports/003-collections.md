# 003 — Gom request theo thư mục (collection)

- Ngày: 2026-11-30
- Kết quả verify: **PASS**
- Commit: (commit "Task 003: collection")

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (7 file, 1360 dòng thay đổi từ task 002, vượt ngưỡng 200)
- Lệnh đã chạy: `callers parse_curl`, `callees run`
- Symbol bị ảnh hưởng: chỉ `run` trong `cli/src/main.rs` (một `match` gọi mọi lệnh).
- Quyết định rút ra: lệnh collection đặt trong module riêng `cli/src/col.rs` để `run` không phình;
  `core` thêm module mới `collection.rs`, không sửa `RequestSpec`.

## Đã làm

- `core/src/collection.rs`: `Collection { version, name, items }`, `Item = Folder | Request`
  (serde tag `type`; request nhúng thẳng các trường của `RequestSpec`).
  - Thao tác theo id: `add_folder`, `add_request`, `rename`, `remove`, `move_item`, `get`, `request`,
    `locate`, `path_of`, `find_by_path`, `ensure_folder_path` (như `mkdir -p`), `walk`.
  - Không giữ chỉ mục phụ trong RAM; id mới = id lớn nhất + 1 (tính khi cần).
  - `load`/`save`: kiểm tra `version` trước, phát hiện id trùng; ghi file tạm → `sync_all` → đổi tên.
- CLI `rt col`: `new`, `ls`, `mkdir`, `add --curl|--spec`, `rm`, `mv [--index]`, `rename`, `show`, `run`.
- Siết ngân sách trong `scripts/budgets.json`: binary 10 → **3 MB**, RAM 30 → **12 MB**, để bắt được
  RAM tăng dần (quy tắc RAM-first).

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Tạo lồng nhiều cấp, id duy nhất | Đạt | `create_nested_with_unique_ids`, `add_into_request_or_missing_parent_fails` |
| 2 | Đổi tên, xoá (kèm con), lấy theo id, đường dẫn | Đạt | `rename_remove_and_path` |
| 3 | Di chuyển, đổi vị trí, chặn chuyển vào chính nó/con | Đạt | `move_between_folders_and_reorder`, `cannot_move_folder_into_itself_or_descendant` |
| 4 | Giữ thứ tự qua lưu/đọc | Đạt | `save_and_load_round_trip_keeps_order_and_fields` |
| 5 | Round-trip, JSON có thụt lề | Đạt | như trên; `minimal_hand_written_file_uses_defaults` |
| 6 | Ghi an toàn, lỗi giữa chừng giữ file cũ | Đạt | `failed_write_keeps_old_file_and_leaves_no_temp` (giả lập lỗi ngay trước khi đổi tên) |
| 7 | File hỏng / sai version / id trùng → lỗi rõ, không ghi đè | Đạt | `bad_files_give_clear_errors`, `col_errors_do_not_touch_file` |
| 8 | Tìm theo đường dẫn | Đạt | `find_by_path_and_ensure_folder_path` |
| 9 | CLI `rt col` | Đạt | `col_full_workflow` (new → mkdir → add curl/spec → ls → run qua mock → show → mv → rename → rm) |
| 10 | 1.000 request < 1 s, file < 500 KB | Đạt | `thousand_requests_save_and_load_fast_and_small`: **384 KB, 65 ms** (bản debug) |
| 11 | Ngân sách đạt, RAM tăng ≤ 5% | Đạt | bench bên dưới |

Tổng test toàn workspace: 54, tất cả pass.

Có một test viết sai kỳ vọng lúc đầu: chuyển `Users` vào `List` (nằm trong `Users`) trả
`MoveIntoItself`, đúng hơn `NotAFolder` mà test mong đợi. Đã sửa test và thêm ca `NotAFolder` đúng nghĩa.

## Số đo

| Chỉ số | Giá trị | Trước task | Ngân sách mới |
|--------|---------|-----------|---------------|
| Kích thước `rt.exe` | 1.98 MB | 1.80 MB (+10%) | 3 MB |
| RAM đỉnh, 5000 request | 7.56–8.11 MB (3 lần đo) | 7.98 MB (±0%) | 12 MB |

Binary tăng 0.18 MB do thêm 9 lệnh con của clap và code collection. RAM không đổi vì đường gửi
request không dùng collection.

## Dependency mới (và lý do)

| Crate | Dùng ở | Lý do |
|-------|--------|-------|
| serde_json | core (trước chỉ là dev-dependency) | Đọc/ghi file collection. `rt` vốn đã có serde_json nên binary gần như không đổi vì nó |

## Rủi ro / việc còn lại

- Tên chứa `/` không thao tác được qua CLI (GUI không bị ảnh hưởng vì dùng id).
- Tên trùng trong cùng thư mục được phép; CLI lấy item đầu tiên.
- Id có thể được dùng lại sau khi xoá item có id lớn nhất. GUI phải bỏ chọn khi xoá (sẽ làm ở task 004).
- Chưa đo RAM khi mở collection lớn trong GUI, sẽ đo ở task 004.

## Output verify

```text
5000 request, trung bình 0.102 ms/request
Trong ngân sách.

step     ok seconds
----     -- -------
fmt    True    0.40
clippy True    0.80
test   True    7.60
bench  True   39.30

VERIFY: PASS
```
