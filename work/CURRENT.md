# Đang làm

- Task: (không có)
- Nhánh: (chưa có)
- Trạng thái: idle
- Cập nhật: 2026-12-01 01:05

## Mục tiêu

## Kế hoạch

## Bước tiếp theo

Chờ người dùng review 2 PR vào dev:
1. claude/quy-trinh-branch-pr — quy trình nhánh + PR (form tạo PR đã hiện, chưa rõ đã Submit chưa).
2. claude/20261201-json-dep-mau-key — tự định dạng JSON body + tô màu JSON.
Yêu cầu mới: nhánh mới từ origin/dev (git fetch; git switch -c claude/<ngày>-<tên> origin/dev).

## Quyết định đã chốt

- Mỗi yêu cầu một nhánh claude/... từ origin/dev, xong mở PR vào dev, không tự merge.
- JSON: tự viết tokenize/pretty (giữ thứ tự key, số); không dùng serde_json::Value để hiển thị.
- Trước khi commit: xem git status, chỉ add file của task.

## Verify gần nhất

claude/20261201-json-dep-mau-key: full PASS 91 test.

## Chờ người dùng

Review/merge các PR; bật branch protection cho dev/master trên GitHub.
