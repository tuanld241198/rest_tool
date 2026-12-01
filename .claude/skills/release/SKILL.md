---
name: release
description: Tạo bản release của rest_tool - pull master mới nhất, tạo nhánh release_<version>, verify, build bản cài Windows (Inno Setup) từ nhánh đó và push nhánh. Dùng khi người dùng nói "release", "ra bản", "phát hành", "build bản cài/install", "đóng gói bản X.Y.Z", hoặc gõ /release.
---

# Release: master → release_<version> → bản cài

Khác quy trình thường: KHÔNG dùng `/bat-dau` (không tách từ dev, không tạo nhánh `claude/...`).
Nhánh release tách từ **master**, vì master là code đã được người dùng review và merge.

1. Hỏi version nếu người dùng chưa nói. Version phải trùng `version` trong `crates/app/Cargo.toml`
   và `crates/cli/Cargo.toml` **trên master** (script tự kiểm). Muốn version mới hơn thì phải nâng
   version qua quy trình thường (`/bat-dau` → PR vào dev → người dùng merge dev vào master) trước.
2. Cây làm việc phải sạch (`git status --short` rỗng). Có việc dở thì hỏi người dùng.
3. Chạy (mất vài phút: verify đầy đủ + build release; chạy nền nếu cần):
   ```powershell
   pwsh -NoProfile -File scripts/release.ps1 -Version <X.Y.Z> -Push
   ```
   Script làm: kiểm tra trước (version, cây sạch, Inno Setup, nhánh chưa tồn tại) → `git fetch` →
   `git switch -c release_<X.Y.Z> origin/master` → `verify.ps1` → `cargo build --release --locked`
   → `dist/rest-tool-<X.Y.Z>-setup.exe` + `.sha256` → push nhánh.
   - Claude không được đổi `master` local (hook chặn), nên script chỉ dùng `origin/master` sau khi
     fetch; người dùng tự chạy thì script `pull --ff-only` master local luôn.
   - `-SkipVerify` chỉ dùng khi người dùng yêu cầu rõ.
4. Lỗi thường gặp (dòng cuối `RELEASE: FAIL`, dòng `LỖI:` nói lý do):
   - Không có Inno Setup: người dùng tự cài `winget install JRSoftware.InnoSetup` (Claude không tự cài).
   - `cargo build` lỗi vì `rest-tool.exe` đang mở: nhờ người dùng đóng app rồi chạy lại.
   - Lỗi sau khi đã tạo nhánh: đang đứng ở `release_<X.Y.Z>`. Sửa nguyên nhân rồi chạy tiếp các bước
     còn lại bằng tay, hoặc (chỉ khi nhánh chưa push) `git switch -` và `git branch -D release_<X.Y.Z>`
     rồi chạy lại script.
   - verify FAIL: KHÔNG sửa code trên nhánh release; báo người dùng, sửa qua dev → master.
5. Không commit gì lên nhánh release, không tạo PR, không tạo tag/GitHub Release khi người dùng
   chưa yêu cầu. Quay lại nhánh làm việc trước đó: `git switch -`.
6. Báo người dùng, dòng đầu **`Nhánh: \`release_<X.Y.Z>\`**` (tách từ master @ <commit>), kèm đường dẫn
   bản cài, kích thước, SHA256, kết quả verify; gửi file bản cài bằng SendUserFile nếu họ muốn.
