# Đang làm

- Task: (không có)
- Nhánh: (chưa có — tạo bằng /bat-dau)
- Trạng thái: idle
- Cập nhật: 2026-12-01 00:15
- Gốc: origin/dev @ 31528ed

## Mục tiêu

## Kế hoạch

## Bước tiếp theo

Chờ người dùng review PR "Quy trình: mỗi yêu cầu một nhánh, PR vào dev" (nhánh
claude/quy-trinh-branch-pr). Yêu cầu mới: dùng /bat-dau (nhánh mới từ origin/dev), xong dùng /tao-pr.

## Quyết định đã chốt

- Mỗi yêu cầu: nhánh claude/<yyyymmdd>-<tên> từ origin/dev → PR vào dev → người dùng review. Claude
  không merge, không đụng dev/main/master (hook chặn khi có CLAUDECODE).
- GitHub: tuanld241198/rest_tool (public). Có cả dev và master trên remote.
- Trước khi commit: xem git status, chỉ add file của task.

## File đã đụng

## Verify gần nhất

8c911be: quick PASS 78 test (thay đổi quy trình không đụng code Rust).

## Chờ người dùng

Review PR quy trình; phản hồi GUI (Ctrl+F, giao diện sáng); bật branch protection cho dev/master trên GitHub.
