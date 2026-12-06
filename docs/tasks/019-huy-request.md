# 019 — Huỷ request HTTP đang gửi

Người dùng yêu cầu (2026-12-06): thêm tính năng cancel request.

## Thiết kế

- Đang gửi: nút Gửi thành **Huỷ**; vùng response "Đang gửi…" có thêm nút Huỷ; phím **Esc** huỷ
  (trừ khi hộp thoại hoặc popup biến đang mở — Esc khi đó là của chúng).
- Huỷ thật trên luồng mạng: worker giữ `AbortHandle` của request HTTP gần nhất và `abort()` nó
  (bỏ kết nối, không đợi server). Chỉ một handle vì GUI gửi một request một lúc → không tốn thêm RAM.
- Request chưa kịp tới worker (gửi và huỷ cùng khung hình) thì rút khỏi outbox, không báo worker.
- Kết quả đến muộn của job đã huỷ bị bỏ qua. Response hiện "Đã huỷ request."; gửi lại được ngay.
- Chọn request khác khi đang gửi cũng huỷ (trước đây kết quả của request cũ hiện ở request mới).
- Socket.IO đã có nút Ngắt; CLI dùng Ctrl+C — không đổi.

## Tiêu chí chấp nhận

1. Huỷ trước/sau khi chuyển cho worker, kết quả muộn bị bỏ qua, gửi lại được, chọn request khác thì
   huỷ — `state::tests::cancel_stops_waiting_and_ignores_late_result`.
2. Worker dừng request đang chạy: không trả kết quả, request sau vẫn chạy, id lạ bị bỏ qua —
   `worker::tests::cancel_drops_running_request_without_result`.
3. Esc huỷ khi đang gửi, không huỷ khi hộp thoại mở; màn "Đã huỷ" vẽ được; Ctrl+Enter gửi lại —
   `ui::tests::escape_cancels_sending_request_unless_dialog_is_open`.
4. Heap không tăng, verify PASS.
