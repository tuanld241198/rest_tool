# Đang làm

- Task: (không có)
- Trạng thái: idle
- Cập nhật: 2026-11-30 23:00
- Gốc: main @ (commit 004c)

## Mục tiêu

## Kế hoạch

## Bước tiếp theo

Người dùng đang test GUI. App họ đang mở (PID 28032, bản 004b) chưa có Ctrl+F: cần đóng và mở lại.
Sau khi họ đóng app: chạy verify.ps1 đầy đủ (không cần CARGO_TARGET_DIR).

## Quyết định đã chốt

- GUI egui + glow; theme sáng mặc định; chụp màn hình bằng PrintWindow.
- Tìm kiếm body: không nhân đôi body trong RAM, tối đa 10.000 chỗ khớp.
- Ngân sách: rt 3 MB / 12 MB; GUI 8 MB / WS 130 MB / private 125 MB.
- Trước khi commit: xem `git status` và chỉ add file của task (đã từng lỡ commit dev-cycle-kit.zip của người dùng).

## File đã đụng

## Verify gần nhất

004c: quick PASS 78 test; bench-mem OK; bench-gui OK (target/preview).

## Chờ người dùng

Phản hồi về giao diện và Ctrl+F; quyết định có thử renderer CPU không.
