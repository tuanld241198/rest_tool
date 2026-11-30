# 003 — Gom request theo thư mục (collection)

## Mục tiêu

`core` có mô hình collection: cây thư mục lồng nhau chứa request, lưu trong **một file JSON**
(ADR 0003). CLI thao tác và chạy được request trong collection. GUI (task 004) dùng lại toàn bộ.

## Định dạng file

```json
{
  "version": 1,
  "name": "API của tôi",
  "items": [
    { "type": "folder", "id": 1, "name": "Users", "items": [
      { "type": "request", "id": 2, "name": "List", "method": "GET", "url": "https://...",
        "headers": [], "body": null, "timeout_ms": null }
    ]}
  ]
}
```

## Tiêu chí chấp nhận

| # | Tiêu chí |
|---|----------|
| 1 | Tạo thư mục / request ở gốc hoặc trong thư mục bất kỳ (lồng nhiều cấp); mỗi item có id duy nhất |
| 2 | Đổi tên, xoá (xoá thư mục xoá cả bên trong), lấy theo id, lấy đường dẫn tên của một item |
| 3 | Di chuyển item sang thư mục khác hoặc đổi vị trí trong cùng thư mục; không cho chuyển thư mục vào chính nó hay con của nó |
| 4 | Thứ tự item được giữ nguyên qua lưu/đọc |
| 5 | Lưu/đọc round-trip đúng; JSON có thụt lề, đọc được bằng mắt |
| 6 | Ghi an toàn: ghi file tạm cùng thư mục rồi đổi tên; nếu ghi lỗi thì file cũ còn nguyên |
| 7 | File hỏng, sai `version`, id trùng → lỗi rõ ràng, không ghi đè file |
| 8 | Tìm request theo đường dẫn `Thư mục/Con/Tên` |
| 9 | CLI `rt col`: `new`, `ls`, `mkdir`, `add` (từ lệnh curl hoặc JSON), `rm`, `mv`, `rename`, `run`; output JSON |
| 10 | Collection 1.000 request: lưu + đọc lại dưới 1 giây (bản debug), file dưới 500 KB |
| 11 | Ngân sách binary/RAM của `rt` vẫn đạt; RAM không tăng quá 5% |

## Ngoài phạm vi

Biến môi trường, script, chia sẻ/đồng bộ, import collection của Postman.
