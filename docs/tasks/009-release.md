# 009 — Quy trình release

Người dùng yêu cầu (2026-12-01): pull code từ master, tạo nhánh `release_<version>`, build bản
install từ nhánh đó. Người dùng chọn đóng gói bằng Inno Setup.

## Tiêu chí chấp nhận

1. `scripts/release.ps1 -Version X.Y.Z` lấy master mới nhất và tạo nhánh `release_X.Y.Z` từ đó.
2. Build `--release` trên nhánh đó và tạo `dist/rest-tool-X.Y.Z-setup.exe` (Inno Setup) + `.sha256`.
3. Mọi kiểm tra (version sai dạng, cây bẩn, thiếu Inno Setup, nhánh đã có, version không khớp
   Cargo.toml trên master) chạy **trước** khi tạo nhánh; lỗi in `LỖI:` và `RELEASE: FAIL`, exit 1.
4. Bản cài cài theo người dùng (không cần admin), có shortcut Start Menu, gỡ được qua Apps & features,
   không xoá dữ liệu người dùng.
5. Có skill `/release` và mục "Quy trình release" trong `CLAUDE.md`; `dist/` bị git bỏ qua.
