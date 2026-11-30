# 003 — Gom request theo thư mục (collection)

Chưa bắt đầu. Tiêu chí chi tiết sẽ chốt khi bắt đầu task.

## Mục tiêu

`core` có mô hình collection: cây thư mục lồng nhau chứa request, lưu trong một file JSON
(ADR 0003). CLI chạy được request trong collection.

## Tiêu chí dự kiến

- Tạo/đổi tên/xoá/di chuyển thư mục và request; giữ thứ tự do người dùng sắp.
- Đọc/ghi file JSON có `version`; ghi an toàn (file tạm rồi đổi tên).
- File hỏng hoặc sai version → lỗi rõ ràng, không mất dữ liệu.
- `rt run <collection.json> <đường/dẫn/request>` gửi một request, `rt ls` in cây.
- Hiệu năng: mở collection 1.000 request trong thời gian và RAM nằm trong ngân sách.
