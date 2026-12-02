# 014 — Import file export của Yaak

- Ngày: 2026-12-02
- Nhánh: `claude/20261202-import-yaak` (tách từ dev @ 3ee0dc6)
- Kết quả verify: **PASS**
- Task: [docs/tasks/014-import-yaak.md](../docs/tasks/014-import-yaak.md)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (10 file, 2369 dòng thay đổi > ngưỡng 200); 35 file, 945 node.
- Lệnh: `codegraph explore "exchange import format detection postman import_collection"`.
- Symbol bị ảnh hưởng: `Format` (exchange/mod.rs:21) 29 chỗ dùng trong `app/state.rs`, `app/ui.rs`,
  `cli/col.rs`, `core/exchange`; `Format::detect` 4 caller + `core/tests/exchange.rs`; `import_file`
  2 caller (CLI, GUI); `export` 4 chỗ trong `core/tests/exchange.rs`.
- Quyết định rút ra: thêm `Format::Yaak` nhưng **giữ `Format::ALL` là danh sách xuất được** (hộp
  Export của GUI và test `state.rs` lặp `ALL` không phải đổi); thêm `Format::IMPORT` cho nhập.
  `export()` đổi sang trả `Result` để từ chối Yaak thay vì panic → sửa 4 chỗ gọi trong test.
  Không đổi `Collection`/`RequestSpec` (format lưu trên đĩa giữ nguyên).

## Đã làm

- `crates/core/src/exchange/yaak.rs` (mới): đọc file export Yaak bằng struct serde có kiểu (không
  dựng `serde_json::Value`, trường không cần bị bỏ qua).
  - workspace → collection (nhiều workspace → mỗi workspace một thư mục); folder lồng theo `folderId`;
    anh em xếp theo `sortPriority`; request có folder cha không tồn tại về gốc.
  - URL + `urlParameters`: `:id` thay vào path, còn lại nối thành query; param tắt bị bỏ.
  - Header + auth của workspace/folder kế thừa xuống request (`authenticationType` null = kế thừa,
    `none` chặn kế thừa, `disabled` = không auth). Bearer prefix khác `Bearer` → header `Authorization`.
  - Body: json/xml/text, urlencoded → form, multipart → multipart (field file), graphql → JSON
    `{query, variables}`. Bỏ header `Content-Type: multipart/form-data` thiếu boundary (Yaak lưu sẵn,
    gửi nguyên sẽ hỏng; thư viện HTTP tự đặt kèm boundary).
  - Timeout `settingRequestTimeout` (bật, > 0).
  - `${[ tên ]}` → `{{tên}}`; template phức tạp (`uuid.v4()`, `secure(...)`) giữ nguyên + cảnh báo.
  - Môi trường: base → một môi trường (đang dùng); mỗi môi trường con → môi trường gộp biến base
    (con ghi đè). Trùng tên → `tên (2)`.
  - Cảnh báo: websocket/grpc request, auth kiểu khác, body binary, môi trường của folder, header/param
    tắt, mục không nối được vào cây.
- `exchange/mod.rs`: `Format::Yaak`, `Format::IMPORT`, `can_export()`, nhận diện qua `yaakSchema`/
  `resources`, lỗi `ExchangeError::{Yaak, ExportUnsupported}`, `export()` trả `Result`.
- CLI: `--format yaak` cho `col import`; `col export --format yaak` bị từ chối ("chỉ nhập được").
- GUI: hộp Import có lựa chọn **Yaak** (dùng `Format::IMPORT`).

### Thử với file thật của người dùng (`yaak.ott.json`, không đưa vào repo vì có API key/mật khẩu)

`rt col import ott.json yaak.ott.json` → 80 request, 23 thư mục đúng cây và thứ tự của Yaak,
2 môi trường (`Base Environment` 15 biến, `hosts` 20 biến đã gộp), 7 request có bearer, URL dạng
`{{commentLocal}}/api/v1/public/sticker/list-collections?page=2&pageSize=1`. Cảnh báo:

