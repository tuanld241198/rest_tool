# ADR 0003 — Collection lưu trong một file JSON

- Ngày: 2026-11-30
- Trạng thái: Chấp nhận (người dùng chọn)

## Bối cảnh

Request cần gom theo thư mục (lồng nhau được). Hai cách: mỗi request một file trên đĩa,
hoặc cả cây nằm trong một file.

## Quyết định

Mỗi collection là **một file JSON** chứa cả cây thư mục và request (giống Postman).
Định dạng có trường `version` để nâng cấp sau này. Request trong file dùng chung kiểu
`RequestSpec` của core, thêm `id` và `name`.

## Hệ quả

- Dễ chép, gửi, sao lưu: một file là đủ.
- Diff trong git khó đọc hơn và dễ xung đột khi nhiều người sửa cùng lúc. Giảm bớt bằng cách
  ghi JSON có thụt lề, thứ tự ổn định (giữ thứ tự người dùng sắp xếp).
- Ghi file theo kiểu an toàn: ghi ra file tạm rồi đổi tên, để mất điện giữa chừng không làm hỏng
  collection.
