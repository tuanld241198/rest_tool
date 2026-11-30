---
name: tao-pr
description: Kết thúc một yêu cầu của rest_tool theo quy trình bắt buộc - verify, commit trên nhánh riêng, push và tạo pull request vào dev để người dùng review. Dùng khi đã làm xong yêu cầu, hoặc khi người dùng nói "tạo PR", "mở pull request", "gửi review", hoặc gõ /tao-pr.
---

# Kết thúc yêu cầu: pull request vào dev

Chỉ làm khi MỌI yêu cầu của người dùng trong lượt này đã xong. Còn dở thì làm tiếp, không mở PR.

1. Đảm bảo đang ở nhánh riêng (`claude/...`), KHÔNG phải `dev`/`main`/`master`:
   `git branch --show-current`.
2. Verify:
   ```powershell
   pwsh -NoProfile -File scripts/verify.ps1
   ```
   Nếu `target\release\rest-tool.exe` đang bị app người dùng mở khoá: chạy `verify.ps1 -Quick`,
   `bench-mem.ps1`, và `bench-gui.ps1` với `$env:CARGO_TARGET_DIR = 'target\preview'`.
   FAIL thì sửa; không mở PR khi verify FAIL (trừ khi người dùng đồng ý, và ghi rõ FAIL trong PR).
3. Viết/cập nhật report trong `reports/`, cập nhật `docs/ROADMAP.md`, `work/JOURNAL.md`.
4. Commit: xem `git status --short`, chỉ `git add` file của yêu cầu này (không `git add -A`).
5. Push nhánh:
   ```powershell
   git push -u origin <nhánh>
   ```
6. Tạo PR vào `dev`. Tiêu đề ngắn tiếng Việt. Nội dung theo `.github/pull_request_template.md`:
   đã làm gì, cách đã kiểm tra (dán phần cuối output verify), bảng RAM trước/sau, rủi ro còn lại,
   cách người dùng tự thử. Kết thúc bằng dòng `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.
   - **Ưu tiên `gh`** (tạo PR ngay, không cần người dùng bấm): nếu
     `& "$env:ProgramFiles\GitHub CLI\gh.exe" auth status` thành công thì ghi nội dung vào một file
     trong scratchpad rồi chạy
     `gh pr create --base dev --head <nhánh> --title "<tiêu đề>" --body-file <file>`.
   - `gh` chưa đăng nhập: dùng GitHub connector `create_pull_request` (owner `tuanld241198`,
     repo `rest_tool`, base `dev`, head `<nhánh>`). Connector chỉ hiện form, người dùng phải bấm
     Submit; nói rõ điều đó, không báo là đã tạo PR.
   - Cả hai đều không được: đưa link
     `https://github.com/tuanld241198/rest_tool/compare/dev...<nhánh>?expand=1` để người dùng tự tạo.
7. KHÔNG merge PR, không bật auto-merge. Đặt `work/CURRENT.md` về idle, ghi link PR vào
   `work/JOURNAL.md` và mục "Chờ người dùng".
8. Báo người dùng: link PR, tóm tắt, cần họ review. Có góp ý → sửa tiếp trên cùng nhánh rồi push lại.
