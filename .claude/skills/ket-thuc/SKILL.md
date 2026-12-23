---
name: ket-thuc
description: Kết thúc một yêu cầu của rest_tool theo quy trình bắt buộc - kiểm tra CodeGraph đã làm, verify, viết report, commit trên nhánh riêng và push nhánh. KHÔNG tạo pull request (người dùng tự tạo). Dùng khi đã làm xong yêu cầu, khi người dùng nói "xong chưa", "push lên", "chuẩn bị review", hoặc gõ /ket-thuc.
---

# Kết thúc yêu cầu: verify, commit, push nhánh (người dùng tự tạo PR)

Chỉ làm khi MỌI yêu cầu của người dùng trong lượt này đã xong. Còn dở thì làm tiếp.

**Claude không tạo pull request** — không gọi `gh pr create`, không gọi connector
`create_pull_request`. Người dùng tự tạo PR (yêu cầu ngày 2026-12-01).

Chặn bằng máy (bản clone mới bật bằng `git config core.hooksPath scripts/git-hooks`):
`reference-transaction` từ chối mọi thay đổi `refs/heads/main|master|dev` khi có biến `CLAUDECODE`
(`--no-verify` không bỏ qua được; người dùng không bị chặn), trừ fast-forward `dev` lên `origin/dev`;
`pre-push` chặn push lên ba nhánh đó. Nên bật thêm branch protection cho `dev` và `master` trên GitHub.

1. Đang ở nhánh riêng `claude/...`, không phải `dev`/`main`/`master`: `git branch --show-current`.
2. **Chặn nếu thiếu CodeGraph**: nếu yêu cầu có sửa file `.rs` mà `work/CURRENT.md` chưa có mục
   "Phân tích CodeGraph" với kết quả thật (lệnh đã chạy, symbol, test bị ảnh hưởng) thì làm bước 3
   của `/bat-dau` NGAY BÂY GIỜ (trên code hiện tại, so với `dev`), ghi kết quả, và kiểm tra lại các
   chỗ bị ảnh hưởng trước khi đi tiếp.
3. **Quyết định có cần verify** (người dùng yêu cầu 2026-12-01: không ảnh hưởng logic code thì không
   chạy lại test, trừ khi họ yêu cầu). Không tự phán đoán, chạy script:
   ```powershell
   pwsh -NoProfile -File scripts/needs-verify.ps1
   ```
   - "Logic" chỉ gồm danh sách trong `scripts/logic-hash.ps1`: `crates/`, `Cargo.*`, cấu hình
     rustc/clippy/fmt, `verify.ps1`, `bench-*.ps1`, `budgets.json`. Tài liệu, skill, `release.ps1`,
     `installer/`, hook, `.gitignore` không tính. So theo nội dung, không so thời gian.
   - `VERIFY: KHÔNG CẦN` (không đổi file logic nào, hoặc code giống hệt lần verify đầy đủ PASS trước)
     và người dùng KHÔNG yêu cầu test: bỏ qua verify, ghi vào report và báo người dùng lý do script
     in ra (không đổi logic code / đã PASS với đúng code này) kèm danh sách file.
   - Chỉ chạy verify **một lần**, bản đầy đủ, ở bước này. Không chạy `-Quick` trước rồi chạy lại.
   - `VERIFY: CẦN`, hoặc người dùng yêu cầu test: chạy
     ```powershell
     pwsh -NoProfile -File scripts/verify.ps1
     ```
     Nếu `target\release\rest-tool.exe` đang bị app người dùng mở khoá: chạy `verify.ps1 -Quick`,
     `bench-mem.ps1`, và `bench-gui.ps1` với `$env:CARGO_TARGET_DIR = 'target\preview'`.
     FAIL thì sửa; không báo xong khi verify FAIL.
   - Đổi git hook hoặc script khác mà test Rust không phủ được: kiểm tra riêng bằng cách hợp lý
     (ví dụ thử hook trong bản clone tạm) và ghi lại.
4. Viết/cập nhật report trong `reports/` — có mục **"Phân tích CodeGraph"** (nếu sửa code Rust) và
   mục **"Gợi ý mô tả PR"** theo `.github/pull_request_template.md` để người dùng chép khi tạo PR.
   Cập nhật `docs/ROADMAP.md`, `work/JOURNAL.md`.
5. Commit: xem `git status --short`, chỉ `git add` file của yêu cầu này (không `git add -A`).
6. Push nhánh: `git push -u origin <nhánh>`.
7. Đặt `work/CURRENT.md` về idle, mục "Chờ người dùng": tạo PR cho nhánh `<nhánh>`.
8. Báo người dùng, **dòng đầu tiên luôn là tên nhánh**, in đậm trong backtick:
   `**Nhánh: \`claude/...\`**`. Sau đó: tóm tắt, kết quả verify (hoặc lý do không chạy test), và
   link để họ tự tạo PR:
   `https://github.com/tuanld241198/rest_tool/compare/dev...<nhánh>?expand=1`
   (mô tả gợi ý nằm trong report). Có góp ý → sửa tiếp trên cùng nhánh rồi push lại.
