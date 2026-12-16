# 026 — Comment dòng trong body JSON (Ctrl+/) và nút + trên thanh tab

Người dùng (2026-12-15):
1. Cho phép comment lại một phần body khi body request là JSON, bằng Ctrl+/.
2. Thêm dấu + trên thanh ngang chứa các request đang mở để thêm request mới nhanh.

## Thiết kế

- Comment là comment dòng `//` (ngoài chuỗi) tới cuối dòng. Ctrl+/ trong ô body (kiểu JSON) bật/tắt
  `// ` cho mọi dòng chứa vùng chọn, như VS Code: tất cả dòng có chữ đã comment thì bỏ, không thì thêm ở
  cột thụt lề nhỏ nhất; vùng chọn giữ trên các dòng đó (`json::toggle_line_comment`).
- Collection lưu body **còn** comment. Khi gửi (`core::prepare::payload`, dùng chung HTTP, curl, CLI)
  `core::jsonc::strip` bỏ comment và dấu phẩy thừa trước `}`/`]` do comment dòng cuối để lại. Không có
  comment thì trả `Cow::Borrowed` (không cấp phát). Tự nhận diện kiểu body cũng xét bản đã bỏ comment.
- Có comment thì không tự định dạng JSON (sẽ làm mất comment); nút "Định dạng JSON" tắt kèm giải thích,
  dòng comment tô màu nhạt (`Kind::Comment`).
- Nút + (tự vẽ) cạnh nút mũi tên ở cuối thanh tab: tạo request GET trống ở gốc collection, tên
  "Request mới" (thêm số nếu trùng ở gốc), mở tab và focus ô URL. Thanh tab luôn hiện (kể cả chưa có tab)
  để luôn bấm được +.

## Tiêu chí chấp nhận

1. Ctrl+/ comment dòng có con trỏ, bấm lần nữa bỏ; body lưu còn comment, rời ô không tự định dạng —
   `ui::tests::ctrl_slash_toggles_line_comment_in_json_body`.
2. Chọn nhiều dòng / chọn ngược / vùng chọn kết thúc ở đầu dòng / dòng trống / `//x` —
   `json::tests::toggle_line_comment_adds_and_removes_on_selected_lines`.
3. Gửi đi không còn comment, không thừa dấu phẩy, `//` trong chuỗi giữ nguyên; kiểu Text gửi nguyên văn —
   `jsonc::tests::*`, `prepare::tests::json_comments_are_removed_before_sending`.
4. Dòng comment tô màu riêng — `json::tests::tokenize_marks_line_comments`.
5. Nút + tạo "Request mới", "Request mới 2", mở tab, focus URL, có cả khi chưa mở tab nào —
   `ui::tests::plus_button_on_tab_bar_adds_and_opens_request`.
6. Verify PASS, RAM trong ngân sách.
