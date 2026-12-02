# 013 — Export / import collection: JSON, XML, Postman

Người dùng yêu cầu (2026-12-02): thêm export/import theo 3 chuẩn json / xml / postman.

## Phạm vi

- **JSON**: chính định dạng file collection của rest_tool (ADR 0003).
- **XML**: định dạng XML riêng của rest_tool, ánh xạ 1-1 với collection (thư mục, request, môi trường).
  Tự viết bộ đọc/ghi XML nhỏ, không thêm crate.
- **Postman**: Collection v2.1 (`schema.getpostman.com/.../v2.1.0`). Đọc được cả v2.0.
  Biến collection (`variable`) ↔ một môi trường. Thứ không có tương đương thì bỏ và báo cảnh báo.
- Import vào collection đang có: thêm thành **một thư mục mới** (tên = tên collection nhập), id cấp lại,
  môi trường cùng tên thì gộp biến. Import vào file chưa có (CLI) thì tạo collection mới.

## Tiêu chí chấp nhận

1. Export rồi import lại (JSON, XML) giữ nguyên toàn bộ: cây thư mục, method, url, header, body,
   body_kind, form (file/enabled), auth, timeout, môi trường, biến (enabled), môi trường đang dùng.
2. XML: ký tự đặc biệt (`<>&"'`, xuống dòng, CR, tab, tiếng Việt) đi qua đúng; XML hỏng báo lỗi rõ ràng.
3. Postman: export ra JSON hợp lệ v2.1 (header, body raw/urlencoded/formdata, bearer, biến);
   import file Postman (url dạng chuỗi và dạng object, header disabled, body raw/urlencoded/formdata,
   bearer v2.0 và v2.1, folder lồng nhau, biến) đúng; thứ không hỗ trợ (script, auth khác) có cảnh báo.
4. Tự nhận diện định dạng khi import (XML / Postman / JSON).
5. Import vào collection đang có: thêm thư mục mới, id không trùng, môi trường gộp.
6. CLI: `rt col export <file> <out> --format json|xml|postman`,
   `rt col import <file> <src> [--format ...] [--into thư/mục]`; output JSON như mọi lệnh khác.
7. GUI: nút Import… / Export… trên thanh trên cùng, chọn định dạng, import đánh dấu "chưa lưu".
8. Không thêm crate mới; binary và RAM trong ngân sách.
