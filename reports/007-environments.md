# 007 — Biến môi trường (`{{base_url}}`)

- Ngày: 2026-12-01
- Yêu cầu: "thêm tính năng cấu hình biến môi trường"
- Nhánh: `claude/20261201-bien-moi-truong` (tách từ `dev` @ `d0f4252`, đã pull)
- Kết quả verify: **PASS** (`verify.ps1` đầy đủ, 128 test)
- Task: [docs/tasks/007-environments.md](../docs/tasks/007-environments.md)

## Phân tích CodeGraph (trước khi code)

- `codegraph-sync.ps1`: **đã sync** (13 file, 1357 dòng thay đổi > ngưỡng 200).
- `explore "Collection model, prepare request, load/save, GUI state"`.
- `impact Collection`: **103 symbol** (mọi method collection, CLI `col`, app state) → thêm trường bằng
  `serde(default, skip_serializing_if)`, không đổi chữ ký hàm có sẵn. Chỉ một struct literal
  (`Collection::new`) phải sửa.
- `impact AppState::send`: 33 (dispatch, shortcuts, 2 test) → chỉ thay biến trên spec trước khi đẩy vào outbox.
- `impact copy_as_curl`: 5 (2 test) → thay biến trước `to_curl`; không có môi trường thì kết quả không đổi.
- `impact top_bar`, `impact dialogs`: 5 mỗi cái, chỉ trong `ui.rs`.
- `affected` (collection.rs, state.rs, col.rs): `cli/tests/cli.rs`, `core/tests/{collection,curl,http}.rs`.
- Quyết định: logic thay biến nằm ở module mới `core/src/env.rs`, dùng chung cho CLI và GUI; môi trường
  lưu trong chính file collection (ADR 0003); thay biến lúc gửi trên bản spec đã có sẵn (sửa tại chỗ),
  không sửa request đã lưu.

## Đã làm

### Core
- `env.rs` (mới): `Variable` (tên, giá trị, bật/tắt), `Environment` (`get`/`set`/`unset`),
  `substitute` (trả `Cow`: chuỗi không có `{{` không bị cấp phát lại), `resolve` (URL, header, body,
  form, token Bearer; trả danh sách biến thiếu).
- `Collection`: `environments`, `active_env` (không ghi ra file khi rỗng → file cũ giữ nguyên);
  `add_environment`, `remove_environment` (xoá môi trường đang dùng thì bỏ chọn), `set_active_env`,
  `active_environment`, `variables`, `resolve`. Lỗi mới: `EnvExists`, `EnvNotFound`, `EnvNameEmpty`;
  file có hai môi trường trùng tên → lỗi `Parse`.
- `curl.rs`: import `curl '{{base_url}}/x'` không tự thêm `http://` nữa (lỗi do test CLI phát hiện).

### CLI
- `rt col env ls | add | rm | set <env> <tên> <giá trị> | unset | use [<env>]`.
- `rt col run ... --env <tên>` (dùng môi trường khác cho một lần chạy), `--var tên=giá trị` (ghi đè, lặp lại được).
- Thiếu biến: `{"error": "thiếu biến: a, b (môi trường: Dev)"}`, exit 1, không gửi.

### Giao diện
- Thanh trên: ô chọn môi trường đang dùng ("Không có môi trường" / Dev / …) và nút **Biến…**.
- Hộp thoại **Môi trường**: danh sách môi trường (✓ = đang dùng), thêm/đổi tên/xoá môi trường, ô
  "Đang dùng", bảng biến (bật/tắt, tên, giá trị, xoá, "+ Biến"). Sửa trên bản nháp, **OK** mới ghi vào
  collection; tên trống/trùng thì báo lỗi và giữ hộp thoại. Đổi tên môi trường đang dùng không mất lựa chọn.
- **Gửi** và **Copy as cURL** dùng biến của môi trường đang dùng. Thiếu biến: vẫn gửi (giống Postman)
  nhưng thanh trạng thái báo "Thiếu biến: … (môi trường: …)".
- Rê chuột vào URL có `{{…}}`: hiện URL sau khi thay và biến còn thiếu (chỉ tính khi đang rê).

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | File cũ đọc được, ghi lại y nguyên | Đạt | `old_collection_file_without_environments_still_loads_and_saves_unchanged` |
| 2 | Round-trip môi trường, biến tắt, `active_env` | Đạt | `environments_and_active_env_round_trip_through_json` |
| 3 | Thêm/xoá/chọn; lỗi rõ ràng; xoá môi trường đang dùng thì bỏ chọn | Đạt | `add_remove_and_select_environment`, `duplicate_environment_names_in_file_are_rejected` |
| 4 | Thay biến đúng quy tắc trên mọi trường; đổi môi trường đổi kết quả | Đạt | 8 test trong `env.rs`, `resolve_uses_active_environment_and_switching_changes_result` |
| 5 | Chuỗi không có `{{` không bị sao chép | Đạt | `text_without_braces_is_borrowed_not_copied` |
| 6 | CLI `col env …`, `run --env/--var`, thiếu biến → lỗi JSON | Đạt | `col_env_configure_and_run_with_variables` (gửi thật tới testkit) |
| 7 | curl `{{base_url}}/x` không bị thêm `http://` | Đạt | `url_starting_with_variable_gets_no_scheme_prefix` |
| 8 | GUI: chọn môi trường, hộp thoại bản nháp | Đạt | `environments_dialog_draft_applies_only_on_ok_and_keeps_active_on_rename`, `top_bar_shows_active_environment_and_resolved_url_renders`, `every_screen_state_renders_without_panic` |
| 9 | GUI: Gửi / Copy as cURL dùng biến; thiếu biến thì báo | Đạt | `send_and_copy_curl_use_active_environment_without_changing_saved_request`, `missing_variables_are_reported_but_request_is_still_sent` |
| 10 | Ngân sách RAM/binary | Đạt | `verify.ps1` |

