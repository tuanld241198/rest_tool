# 005 — Tab Auth (Bearer/JWT), chọn kiểu body, Content-Type tự động

- Ngày: 2026-12-01
- Yêu cầu: (1) tab Auth chọn kiểu bảo mật, trước mắt JWT token; curl đã có thì dùng của curl.
  (2) Body chọn kiểu text/json/xml/multipart… (3) Content-Type tự xác định theo body.
- Nhánh: `claude/20261201-auth-body-type` (tách từ `dev` @ `f0a942d`, đã pull)
- Kết quả verify: **PASS** (`verify.ps1` đầy đủ, 109 test)

## Phân tích CodeGraph

- sync: bỏ qua (0 file đổi kể từ lần sync trước).
- `impact RequestSpec`: **105 symbol / 15 file** (core model/http/curl/collection, cli, app, 4 file test).
- Struct literal `RequestSpec { .. }`: chỉ **6 chỗ** (model `get`, `parse_curl`, `Editor::to_spec`,
  `rt send`, 2 helper trong test).
- Quyết định: **thêm** trường `auth`, `body_kind`, `form` vào `RequestSpec` (serde default +
  `skip_serializing_if`) và `impl Default`; **giữ** `body: Option<String>`. File collection cũ đọc được,
  file mới không phình, chỉ sửa 6 chỗ thay vì 105. Gom toàn bộ logic "header tự động + body theo kiểu"
  vào module mới `core/src/prepare.rs`, dùng chung cho `HttpClient`, `to_curl`, giao diện, CLI.

## Đã làm

### Core
- `model.rs`: `Auth::Bearer { token }`, `BodyKind` (None/Text/Json/Xml/Form/Multipart), `FormField`
  (tên, giá trị hoặc đường dẫn file, bật/tắt).
- `prepare.rs` (mới):
  - `effective_kind`: kiểu đã chọn, hoặc tự nhận diện theo Content-Type tự đặt, rồi theo nội dung (JSON
    hợp lệ → json, `<` → xml, còn lại → text, rỗng → không có).
  - `auto_headers` / `final_headers`: thêm `Authorization: Bearer …` và `Content-Type` theo kiểu body,
    **chỉ khi người dùng chưa tự đặt header cùng tên** (header tự đặt luôn thắng).
  - `payload`: body nguyên văn, form mã hoá `a=1&b=2`, hoặc các phần multipart.
- `http.rs`: gửi theo `final_headers` + `payload`; multipart qua reqwest (`feature = "multipart"`), file
  đọc từ đường dẫn; lỗi đọc file báo rõ tên file.
- `curl.rs`:
  - Import: `-H 'Authorization: Bearer …'` và `--oauth2-bearer` → **tab Auth** (không giữ header trùng);
    `-F 'a=1'`, `-F 'f=@đường/dẫn;type=…'`, `--form-string` → multipart; `--json` → kiểu JSON.
    Basic (`-u`) vẫn là header.
  - Xuất (Copy as cURL): đúng những gì sẽ gửi — header tự động, form đã mã hoá, multipart dùng
    `--form-string` cho chữ (giữ nguyên `;`, `@`, `<`) và `-F name=@path` cho file.

### Giao diện
- Tab **Auth**: chọn "Không có" / "Bearer Token (JWT)", ô token. Cảnh báo khi tab Headers có
  `Authorization` tự đặt (header đó sẽ được dùng).
- Tab **Body**: chọn kiểu Không có / Text / JSON / XML / Form URL-encoded / Multipart. Kiểu chữ dùng ô
  text (JSON có tô màu và tự định dạng như trước); Form/Multipart dùng bảng dòng; Multipart mỗi dòng
  chọn Text hoặc File (nhập đường dẫn).
- Tab **Headers**: khung "Tự động thêm khi gửi" hiện các header tự động (token rút gọn).
- Tên tab cho biết trạng thái: `Auth (Bearer)`, `Body (Multipart)`.
- Request cũ chưa có `body_kind`: hiện kiểu tự nhận diện được.

