# 024 — Response body: xuống dòng field dài, giữ bôi đen khi cuộn

Người dùng (2026-12-09), phần nhận response:

- Kết quả có field quá dài thì cần xuống dòng.
- Bôi đen rồi cuộn chuột xuống thì mất bôi đen.
- Bôi đen khi kết quả quá dài thì thanh trượt (ngang) bị đẩy ra giữa; kéo thanh trượt về đầu thì
  bôi đen lại mất.

## Nguyên nhân

- Body vẽ bằng `show_rows` (chỉ dựng dòng đang thấy, để tiết kiệm RAM), mỗi dòng một label chọn được
  chữ. Chọn chữ của egui gắn với widget: dòng neo cuộn khỏi màn hình thì không còn widget, mất chọn.
- Dòng dài chỉ được cắt mỗi 1024 byte và khung cuộn cả hai chiều, nên field dài chạy ngang.

## Thiết kế

- Xuống dòng theo bề rộng khung: `wrap_rows` đo bề rộng từng ký tự (ASCII = bề rộng `0` của font
  đơn cách, ký tự khác hỏi font), mọi dòng hiển thị vẫn cao bằng nhau nên giữ được `show_rows`.
  `ResponseView::rewrap` chỉ chạy khi bề rộng khung đổi; khối JSON đang thu gọn được giữ.
  Phần xuống dòng không có số dòng riêng (như phần cắt trước đây). Body chỉ còn cuộn dọc.
- Bôi đen tự làm: vùng chọn lưu theo byte trong `ResponseView::sel` (không phụ thuộc widget), tự vẽ
  nền. Nhấn đặt neo, kéo kéo dài (kéo ra ngoài khung thì tự cuộn), Shift+bấm nối vùng chọn, nháy đúp
  chọn một từ/giá trị, nhấn-thả tại chỗ bỏ chọn, Ctrl+C chép (khi không có ô nhập đang focus).

## Tiêu chí chấp nhận

1. Field dài xuống dòng trong khung, không tràn cửa sổ, không mất chữ —
   `ui::tests::long_field_wraps_inside_response_panel`, `state::tests::long_lines_wrap_to_width`.
2. Đổi bề rộng khung không làm hỏng khối đang thu gọn — `state::tests::rewrap_keeps_folds`.
3. Bôi đen không mất khi cuộn xa rồi quay lại; kéo ra ngoài đáy khung thì tự cuộn và vùng chọn kéo dài;
   Ctrl+C chép đúng chữ; nhấn-thả tại chỗ bỏ chọn —
   `ui::tests::selection_survives_scrolling_and_extends_past_panel`.
4. Nháy đúp chọn đúng một giá trị — `state::tests::word_at_stops_at_json_punctuation_and_selection_is_ordered`.
5. Verify PASS, RAM trong ngân sách.