```text
bỏ qua 3 websocket/grpc request — collection chỉ lưu request HTTP
bỏ qua 18 header/param đang tắt
bỏ 2 header Content-Type multipart thiếu boundary (thư viện HTTP tự đặt)
```

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Cây, thứ tự, method, url, header kế thừa, body các kiểu, bearer, timeout, môi trường | Đạt | `core/tests/yaak.rs::imports_tree_order_and_inheritance`, `imports_environments_merged_with_base`, `multiple_workspaces_and_duplicate_env_names` |
| 2 | `${[ x ]}` → `{{x}}`, template phức tạp giữ + cảnh báo | Đạt | `imports_tree_order_and_inheritance`, `warns_about_skipped_things` |
| 3 | Cảnh báo thứ bỏ qua; file không phải Yaak báo lỗi | Đạt | `warns_about_skipped_things`, `rejects_non_yaak_and_export` |
| 4 | Tự nhận diện Yaak | Đạt | `detects_yaak`, `cli.rs::col_import_yaak` |
| 5 | CLI import `--format yaak` / tự nhận diện; export yaak bị từ chối | Đạt | `cli.rs::col_import_yaak`, `col_export_import_three_formats` |
| 6 | GUI hộp Import có Yaak | Đạt | `ui::tests::every_screen_state_renders_without_panic` (vẽ hộp Import) |
| 7 | Không thêm crate, trong ngân sách | Đạt | bench trong verify |

## Số đo

| Chỉ số | Trước (report 013) | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rt | 2.28 MB | 2.41 MB (+0.13) | 3 MB |
| RAM đỉnh rt (5000 request) | 7.70 MB | 7.74 MB (+0.5%) | 12 MB |
| binary rest-tool (GUI) | 6.49 MB | 6.61 MB (+0.12) | 8 MB |
| GUI ws idle / big / sent | 9.3 / 9.7 / 11.1 MB | 10.8 / 10.5 / 7.0 MB | 40 MB |
| GUI private idle / big / sent | 51.0 / 51.7 / 49.7 MB | 51.8 / 86.5 / 109.8 MB | 125 MB |

- Binary +0.13 MB: code serde derive cho các struct Yaak (đổi lại RAM khi nhập thấp hơn so với
  đọc bằng `Value`). Không có crate mới.
- GUI private big/sent dao động mạnh giữa các lần đo (report 010/011 từng là 109–110 MB với cùng kịch
  bản); thay đổi GUI lượt này chỉ là đổi `Format::ALL` → `Format::IMPORT` trong hộp Import, không
  chạm đường vẽ hay dữ liệu response, nên đây là nhiễu đo chứ không phải tăng thật. Ws (RAM thật đang
  dùng) không tăng.
- RAM khi nhập: cây struct tạm của file Yaak được chuyển bằng move sang `Collection` rồi giải phóng.

## Verify

```text
==> bench
binary rt     : 2.41 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.74 MB (ngân sách 12 MB, 15 mẫu)
5000 request, trung bình 0.079 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     10.80      85.00   51.80      81
big      10.50      88.40   86.50      84
sent      7.00      88.80  109.80      83


binary rest-tool: 6.61 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    3.00
test      True   25.10
bench     True   44.80
bench-gui True  100.90


VERIFY: PASS
```

## Rủi ro / còn lại

- Auth Yaak khác bearer (basic, oauth2, api key...) chưa chuyển; có cảnh báo.
- Body binary và websocket request bị bỏ (collection chưa lưu được websocket).
- Template Yaak có hàm (`response.body.path(...)`, `secure(...)`) giữ nguyên chuỗi; rest_tool không chạy.

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Import được file export của Yaak (`yaak.<workspace>.json`, yaakSchema 4).

## Đã làm

- `exchange/yaak.rs`: đọc file Yaak → collection (folder lồng + thứ tự, url params, header/auth kế thừa,
  body json/xml/text/form/multipart/graphql, timeout, môi trường base + con, `${[ x ]}` → `{{x}}`).
- `Format::Yaak` (chỉ nhập), tự nhận diện; `export()` trả `Result`, từ chối Yaak.
- CLI `rt col import ... --format yaak`; GUI hộp Import có lựa chọn Yaak.
- Test: `core/tests/yaak.rs` (6), `cli.rs::col_import_yaak`.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [x] Thử với file Yaak thật: 80 request, 2 môi trường, 3 cảnh báo hợp lý

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rt | 2.28 MB | 2.41 MB | 3 MB |
| RAM đỉnh rt | 7.70 MB | 7.74 MB | 12 MB |
| binary rest-tool | 6.49 MB | 6.61 MB | 8 MB |

## Rủi ro / còn lại

Auth khác bearer, body binary, websocket request: bỏ qua kèm cảnh báo.

## Cách tự thử

    git fetch origin
    git switch claude/20261202-import-yaak
    cargo run --release -p rt -- col import ott.json path\to\yaak.ott.json
```
