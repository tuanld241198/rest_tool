# 018 — Số dòng và thu gọn khối JSON trong body response

Người dùng yêu cầu (2026-12-04): response JSON chưa hiển thị số thứ tự dòng; muốn thu gọn được field JSON.

## Thiết kế

- Cột số dòng bên trái body (mọi loại body). Vẽ bằng painter, không chọn được nên khi chép chữ
  không lẫn số dòng. Dòng dài bị cắt thành nhiều dòng hiển thị: chỉ dòng đầu có số.
- Nút tam giác ở dòng mở khối `{`/`[` (chỉ với JSON đã được định dạng đẹp). Thu gọn: dòng mở hiện
  `… }  (N dòng)`, các dòng bên trong ẩn. Khối lồng nhau thu gọn độc lập.
- Ít RAM: số dòng tính khi vẽ (chỉ lưu danh sách dòng cắt tiếp, thường rỗng); khối thu gọn lưu
  (dòng mở, dòng đóng); danh sách dòng đang hiện chỉ có khi có khối thu gọn; dấu đóng tìm khi bấm.
- Tìm kiếm trúng chỗ nằm trong khối thu gọn: tự mở khối rồi cuộn tới.

## Tiêu chí chấp nhận

1. Số dòng đúng, phần cắt tiếp của dòng dài không có số — `state::tests::line_numbers_skip_continuation_rows`.
2. Nhận đúng dòng mở khối (bỏ qua ngoặc trong chuỗi, `[]` rỗng), tìm đúng dòng đóng; thu gọn/mở,
   lồng nhau, danh sách dòng đang hiện đúng — `state::tests::json_blocks_fold_and_unfold`.
3. Văn bản thường không thu gọn; JSON bị cắt thì khối kéo tới cuối — `state::tests::plain_text_and_truncated_json_folding`.
4. Vẽ khi có khối thu gọn; tìm kiếm trong khối thu gọn mở khối và cuộn tới —
   `ui::tests::folded_json_renders_and_search_inside_fold_reveals_it`.
5. Heap không tăng đáng kể (bench-heap), verify PASS.
6. (018b) Dòng body sát nhau: cao bằng một dòng chữ, cách nhau 1 px —
   `ui::tests::body_rows_are_as_tall_as_one_text_line`.
