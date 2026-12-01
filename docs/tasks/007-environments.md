# 007 — Biến môi trường (`{{base_url}}`)

## Mục tiêu

Một collection có nhiều môi trường (Dev, Staging, Prod…), mỗi môi trường một bảng biến. Chọn một
môi trường đang dùng; khi gửi request (hoặc copy curl), `{{tên}}` được thay bằng giá trị biến.
Cấu hình được bằng cả CLI và GUI.

## Định dạng file

Lưu trong chính file collection (ADR 0003: một file). Không có môi trường thì không ghi gì thêm,
file cũ đọc/ghi không đổi.

```json
{
  "version": 1,
  "name": "API",
  "environments": [
    { "name": "Dev", "variables": [
      { "name": "base_url", "value": "http://127.0.0.1:3000" },
      { "name": "token", "value": "abc", "enabled": false }
    ]}
  ],
  "active_env": "Dev",
  "items": []
}
```

## Quy tắc thay biến

- Thay trong URL, header (tên, giá trị), body, form (tên, giá trị, đường dẫn file), token Bearer.
- `{{ tên }}` bỏ khoảng trắng hai bên. Tên không chứa `{ } "` hay xuống dòng (để JSON không bị nhầm).
- Thay một lượt, không đệ quy. Biến tắt bị bỏ qua. Tên trùng: lấy biến bật đầu tiên.
- Biến không có: giữ nguyên `{{tên}}`, báo "thiếu biến". CLI báo lỗi và không gửi; GUI vẫn gửi
  nhưng hiện lỗi ở thanh trạng thái.
- Thay lúc gửi; request đã lưu giữ nguyên `{{tên}}`.

## Tiêu chí chấp nhận

| # | Tiêu chí | Test |
|---|----------|------|
| 1 | File collection cũ (không có môi trường) đọc được và ghi lại y nguyên | `core/tests/environments.rs::old_collection_file_without_environments_still_loads_and_saves_unchanged` |
| 2 | Môi trường, biến (kể cả biến tắt) và môi trường đang dùng round-trip qua JSON | `environments_and_active_env_round_trip_through_json` |
| 3 | Thêm/xoá/chọn môi trường; tên trống, trùng, không tồn tại → lỗi rõ ràng; xoá môi trường đang dùng thì bỏ chọn | `add_remove_and_select_environment`, `duplicate_environment_names_in_file_are_rejected` |
| 4 | Thay biến đúng quy tắc trên mọi trường chữ; đổi môi trường đổi kết quả | `env.rs` tests, `resolve_uses_active_environment_and_switching_changes_result` |
| 5 | Chuỗi không có `{{` không bị sao chép (RAM) | `env::tests::text_without_braces_is_borrowed_not_copied` |
| 6 | CLI `rt col env ls/add/rm/set/unset/use`; `col run --env`, `--var tên=giá trị`; thiếu biến → `{"error"}` | `cli/tests/cli.rs::col_env_configure_and_run_with_variables` |
| 7 | Import curl có URL `{{base_url}}/x` không bị thêm `http://` | `core/tests/curl.rs::url_starting_with_variable_gets_no_scheme_prefix` |
| 8 | GUI: chọn môi trường ở thanh trên; hộp thoại "Biến…" sửa môi trường/biến trên bản nháp, OK mới ghi | `state.rs::environments_dialog_draft_applies_only_on_ok_and_keeps_active_on_rename`, `ui.rs::top_bar_shows_active_environment_and_resolved_url_renders`, `every_screen_state_renders_without_panic` |
| 9 | GUI: Gửi và Copy as cURL dùng biến của môi trường đang dùng; thiếu biến thì báo | `send_and_copy_curl_use_active_environment_without_changing_saved_request`, `missing_variables_are_reported_but_request_is_still_sent` |
| 10 | Ngân sách RAM/binary vẫn đạt | `scripts/verify.ps1` (bench) |
| 11 | (007b) `{{biến}}` trong URL, header, form, token, body được tô màu + gạch chân: có giá trị → màu nhấn, thiếu/tắt → đỏ | `vars::tests::spans_mark_defined_and_missing_variables`, `append_colors_and_underlines_only_variable_parts` |
| 12 | (007b) Giữ Ctrl + rê chuột lên biến → popup tên, môi trường, ô sửa giá trị (ghi thẳng vào môi trường đang dùng); biến thiếu → nút "Thêm biến"; popup giữ mở khi nhả Ctrl, đóng bằng Esc/×/bấm ra ngoài | `ui::tests::ctrl_hover_on_url_variable_opens_popup_to_view_and_edit_it` |

## Ngoài phạm vi

Biến cấp collection/thư mục, biến toàn cục, biến bí mật (ẩn giá trị), script đặt biến từ response.
