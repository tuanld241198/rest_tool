# Đang làm

- Task: (không có)
- Trạng thái: idle
- Cập nhật: 2026-11-30 13:25
- Gốc: main @ (commit task 004)

## Mục tiêu

## Kế hoạch

## Bước tiếp theo

Người dùng đang test GUI (task 004). Chờ phản hồi. Việc có thể làm tiếp:
thí nghiệm renderer CPU để giảm RAM GUI (cần người dùng đồng ý), hoặc task 005 WebSocket.

## Quyết định đã chốt

- GUI egui + glow (wgpu đã thử, tệ gấp 3 về RAM). Font hệ thống cho tiếng Việt.
- Ngân sách: rt 3 MB / 12 MB; GUI 8 MB / WS 130 MB / private 125 MB (chỉ được giảm).

## File đã đụng

## Verify gần nhất

Task 004: full PASS, 70 test.

## Chờ người dùng

Phản hồi sau khi test GUI; quyết định có thử renderer CPU không.
