# 009 — Quy trình release

- Ngày: 2026-12-01
- Kết quả verify: **PASS**
- Nhánh: `claude/20261201-quy-trinh-release`

## Phân tích CodeGraph (trước khi code)

Không đụng code Rust (chỉ script PowerShell, kịch bản Inno Setup, tài liệu, skill) nên không tra.

## Đã làm

- `scripts/release.ps1 -Version X.Y.Z [-Push] [-SkipVerify]`: kiểm tra trước → `git fetch` →
  (người dùng chạy: `pull --ff-only` master local) → `git switch -c release_X.Y.Z origin/master`
  → `verify.ps1` → `cargo build --release --locked` → Inno Setup → `dist/rest-tool-X.Y.Z-setup.exe` + `.sha256` → push.
- `installer/rest_tool.iss`: cài per-user (không cần admin, cho chọn cài cho mọi người), x64,
  shortcut Start Menu, icon desktop tuỳ chọn, gỡ qua Apps & features, AppId cố định để nâng cấp.
  Kịch bản được đọc vào bộ nhớ trước khi switch nhánh vì master hiện chưa có file này.
- Skill `/release`, mục "Quy trình release" trong `CLAUDE.md`, `/dist` vào `.gitignore`.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Kiểm chứng |
|---|----------|-----------|------------|
| 1 | Tạo `release_X.Y.Z` từ master mới nhất | Đạt | Chạy thử `-Version 0.1.0 -SkipVerify`: đứng ở `release_0.1.0` @ 458d37c (= origin/master) |
| 2 | Build release + bản cài | Một phần | Build xong (rest-tool.exe 6.3 MB, rt.exe 2.1 MB vào `dist/stage-0.1.0`). **Bước ISCC chưa chạy thật**: máy chưa có Inno Setup, thử bằng ISCC giả |
| 3 | Kiểm tra trước khi tạo nhánh | Đạt | `-Version 1.2` → sai dạng; cây bẩn → dừng; không có ISCC → dừng; `-Version 9.9.9` → lệch Cargo.toml. Cả 4 đều không tạo nhánh |
| 4 | Bản cài per-user, gỡ được | Chưa kiểm | Cần Inno Setup để build và cài thử |
| 5 | Skill, CLAUDE.md, `.gitignore` | Đạt | — |

Nhánh thử `release_0.1.0` (chỉ local, chưa push) và `dist/` đã xoá sau khi thử.

## Số đo

Không đổi code app; bench trong verify bên dưới (GUI idle 109.5 MB, binary 6.36 MB / 8 MB).

## Dependency mới (và lý do)

Không có crate mới. Công cụ build mới: Inno Setup 6 (người dùng chọn), chỉ cần trên máy release.

## Rủi ro / việc còn lại

- Chưa build được bản cài thật: người dùng cài `winget install JRSoftware.InnoSetup` rồi chạy
  `scripts/release.ps1 -Version 0.1.0 -Push`.
- Script và `.iss` chỉ có trên master sau khi PR này đi dev → master. Bản 0.1.0 chạy được ngay từ
  nhánh này vì script đọc `.iss` trước khi switch.
- Trên master chưa có `/dist` trong `.gitignore` nên lần release đầu `dist/` hiện là untracked trên
  nhánh release (vô hại).
- Chưa có icon app, chưa ký số (Windows SmartScreen sẽ cảnh báo), chưa thêm `rt` vào PATH.

## Gợi ý mô tả PR

**Thêm quy trình release: nhánh `release_<version>` từ master + bản cài Inno Setup**

- `scripts/release.ps1`: fetch/pull master → tạo `release_X.Y.Z` → verify → build release → `dist/rest-tool-X.Y.Z-setup.exe` (+ sha256) → push nhánh.
- `installer/rest_tool.iss`: bản cài per-user, Start Menu, gỡ qua Apps & features.
- Skill `/release`, mục quy trình trong CLAUDE.md, bỏ qua `dist/`.
- Verify: PASS. Bước ISCC chưa chạy thật (máy chưa có Inno Setup).

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Output verify

```text
step        ok seconds
----        -- -------
fmt       True    0.50
clippy    True    2.10
test      True   23.20
bench     True   35.40
bench-gui True   92.10

VERIFY: PASS
```
