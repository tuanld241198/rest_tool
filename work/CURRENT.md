# Đang làm

- Task: 009 — quy trình release (nhánh release_<version> từ master, build bản cài Inno Setup)
- Nhánh: claude/20261201-quy-trinh-release
- Trạng thái: in_progress
- Cập nhật: 2026-12-01
- Gốc: dev @ 91c9b58

## Mục tiêu

`scripts/release.ps1 -Version X.Y.Z` tạo nhánh `release_X.Y.Z` từ master mới nhất và build
`dist/rest-tool-X.Y.Z-setup.exe`; có skill `/release` và mục trong CLAUDE.md.

## Kế hoạch

- [x] 1. Tạo nhánh, khảo sát — chưa có installer; người dùng chọn Inno Setup
- [>] 2. installer/rest_tool.iss + scripts/release.ps1
- [ ] 3. Skill .claude/skills/release, CLAUDE.md, .gitignore dist/
- [ ] 4. Thử các nhánh lỗi của script (không cần Inno)
- [ ] 5. /ket-thuc

## Bước tiếp theo

Viết installer/rest_tool.iss và scripts/release.ps1.

## Phân tích CodeGraph

Không đụng code Rust (chỉ script PowerShell, Inno Setup, tài liệu, skill).

## Quyết định đã chốt

- Inno Setup (người dùng chọn). Người dùng tự cài: winget install JRSoftware.InnoSetup.
- Nhánh release tách từ origin/master sau fetch (không đụng master local: hook chặn Claude).
- Version phải khớp version trong crates/app/Cargo.toml trên origin/master; kiểm trước khi tạo nhánh.
- .iss đọc vào bộ nhớ trước khi switch (master có thể chưa có file này).
- Cài per-user mặc định (không cần admin), không đụng dữ liệu người dùng khi gỡ.

## File đã đụng

## Verify gần nhất

## Chờ người dùng
