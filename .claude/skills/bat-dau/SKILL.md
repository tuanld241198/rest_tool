---
name: bat-dau
description: Bắt đầu một yêu cầu mới của rest_tool theo quy trình bắt buộc - tạo nhánh riêng từ origin/dev trước khi sửa bất kỳ file nào. Dùng ngay khi người dùng đưa yêu cầu mới cần sửa code/tài liệu/cấu hình (thêm tính năng, sửa lỗi, đổi giao diện...), hoặc khi người dùng gõ /bat-dau.
---

# Bắt đầu yêu cầu: tạo nhánh riêng

Làm các bước này TRƯỚC khi sửa file đầu tiên của yêu cầu.

1. Kiểm tra trạng thái:
   ```powershell
   git status --short
   git branch --show-current
   ```
   - Có thay đổi chưa commit: KHÔNG mang sang nhánh mới. Nếu là phần việc dở của yêu cầu trước
     (xem `work/CURRENT.md`), hỏi người dùng nên làm gì. Nếu là file lạ của người dùng, để nguyên và
     không add vào commit.
   - Nếu yêu cầu là góp ý/sửa tiếp cho một PR đang mở: KHÔNG tạo nhánh mới, `git switch` về nhánh của
     PR đó rồi làm tiếp.
2. Lấy dev mới nhất và tách nhánh (không `git pull` vào dev local — hook chặn):
   ```powershell
   git fetch origin
   git switch -c claude/<yyyymmdd>-<ten-ngan> origin/dev
   ```
   - `<ten-ngan>`: chữ thường không dấu, nối bằng `-`, mô tả yêu cầu (ví dụ `claude/20261201-tim-kiem-body`).
3. Ghi vào `work/CURRENT.md` theo `work/TEMPLATE.md`: task, mục tiêu, kế hoạch, và dòng
   `- Nhánh: claude/...`.
4. Báo người dùng một câu: đang làm trên nhánh nào.

Từ đây làm việc thoải mái trên nhánh này (commit, push nhánh). Xong việc thì dùng skill `/tao-pr`.
