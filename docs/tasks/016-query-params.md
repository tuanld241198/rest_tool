# 016 — Tab Params (query của URL)

Người dùng yêu cầu (2026-12-03): có mục hiển thị các biến query của request giống mục Headers.

## Thiết kế

- Tab "Params (n)" trong editor (HTTP: trước Auth; Socket.IO: sau Message).
- URL là nguồn duy nhất: tab tách query khi vẽ, sửa dòng thì ghi lại vào URL. Không thêm field vào
  `Editor`/`RequestSpec`, không lưu bản sao (ưu tiên RAM).
- Giữ nguyên văn (không giải mã `%xx`), giữ `{{biến}}` và `#fragment`.

## Tiêu chí chấp nhận

1. Tách query thành tên/giá trị, giữ nguyên văn, `{{biến}}`, `?flag` khác `?flag=` —
   test `query::tests::parse_keeps_raw_text_vars_and_flags`.
2. URL không query / `?` trong fragment → không có param — `no_query_and_question_in_fragment`.
3. Tách rồi ghép lại không đổi URL — `round_trip_is_unchanged`.
4. Sửa/thêm/xoá param chỉ đổi phần query, giữ fragment — `edit_add_remove_rewrites_query_only`.
5. Dòng mới / dòng đang xoá tên không biến mất ở khung hình sau — `new_empty_row_survives_reparse`.
6. `&`, `#` (và `=` trong tên) gõ vào ô được mã hoá, không làm vỡ query — `special_chars_typed_are_escaped`.
7. (016b) Checkbox như Headers: bỏ tích thì param rời URL nhưng vẫn hiện đúng chỗ; tích lại thì về chỗ
   cũ — `unchecking_removes_from_url_and_keeps_position`, `off_param_survives_url_edits_and_all_off_clears_query`.
8. (016b) Vẽ tab Params (có dòng tắt) không đổi URL, không đánh dấu collection đã sửa —
   `ui::tests::params_tab_renders_on_and_off_rows_without_changing_request`.

9. (016c) Header/param bỏ tích không mất khi chọn request khác rồi quay lại, và không bao giờ được gửi —
   `state::tests::unchecked_header_and_param_survive_switching_request_and_are_not_sent`.
10. (016c) `RequestSpec.disabled` không ghi ra file khi rỗng, đi vòng JSON khi có —
   `model::tests::disabled_rows_are_omitted_when_none_and_round_trip_when_set`.

## Ngoài phạm vi

- Ghi dòng tắt khi export XML / Postman / Yaak.
