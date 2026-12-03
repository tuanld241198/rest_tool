# 017 — Tối ưu RAM của app: đo heap, giảm RAM khi hiển thị response lớn

Người dùng yêu cầu (2026-12-03): "tối ưu luôn RAM của app, xem có tối ưu được gì không".

## Bối cảnh

Report 010: ~90% Private Bytes của GUI là driver OpenGL (cố định, không phụ thuộc code app);
working set lúc rảnh đã được trim còn ~6 MB. Phần còn tối ưu được là heap do code app cấp phát.

## Thiết kế

- Đo heap bằng bộ đếm cấp phát (feature `heap-stats`, không có trong bản phát hành) + `scripts/bench-heap.ps1`.
- Body response hiển thị theo dòng, chỉ dựng chữ cho các dòng đang thấy (`ScrollArea::show_rows`),
  thay vì một `TextEdit` chứa cả body (egui dựng hình cho mọi ký tự).

## Tiêu chí chấp nhận

1. Có số đo heap trước/sau cho rảnh, collection 1.000 request, response JSON 2 MB — report 017.
2. Heap khi hiển thị response JSON 2 MB giảm mạnh (mục tiêu < 20 MB), các tình huống khác không tăng — report 017.
3. Body chia đúng dòng (`\n`, `\r\n`), dòng dài cắt ≤ 1 KB đúng ranh giới ký tự, ghép lại đủ body —
   `state::tests::display_rows_split_lines_and_chunk_long_ones`.
4. Tìm kiếm vẫn cuộn tới chỗ khớp ở dòng xa chưa được dựng —
   `ui::tests::search_scrolls_to_match_on_far_row_of_long_body`; tìm/Enter/Esc như cũ — `ctrl_f_searches_response_body`.
5. Không thêm crate; binary GUI trong ngân sách; verify PASS.
