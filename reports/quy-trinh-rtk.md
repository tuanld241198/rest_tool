# Quy trình: thêm rtk để tiết kiệm token

- Ngày: 2026-12-23
- Yêu cầu: "tôi muốn thêm công cụ này : rtk-ai/rtk" (chỉ bật cho dự án rest_tool)
- Nhánh: `claude/20261223-them-rtk` (tách từ `dev` @ `b20fcb6`, đã pull trước)
- Kết quả verify: **không chạy** — `needs-verify.ps1` in `VERIFY: KHÔNG CẦN` (không đổi code Rust,
  cấu hình build hay bước kiểm)

## Phân tích CodeGraph

Không đụng code Rust, nên bỏ qua theo quy tắc.

## Đã làm

- Cài `rtk` 1.4.0 trên máy dev bằng winget (đã khớp hash). Không phải dependency của ứng dụng:
  RAM và binary của rest_tool không đổi.
- `rtk init --agent claude` cho riêng dự án: hook `PreToolUse` (matcher `Bash`) trong
  `.claude/settings.local.json` (không commit), khối `rtk-instructions` trong `CLAUDE.md`,
  file mẫu `.rtk/filters.toml` (chưa có filter nào).
- `CLAUDE.md`: thêm mục "rtk" — tự gõ `rtk` trong PowerShell, chỗ nào phải dùng lệnh gốc.
- Không bật: `-g`, `rtk-proxy`, pipeline, telemetry.

## Kiểm tra

Độ dài output (`git`: byte; `cargo test`: ký tự), lệnh gốc so với `rtk`, mỗi lệnh chạy một lần:

| Lệnh | Gốc | rtk | Giảm |
|---|---|---|---|
| `git status` | 420 | 72 | 83% |
| `git log -20` | 7403 | 4523 | 39% |
| `git diff 66d8b1a b20fcb6` | 10680 | 10381 | 3% |
| `git show 506c1d4` | 42851 | 22504 | 47% (có cắt bớt diff) |
| `cargo test -p rest_tool_core` (150 test đạt) | 10956 | 44 | 99,6% |

- Exit code giữ nguyên: 0, 128 (git lỗi), 101 (test lỗi, clippy lỗi).
- Crate tạm có một test hỏng và một lỗi kiểu: rtk vẫn in tên test, giá trị trái/phải, file:dòng.
- Hook thử trực tiếp: lệnh Bash `git status` thành `rtk git status`. Lệnh `pwsh -File scripts/verify.ps1` giữ nguyên.
- Thử đưa lệnh PowerShell qua hook: `ls -Recurse -File` thành `rtk ls -Recurse -File`, sai cú pháp.
  Vì vậy không mở matcher sang PowerShell.
- Chưa kiểm: hook chạy trong phiên Claude Code thật (cần khởi động lại app để nhận PATH và hook).

## Rủi ro / còn lại

- rtk cắt bớt diff dài: khi soát thay đổi phải dùng `git diff` gốc (đã ghi luật).
- rtk lưu lịch sử lệnh cục bộ ở `%LOCALAPPDATA%\rtk`.
- Gỡ: `rtk init --uninstall`, `winget uninstall rtk-ai.rtk`, xoá mục "rtk" trong `CLAUDE.md`.

## Gợi ý mô tả PR

Tiêu đề: `Quy trình: thêm rtk để rút gọn output lệnh cho Claude`. Phần mô tả có thể chép các mục
"Đã làm" và "Kiểm tra" ở trên.
Tạo PR: https://github.com/tuanld241198/rest_tool/compare/dev...claude/20261223-them-rtk?expand=1