Chưa kiểm tra bằng mắt trên app thật (chưa chụp màn hình); giao diện được kiểm bằng test egui không cửa sổ.

## Số đo

| Chỉ số | Trước (dev d0f4252) | Sau | Ngân sách |
|--------|--------------------|-----|-----------|
| `rt.exe` | 2.06 MB (report 005) | 2.15 MB (+4%, thêm lệnh `col env`) | 3 MB |
| `rt` RAM đỉnh | 7.6 MB (report 005) | 7.67 MB (+1%) | 12 MB |
| `rest-tool.exe` | 6.24 MB | 6.29 MB (+1%) | 8 MB |
| GUI WS đỉnh (rảnh / 1.000 req / gửi) | 124.0 / 108.5 / 110.3 MB | 108.8 / 111.6 / 110.5 MB | 130 MB |
| GUI WS ổn định (rảnh / 1.000 req / gửi) | 87.8 / 108.5 / 110.3 MB | 108.3 / 67.1 / 79.8 MB | 130 MB |

Cột "Trước" của GUI đo lại trên `dev` ngay lúc này (worktree tạm, cùng máy). Số WS **ổn định** dao động
mạnh giữa các lần chạy (cùng một bản `dev`: rảnh 50 MB ở report 005, 87.8 MB hôm nay) vì Windows cắt
working set vào thời điểm khác nhau; nên so **WS đỉnh**, hai bản ngang nhau (chênh dưới 3%, trừ lúc rảnh
bản mới còn thấp hơn). Thay đổi này không giữ thêm dữ liệu lớn: môi trường là vài chuỗi trong collection;
khi gửi, spec vốn đã được tạo mới, chỉ những chuỗi có `{{` mới cấp phát lại. Hộp thoại sao chép danh sách
môi trường (nhỏ) chỉ khi đang mở.

## Dependency mới

Không có.

## Rủi ro / còn lại

- Chỉ có biến theo môi trường; chưa có biến cấp collection/thư mục, biến toàn cục, biến bí mật (ẩn giá trị).
- Giá trị biến lưu chữ thường trong file collection (token sẽ nằm trong file); cần biến bí mật thì làm task riêng.
- `rt send` (không dùng collection) chưa có `--var`.
- GUI vẫn gửi khi thiếu biến (có báo lỗi); CLI thì dừng. Đây là chủ ý (CLI dùng trong script nên nghiêm hơn).

## Gợi ý mô tả PR

Tiêu đề: `Biến môi trường {{tên}}: CLI col env, chọn môi trường và hộp thoại Biến trong GUI`

```markdown
## Yêu cầu

"thêm tính năng cấu hình biến môi trường" (task 007 trong ROADMAP).

## Đã làm

- Core: module `env.rs` (thay `{{tên}}` trong URL, header, body, form, token); collection có
  `environments` + `active_env` (file cũ không đổi).
- CLI: `rt col env ls|add|rm|set|unset|use`, `rt col run --env --var`; thiếu biến → lỗi JSON.
- GUI: chọn môi trường ở thanh trên, hộp thoại "Biến…" sửa môi trường/biến; Gửi và Copy as cURL dùng biến.
- Sửa: import curl có URL `{{base_url}}/x` không bị thêm `http://`.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, 128 test, bench)
- [ ] Đã thử trên app thật / ảnh chụp

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| rt.exe | 2.06 MB | 2.15 MB | 3 MB |
| rt RAM đỉnh | 7.6 MB | 7.67 MB | 12 MB |
| rest-tool.exe | 6.24 MB | 6.29 MB | 8 MB |
| GUI WS đỉnh (rảnh/1.000 req/gửi) | 124 / 108.5 / 110.3 MB | 108.8 / 111.6 / 110.5 MB | 130 MB |

## Rủi ro / còn lại

Chưa có biến cấp collection/toàn cục/bí mật; giá trị biến lưu chữ thường trong file.

## Cách tự thử

git fetch origin
git switch claude/20261201-bien-moi-truong
cargo run --release -p rest-tool
```

Tạo PR: https://github.com/tuanld241198/rest_tool/compare/dev...claude/20261201-bien-moi-truong?expand=1

## Output verify

```text
==> bench
binary rt     : 2.15 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.67 MB (ngân sách 12 MB, 36 mẫu)
5000 request, trung bình 0.122 ms/request
Trong ngân sách.
==> bench-gui

scenario  ws_mb ws_peak_mb priv_mb samples
--------  ----- ---------- ------- -------
idle     108.30     108.80  108.00      81
big       67.10     111.60   50.50      84
sent      79.80     110.50   61.20      76


binary rest-tool: 6.29 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.50
clippy    True    4.10
test      True   21.10
bench     True   46.00
bench-gui True  113.50


VERIFY: PASS
```
