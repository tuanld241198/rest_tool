# Đang làm

- Task: (không có)
- Trạng thái: idle
- Cập nhật: 2026-11-30 22:25
- Gốc: main @ (commit 004b)

## Mục tiêu

## Kế hoạch

## Bước tiếp theo

Người dùng đang test GUI. Bản họ đang mở là bản CŨ (trước 004b): cần đóng và mở lại bằng
`cargo run --release -p rest-tool` để thấy giao diện sáng. Sau đó chạy lại verify.ps1 đầy đủ
(lần này chạy bench-gui với CARGO_TARGET_DIR=target/preview vì exe bị khoá).

## Quyết định đã chốt

- GUI egui + glow; theme sáng mặc định, nút chuyển tối, lưu theme.txt.
- Chụp màn hình tự động: dùng PrintWindow (không dùng CopyFromScreen — bị cửa sổ khác che).
- Ngân sách: rt 3 MB / 12 MB; GUI 8 MB / WS 130 MB / private 125 MB.

## File đã đụng

## Verify gần nhất

004b: quick PASS 73 test; bench-mem OK; bench-gui OK (target/preview).

## Chờ người dùng

Đánh giá giao diện mới; quyết định có thử renderer CPU không.
