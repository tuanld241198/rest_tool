# Đang làm

<<<<<<< HEAD
- Task: (không có)
- Nhánh: (chưa có)
- Trạng thái: idle
- Cập nhật: 2026-12-01 01:05
=======
- Task: Bắt buộc pull dev về trước khi tạo nhánh phát triển
- Nhánh: claude/20261201-pull-dev-truoc (từ origin/dev @ 878feb0)
- Trạng thái: idle (chờ review PR)
- Cập nhật: 2026-12-01 01:30
>>>>>>> origin/dev

## Mục tiêu

/bat-dau: `git switch dev` → `git pull --ff-only origin dev` → kiểm tra dev == origin/dev → tạo nhánh từ dev.
Hook vẫn chặn Claude thay đổi dev, NGOẠI TRỪ đồng bộ fast-forward tới đúng origin/dev.

## Kế hoạch

- [x] 1. Nhánh mới từ origin/dev
- [>] 2. reference-transaction: cho phép refs/heads/dev khi new == refs/remotes/origin/dev và old là tổ tiên của new
- [ ] 3. bat-dau/SKILL.md + CLAUDE.md
- [ ] 4. Thử trong clone tạm: pull ff được; commit/merge/reset/pull lệch trên dev bị chặn; main không đổi
- [ ] 5. Commit, push, PR (gh nếu đã đăng nhập, không thì form)

## Bước tiếp theo

<<<<<<< HEAD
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
=======
Sửa scripts/git-hooks/reference-transaction.

## Quyết định đã chốt

- Chỉ nới cho dev, main/master vẫn chặn hoàn toàn.
- dev local lệch khỏi origin/dev (người dùng có commit local chưa push) → pull --ff-only thất bại → dừng và hỏi người dùng.

## Verify gần nhất

c3f39b0 (nhánh JSON): full PASS 91 test.

## Chờ người dùng

PR nhánh JSON chưa tạo (gh chưa đăng nhập; form chưa Submit). Người dùng đang test app.
>>>>>>> origin/dev