## Lỗi tìm thấy khi làm

- **Multipart tên có dấu**: reqwest mặc định gửi `name*=utf-8''ghi%20ch%C3%BA` (RFC 2231), còn curl và
  trình duyệt gửi `name="ghi chú"`; nhiều server (Express/multer, Spring…) chỉ hiểu kiểu sau. Test so
  với curl thật bắt được; sửa bằng `percent_encode_noop()`.

## Test (18 test mới)

| Nhóm | Test |
|---|---|
| Model | `new_fields_are_omitted_when_empty_and_round_trip_when_set` |
| prepare | nhận diện kiểu, kiểu chọn tay thắng, Content-Type theo kiểu + header tự đặt thắng, Bearer + header tự đặt thắng, form/multipart payload (5 test) |
| curl | `bearer_from_curl_goes_to_auth_tab`, `form_flags_become_multipart_fields`, `json_flag_sets_json_kind`, `to_curl_adds_auto_headers_and_encodes_form`, round-trip có Bearer và multipart |
| Gửi thật | `real_curl_and_rest_tool_send_same_auth_form_and_multipart`: chạy **curl thật** và `HttpClient` với cùng request (Bearer + form; multipart có file tên tiếng Việt), so header/body server nhận |
| Lỗi | `missing_multipart_file_is_a_clear_error` |
| App | `curl_with_bearer_fills_auth_tab_not_headers`, `editor_round_trips_auth_kind_and_form`, `old_files_without_body_kind_show_inferred_kind`, `auto_headers_follow_kind_and_yield_to_user_headers`, `typing_bearer_token_in_auth_tab_saves_auth` (gõ phím thật qua egui), `every_body_kind_and_auth_mode_renders` |

2 test cũ đổi kỳ vọng theo hành vi mới: round-trip "header Authorization Bearer" nay thành `auth`;
"cờ không hỗ trợ" không còn cảnh báo `-F`. 2 test UI dán JSON chọn kiểu JSON trước (như người dùng làm).

Kiểm tra bằng mắt (chụp app thật): tab Auth, Body (Multipart), Headers (tự động) đều đúng; server nhận
`Authorization: Bearer …`, `name="mô tả"`, file `anh.txt`.

Ghi chú: trong lúc chụp, có lúc cửa sổ chụp ra trắng (cả bản cũ lẫn mới, app không crash, mã thoát 0).
Chạy lại 8 tình huống (cũ/mới × chọn/gửi) đều hiển thị đúng; không tái hiện được — liên quan môi trường
chụp, không phải app.

## Số đo

| | Trước | Sau | Ngân sách |
|---|---|---|---|
| `rt.exe` | 1.98 MB | 2.06 MB (+4%, feature multipart) | 3 MB |
| `rt` RAM đỉnh | 7.56 MB | 7.6 MB | 12 MB |
| `rest-tool.exe` | 6.18 MB | 6.24 MB (+1%) | 8 MB |
| GUI WS ổn định (rảnh / 1.000 req / gửi) | 114 / 115 / 110 MB | 50 / 110 / 110 MB | 130 MB |

## Rủi ro / còn lại

- File multipart được đọc hết vào RAM khi gửi (không stream). File rất lớn sẽ tốn RAM tương ứng.
- Chưa có hộp thoại chọn file (để tiết kiệm RAM): nhập đường dẫn.
- Auth mới có Bearer; Basic vẫn qua header (`-u` của curl hoặc tự thêm).
- `rt send` (CLI) chưa có cờ riêng cho Bearer/kiểu body; `rt col run` dùng đầy đủ auth/kiểu body đã lưu.

## Gợi ý mô tả PR

Tiêu đề: `Tab Auth (Bearer/JWT), chọn kiểu body, Content-Type tự động`. Chép các mục "Đã làm", "Lỗi tìm
thấy khi làm", "Test", "Số đo", "Rủi ro" ở trên.
Tạo PR: https://github.com/tuanld241198/rest_tool/compare/dev...claude/20261201-auth-body-type?expand=1
