# 025 — Phần xuống dòng giữa chuỗi JSON mất màu

Người dùng (2026-12-09, sau task 024): giá trị chuỗi dài (URL) xuống dòng thì phần ở dòng dưới không
còn màu xanh của chuỗi.

## Nguyên nhân

Body chỉ dựng các dòng đang thấy, mỗi dòng hiển thị tô màu độc lập (`code_job` → `json::tokenize` từ
đầu dòng). Dòng cắt tiếp bắt đầu giữa chuỗi nên tokenizer coi là ngoài chuỗi.

## Thiết kế

- `wrap_rows` đã duyệt từng ký tự nên theo dõi luôn trạng thái "đang trong chuỗi" (có xử lý `\"`),
  ghi chỉ số các dòng cắt tiếp bắt đầu giữa chuỗi vào `ResponseView::str_cont` (thường rất ít phần tử).
  Không cắt giữa `\` và ký tự nó thoát.
- `json::tokenize_from(text, in_str, f)`: đoạn đầu tới dấu `"` đóng là phần tiếp của chuỗi (key nếu sau
  đó là `:`), phần còn lại tách như thường. `code_job_from` dùng nó; `code_job` cũ giữ nguyên cho các chỗ
  gọi khác.

## Tiêu chí chấp nhận

1. Phần xuống dòng của chuỗi dài giữ màu chuỗi trên giao diện — `ui::tests::wrapped_string_keeps_string_color`.
2. Đánh dấu đúng các dòng cắt bắt đầu giữa chuỗi; số dài cắt không bị coi là chuỗi; `\` không tách khỏi
   ký tự nó thoát — `state::tests::wrap_marks_rows_starting_inside_string`.
3. Tokenizer bắt đầu giữa chuỗi: chuỗi/key/`\"`/chưa đóng — `json::tests::tokenize_from_inside_string_continues_the_string`.
4. Verify PASS, RAM trong ngân sách.
