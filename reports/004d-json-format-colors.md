# 004d — Tự định dạng JSON trong body request, tô màu JSON

- Ngày: 2026-12-01
- Yêu cầu: "tạo tính năng auto-beauty cho body request khi nó là json và tô màu cho các field key của
  response trả về để dễ nhìn hơn"
- Nhánh: `claude/20261201-json-dep-mau-key` (tách từ `origin/dev`)
- Kết quả verify: **PASS** (`scripts/verify.ps1` đầy đủ, gồm bench CLI và GUI)

## Phân tích CodeGraph (bổ sung sau, 2026-12-01)

**Bước này bị bỏ qua lúc bắt đầu task**, sai quy trình. Đã chạy bổ sung trên code của nhánh, so với
gốc `31528ed`, trước khi người dùng review.

- `codegraph-sync.ps1`: **đã sync** (17 file, 4.163 dòng thay đổi kể từ lần sync trước). Index: 23 file,
  491 node.
- File sửa: `crates/app/src/{json.rs (mới), state.rs, ui.rs, theme.rs, main.rs}`, `crates/app/Cargo.toml`.

| Symbol đã sửa | Ảnh hưởng (CodeGraph) | Kiểm tra lại |
|---|---|---|
| `ResponseView` / `from_data` (bỏ `serde_json::Value`, thêm `is_json`) | 9 symbol: `receive`, `App::logic`, các test `huge_body_is_truncated_for_display`, `send_queues_one_job_...`, `ctrl_f_searches_response_body`, `every_screen_state_renders_without_panic` | Đều là test hiện có và vẫn pass; thêm `response_json_keeps_server_key_order` |
| `AppState::select` (thêm định dạng body) | 15 caller: `sidebar` (bấm request), `main` (`RT_GUI_SELECT_PATH`), `new_request`, các test | `new_request` tạo body rỗng nên định dạng không làm gì; thêm `selecting_request_with_compact_json_body_formats_it` (không bật "chưa lưu") |
| `Editor::format_body_json` (mới) | 4 caller: `editor` (ui.rs, 2 chỗ: nút và dán/rời ô), `import_curl`, `select` | Mỗi caller có test: `pasting_json_into_body_formats_it`, `typing_json_is_formatted_only_after_leaving_the_field`, `import_curl_formats_json_body_but_not_form_body`, test `select` ở trên |
| `import_curl` | 8 symbol, gồm `pasting_curl_into_focused_url_field_imports_it` | Test này **fail** sau khi đổi (body giờ đã định dạng). Đã cập nhật kỳ vọng đúng với hành vi mới |
| `response_panel`, `editor` (ui.rs) | 5 symbol mỗi hàm (`draw` và các test vẽ UI) | `every_screen_state_renders_without_panic`, `code_job_colors_json_keys_and_keeps_search_marks`, ảnh chụp thật |

Hạn chế của CodeGraph phát hiện được khi làm:

- `codegraph affected` chỉ liệt kê test trong `crates/*/tests/`, **bỏ sót test viết trong `src`**
  (`#[cfg(test)] mod tests`). Toàn bộ test của crate `app` thuộc loại này, nên khi sửa `app` phải chạy
  `cargo test -p rest-tool`, không dựa vào `affected`.
- `impact` tra theo tên nên lẫn các symbol trùng tên (`Editor` với hàm `editor`), ra 45 symbol trải
  sang cả `core/http.rs` và `testkit`. Cần xem chi tiết bằng `callers` để lọc.

Quyết định rút ra: không có caller nào ngoài những chỗ đã kiểm tra. Không cần sửa thêm code; giữ
nguyên thay đổi hiện tại.

## Đã làm

- `crates/app/src/json.rs` (mới):
  - `tokenize`: tách JSON thành key / chuỗi / số / true-false-null / dấu câu. Chịu được JSON dở dang
    hoặc bị cắt (body lớn chỉ hiện phần đầu), không panic, luôn cắt đúng ranh giới ký tự UTF-8.
  - `pretty`: định dạng lại (thụt 2 dấu cách) bằng cách sắp lại token. **Giữ nguyên thứ tự key, giá trị
    số và escape**; chỉ khoảng trắng thay đổi.
  - `is_valid`: kiểm tra JSON bằng `serde_json` + `IgnoredAny`, không dựng cây dữ liệu nên gần như không tốn RAM.
- Body request tự định dạng khi body là JSON object/array hợp lệ:
  - khi **dán** vào ô body;
  - khi **rời ô** body (không định dạng lúc đang gõ, để con trỏ không nhảy);
  - khi **nhập lệnh curl** (dán vào ô URL hoặc nút Import cURL);
  - khi **mở request** có body JSON viết liền. Chỉ đổi khoảng trắng nên không bật "chưa lưu";
  - nút **Định dạng JSON**, và dòng "JSON chưa hợp lệ" khi body bắt đầu bằng `{`/`[` nhưng sai cú pháp.
- Tô màu JSON trong **response** và trong **ô body request**: key xanh dương, chuỗi xanh lá, số cam,
  true/false/null tím, dấu câu xám. Có màu riêng cho giao diện tối. Tô màu kết hợp được với tô sáng
  tìm kiếm Ctrl+F: chỗ khớp giữ màu chữ và thêm nền vàng/cam.

