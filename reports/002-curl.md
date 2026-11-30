# 002 — Chuyển request ↔ lệnh curl

- Ngày: 2026-11-30
- Kết quả verify: **PASS**
- Commit: (commit "Task 002: chuyển request ↔ curl")

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: bỏ qua (0 file, 0 dòng thay đổi kể từ lần sync trước)
- Lệnh đã chạy: `explore "RequestSpec Header parse model serialization"`, `impact RequestSpec`,
  `affected crates/core/src/model.rs crates/cli/src/main.rs`
- Symbol bị ảnh hưởng: `RequestSpec` có 23 chỗ phụ thuộc (http.rs, cli, 8 test), `Header` có 5.
- Quyết định rút ra: không đổi `RequestSpec`/`Header`; toàn bộ logic curl nằm trong module mới
  `core/src/curl.rs`. Test cần chạy lại: `core/tests/http.rs`, `cli/tests/cli.rs`.

## Đã làm

- `core/src/curl.rs`:
  - `to_curl`: lệnh bash một dòng, nháy đơn. Bỏ `-X` khi trùng mặc định của curl, HEAD dùng `-I`,
    header rỗng viết `X;`, body dùng `--data-raw`, timeout thành `--max-time` (giây).
  - `parse_curl`: tách token kiểu bash (nháy đơn/kép, `$'...'`, `\` xuống dòng) và kiểu cmd của
    Chrome (`^`, rồi quy tắc argv của Windows). Hiểu khoảng 30 cờ; cờ không hỗ trợ thành cảnh báo.
  - `base64` và `percent_encode` tự viết, không thêm dependency cho core.
- `testkit`: route `ANY /inspect` trả JSON mô tả đúng request nhận được (giữ thứ tự header).
- CLI: `rt to-curl [file|-]` in `{"curl": ...}`; `rt from-curl [lệnh|-]` in `{"request", "warnings"}`.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Định dạng xuất bash, escape nháy đơn | Đạt | `to_curl_simple_get`, `to_curl_escapes_single_quotes_and_orders_flags`, `to_curl_omits_default_method_and_uses_dash_i_for_head` |
| 2 | Curl thật nhận đúng method, uri, header, body | Đạt | `real_curl_receives_exactly_what_to_curl_describes` (5 request: Unicode, `'`, `"`, `$`, backtick, `\`, xuống dòng, tab, `@`, body rỗng, header rỗng) |
| 3 | Round-trip `parse(to_curl(x)) == x` | Đạt | `parse_of_to_curl_round_trips` (7 request) |
| 4 | Quoting bash | Đạt | `bash_quoting_variants`, `chrome_bash_sample` |
| 5 | Định dạng cmd của Chrome | Đạt | `chrome_cmd_sample` |
| 6 | Các cờ | Đạt | `explicit_method_and_attached_short_values`, `data_urlencode_forms`, `json_flag_sets_headers`, `get_flag_moves_data_to_query`, `head_user_agent_referer_cookie_user_url_timeout`, `curl_exe_and_path_prefix_accepted` |
| 7 | Hành vi giống curl (POST mặc định, Content-Type form, nối `&`, thêm `http://`) | Đạt | `data_implies_post_and_form_content_type`, `head_user_agent_...` |
| 8 | Cờ không hỗ trợ thành cảnh báo | Đạt | `unsupported_flags_become_warnings`, `header_removal_syntax_is_warned_not_sent` |
| 9 | Lỗi rõ ràng | Đạt | `errors_are_clear` |
| 10 | CLI `to-curl`, `from-curl` | Đạt | 4 test mới trong `cli/tests/cli.rs` |
| 11 | Không thêm dependency cho core, trong ngân sách | Đạt | bench bên dưới |

Kiểm tra độ tin cậy của test: tạm đổi `--data-raw` thành `-d` trong `to_curl` thì test chạy curl
thật fail ngay (`curl: Failed to open not-a-file`); đã hoàn tác.

Tổng test toàn workspace: 41 (7 unit core, 18 curl, 8 http, 8 cli), tất cả pass.

## Số đo (từ `target/bench/latest.json`)

| Chỉ số | Giá trị | Trước task | Ngân sách |
|--------|---------|-----------|-----------|
| Kích thước `rt.exe` | 1.80 MB | 1.68 MB | 10 MB |
| RAM đỉnh, 5000 request | 7.98 MB | 7.42 MB | 30 MB |
| Trung bình / request | 0.098 ms | 0.085 ms | — |

RAM đỉnh lấy mẫu nên dao động khoảng ±0.5 MB giữa các lần chạy.

## Dependency mới (và lý do)

| Crate | Dùng ở | Lý do |
|-------|--------|-------|
| serde_json | testkit | Route `/inspect` trả JSON. Chỉ dùng trong test/bench, không vào `rt` |

## Rủi ro / việc còn lại

- Mẫu "Copy as cURL (cmd)" của Chrome được dựng theo định dạng tôi biết, chưa đối chiếu với output
  thật của một bản Chrome cụ thể. Nên thử dán một lệnh thật từ Chrome khi có UI.
- Chưa xuất được kiểu cmd/PowerShell: lệnh xuất ra là kiểu bash, chạy trong PowerShell sẽ sai quote.
  Trên Windows nên chạy trong Git Bash hoặc WSL.
- Chưa hỗ trợ multipart `-F`, đọc `@file`, `-k` (đều trả cảnh báo).
- Test tiêu chí 2 cần có `curl` trong PATH (có sẵn trên Windows 10+ và runner Ubuntu của GitHub).

## Output verify

```text
binary rt     : 1.8 MB (ngân sách 10 MB)
RAM đỉnh rt   : 7.98 MB (ngân sách 30 MB, 34 mẫu)
5000 request, trung bình 0.098 ms/request
Trong ngân sách.

step     ok seconds
----     -- -------
fmt    True    0.40
clippy True    1.90
test   True    6.80
bench  True   33.70

VERIFY: PASS
```
