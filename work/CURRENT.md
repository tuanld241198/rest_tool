# Đang làm

- Task: (không có)
- Trạng thái: idle
- Cập nhật: 2026-11-30 23:40
- Gốc: dev @ (commit "Chặn Claude thay đổi main/master")

## Mục tiêu

## Kế hoạch

## Bước tiếp theo

Chờ người dùng tạo repo rỗng public github.com/tuanld241198/rest_tool (connector GitHub không có quyền
tạo repo, 403). Sau đó: `git remote add origin https://github.com/tuanld241198/rest_tool.git`,
`git push -u origin dev`. KHÔNG push main (hook pre-push chặn). Khuyên bật branch protection cho main.

## Quyết định đã chốt

- Claude chỉ làm trên nhánh dev/nhánh tính năng; hook reference-transaction + pre-push chặn main/master
  (chỉ khi có CLAUDECODE). Đã thử trong bản clone tạm: commit, commit --no-verify, merge ff/no-ff,
  cherry-pick, reset, update-ref, push dev:main đều bị chặn; người dùng làm được tất cả.
- Trước khi commit: xem git status, chỉ add file của task.

## File đã đụng

## Verify gần nhất

8c911be: quick PASS 78 test (thay đổi lần này không đụng code Rust).

## Chờ người dùng

Tạo repo GitHub rỗng; phản hồi về GUI (Ctrl+F, giao diện sáng).
