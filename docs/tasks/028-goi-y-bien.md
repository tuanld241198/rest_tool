# 028 — Gợi ý biến môi trường realtime khi gõ tên

Người dùng (2026-12-15): "tìm kiếm realtime khi tôi gõ tên biến môi trường".

## Thiết kế

- Con trỏ đứng sau `{{` + phần tên đang gõ (chữ, số, `_ - . $`, cho phép cách sau `{{`) → popup ngay dưới
  con trỏ liệt kê biến của môi trường đang dùng, lọc theo phần đã gõ (không phân biệt hoa thường; khớp
  đầu tên xếp trước, rồi tới tên chứa chuỗi; bỏ tên trùng; tối đa 10 dòng), cập nhật mỗi phím.
- Mỗi dòng: tên biến + giá trị (40 ký tự đầu, biến tắt ghi "(tắt)").
- ↑/↓ chọn, Enter/Tab chèn `{{tên}}` (thay phần đã gõ; đang sửa giữa một biến có sẵn thì thay cả phần
  còn lại tới `}}`), Esc đóng (không mở lại cho cùng `{{`), bấm chuột vào dòng để chèn. Không khớp biến
  nào thì không hiện. Enter trong ô URL khi popup mở chỉ chèn biến, không gửi request.
- Áp dụng cho mọi ô một dòng có biến (`vars::show`: URL, param, header, form, token, Socket.IO) và ô body thô.
- RAM: danh sách lọc tính lại mỗi khung hình khi popup mở (≤ 10 chỉ số), không lưu; giữa các khung hình
  chỉ giữ một struct vài số trong bộ nhớ tạm của egui.

## Tiêu chí chấp nhận

1. Gõ `{{` hiện mọi biến; gõ thêm ký tự lọc ngay; Enter chèn mà không gửi; ↓ + Tab chọn dòng khác, focus
   ở lại ô; không khớp thì không hiện; Esc đóng và không mở lại — `ui::tests::typing_double_brace_in_url_suggests_and_filters_variables`.
2. Bấm chuột vào gợi ý trong body chèn biến, lưu request, ô giữ focus, gõ tiếp được —
   `ui::tests::clicking_suggestion_in_body_inserts_variable`.
3. Nhận diện phần tên đang gõ — `suggest::tests::partial_finds_name_being_typed`.
4. Lọc/xếp hạng/bỏ trùng/giới hạn — `suggest::tests::matches_prefix_first_case_insensitive_without_duplicates`.
5. Chèn thay đúng phần — `suggest::tests::insert_replaces_typed_part_and_existing_rest`.
6. Verify PASS, RAM trong ngân sách.