## Sửa lỗi phát hiện được trong lúc làm

Trước đây response JSON được định dạng qua `serde_json::Value`, vốn **sắp xếp lại key theo thứ tự chữ
cái**, nên hiển thị sai thứ tự server trả về (và có thể làm tròn số rất lớn). Nay dùng `json::pretty`,
giữ nguyên thứ tự. Test: `response_json_keeps_server_key_order`.

## Test

| Test | Kiểm tra |
|------|----------|
| `json::tokenize_marks_keys_strings_numbers_literals` | phân loại token, chuỗi trong mảng không phải key |
| `json::tokenize_covers_whole_text_even_when_truncated_or_odd` | JSON cắt dở, escape, ký tự lạ, rỗng: phủ kín và đúng ranh giới UTF-8 |
| `json::escaped_quote_in_key_still_key` | key có `\"` |
| `json::pretty_keeps_key_order_numbers_and_escapes` | thứ tự key, `2.50`, số 23 chữ số, `é`, `{}`/`[]` |
| `json::pretty_is_idempotent_and_valid` | định dạng 2 lần như 1 lần, kết quả vẫn hợp lệ |
| `json::invalid_or_scalar_json_is_not_formatted` | không đụng vào form-data, JSON sai, giá trị đơn |
| `state::response_json_keeps_server_key_order` | lỗi thứ tự key ở trên |
| `state::format_body_json_only_touches_valid_json` | chỉ định dạng JSON hợp lệ |
| `state::import_curl_formats_json_body_but_not_form_body` | `--json` được định dạng, `-d a=1&b=2` giữ nguyên |
| `state::selecting_request_with_compact_json_body_formats_it` | mở request JSON viết liền, không bật "chưa lưu" |
| `ui::code_job_colors_json_keys_and_keeps_search_marks` | màu key/chuỗi/số, chỗ khớp tìm kiếm giữ màu chữ + có nền |
| `ui::pasting_json_into_body_formats_it` | dán JSON vào ô body (sự kiện dán thật của egui) |
| `ui::typing_json_is_formatted_only_after_leaving_the_field` | đang gõ không định dạng, rời ô mới định dạng |

Kiểm tra bằng mắt trên app thật (chụp `PrintWindow`, sáng và tối): body request đã định dạng và tô màu;
response tô màu; server nhận đúng body đã định dạng (body được gửi lại trong response).

Tổng test: **91**, tất cả pass.

## Số đo

| | Trước (004c) | Sau | Ngân sách |
|---|---|---|---|
| `rest-tool.exe` | 6.19 MB | 6.18 MB | 8 MB |
| GUI rảnh / 1.000 req / sau khi gửi (WS ổn định) | 99.4 / 73.5 / 105.5 MB | 115.5 / 82.6 / 114.1 MB | 130 MB |
| GUI private (rảnh / 1.000 req / gửi) | 82.0 / 56.6 / 104.9 MB | 109.1 / 65.5 / 109.8 MB | 125 MB |
| `rt` | 1.98 MB, 7.6 MB | 1.98 MB, 7.6 MB | 3 / 12 MB |

Số GUI dao động mạnh giữa các lần đo do driver GPU (ví dụ cùng bản này, lần đo trước đó cho
104.6 / 63.8 / 106.3 MB). Tính năng không giữ dữ liệu thêm: tô màu được tính mỗi lần vẽ, không lưu danh
sách token; định dạng thay body bằng bản đẹp (không giữ hai bản).

## Rủi ro / còn lại

- Body trên 256 KB không tô màu (tô màu tạo một đoạn văn bản cho mỗi token mỗi lần vẽ, để tránh giật).
- Body request JSON được gửi đi ở dạng đã định dạng (có xuống dòng, thụt lề). Về JSON là tương đương,
  nhưng nếu server so sánh từng byte (ví dụ kiểm tra chữ ký HMAC của body) thì cần lưu ý.
- Nhánh này tách từ `origin/dev` trước khi PR quy trình được merge, nên skill `/tao-pr` và hook chặn
  `dev` chưa có trên nhánh này. Các bước của quy trình được làm tay.

## Gợi ý mô tả PR

Tiêu đề: `Tự định dạng JSON trong body request, tô màu JSON trong response`. Phần mô tả có thể chép
các mục "Đã làm", "Sửa lỗi phát hiện được trong lúc làm", "Test", "Số đo" và "Rủi ro / còn lại" ở trên.
Tạo PR: https://github.com/tuanld241198/rest_tool/compare/dev...claude/20261201-json-dep-mau-key?expand=1

## Biến môi trường mới (chụp màn hình tự động)

`RT_GUI_TAB=body`: mở sẵn tab Body của editor.

## Output verify

```text
binary rt     : 1.98 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.56 MB (ngân sách 12 MB, 13 mẫu)
idle     115.50     115.50  109.10      76
big       82.60     119.00   65.50      77
sent     114.10     114.10  109.80      77
binary rest-tool: 6.18 MB (ngân sách 8 MB)
fmt       True    0.40
clippy    True    0.70
test      True    4.20
bench     True    0.90
bench-gui True   82.50
VERIFY: PASS
```
