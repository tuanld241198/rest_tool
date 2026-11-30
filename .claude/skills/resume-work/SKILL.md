---
name: resume-work
description: Làm tiếp công việc đang dở của rest_tool sau khi mất kết nối, lỗi, hết token hoặc mở phiên mới. Dùng khi người dùng nói "tiếp tục", "làm tiếp", "resume", "đang làm đến đâu rồi", hoặc khi context có dòng "[worklog] Có task đang dở".
---

# Làm tiếp công việc dở dang

Mục tiêu là nạp lại context với **ít token nhất**. Chỉ đọc đúng những gì cần.

1. Nếu context đã có khối `--- work/CURRENT.md ---` (hook SessionStart đã nạp), **không đọc lại**
   file đó. Nếu chưa có thì chạy:
   ```powershell
   pwsh -NoProfile -File scripts/hooks/session-start.ps1
   ```
2. Nếu có mục "File đã sửa SAU lần cập nhật CURRENT.md cuối": bước đang `[>]` có thể làm dở.
   Chỉ chạy `git diff -- <các file đó>` (không đọc cả file) để xem bước đó đã xong đến đâu.
   - Đã xong: đánh dấu `[x]` trong CURRENT.md, thêm dòng vào JOURNAL.md.
   - Dở dang: làm tiếp từ chỗ dừng.
   - Hỏng (không build được, nửa vời): hoàn tác phần đó bằng tay theo diff, không `git checkout`
     file khi chưa hỏi người dùng.
3. Làm "Bước tiếp theo". Không đọc report, JOURNAL.md, tài liệu task hay các file khác trừ khi
   bước đó cần. Tin vào mục "Quyết định đã chốt", không xem lại hay hỏi lại.
4. Nếu "Chờ người dùng" có nội dung, hỏi người dùng trước khi làm tiếp.
5. Báo người dùng một câu: đang ở task nào, bước nào, sẽ làm gì tiếp.
