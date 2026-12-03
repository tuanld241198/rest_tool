# 015 — Socket.IO trong GUI

Người dùng yêu cầu (2026-12-02): kết nối và giao tiếp qua Socket.IO. Chọn: **chỉ làm GUI** (logic ở
`crates/core`, không thêm lệnh CLI); transport **WebSocket tự viết** (không thêm crate vào binary).

## Phạm vi

- Socket.IO v4 server (Engine.IO 4, giao thức Socket.IO 5) qua WebSocket. Không long-polling.
- Lớp WebSocket tối thiểu trong core: handshake HTTP/1.1 qua `reqwest` (dùng lại TLS + proxy),
  frame text/binary/ping/pong/close, ghép frame phân mảnh, mask phía client.
- Một kết nối một namespace. Kết nối: URL (`http(s)://` hoặc `ws(s)://`), path (mặc định
  `/socket.io`), namespace (mặc định `/`), payload auth JSON, header + Bearer của request.
- Emit một event với nhiều tham số (Arg 1..N, mỗi Arg kiểu Text → chuỗi hoặc JSON → phải hợp lệ), tuỳ chọn chờ ack.
- Nhận: event của server, ack, connect_error, disconnect; trả lời ping của Engine.IO.
- Không hỗ trợ (báo trong log): packet binary (45/46), nhiều namespace một lúc.
- GUI: method `SOCKET.IO` trong danh sách method; nút Kết nối/Ngắt; tab Socket.IO (path, namespace,
  auth, event, args, ack, danh sách event lắng nghe); giao diện kiểu Postman (015b): tab Message/Settings/Events, khung Response có trạng thái, tìm, lọc gửi/nhận, giờ, mở rộng từng Arg; số dòng có giới hạn.
- Lưu vào collection: trường `socketio` của request (không ghi ra khi rỗng; file cũ vẫn đọc được).

## Tiêu chí chấp nhận

1. WebSocket: handshake đúng (kiểm `Sec-WebSocket-Accept`), gửi/nhận text, ghép frame phân mảnh,
   frame client có mask, trả lời đóng kết nối.
2. Socket.IO: kết nối namespace mặc định và namespace riêng có auth; server nhận được auth.
3. Emit event tới server; server emit lại → client nhận đúng tên và tham số.
4. Emit có ack → nhận ack đúng id và dữ liệu.
5. Namespace bị từ chối → `connect_error` có thông điệp; ngắt từ client → server thấy disconnect.
6. Ping/pong Engine.IO được trả lời (kết nối sống qua nhiều chu kỳ ping).
7. Collection lưu/đọc lại cấu hình Socket.IO; file cũ không có trường này vẫn đọc được.
8. GUI: chọn method SOCKET.IO hiện nút Kết nối và tab Socket.IO; kết quả từ worker hiện trong log;
   chọn request khác thì ngắt; log bị giới hạn số dòng.
9. Không thêm crate vào binary `rt`/GUI; binary và RAM trong ngân sách.
10. Giao diện kiểu Postman (015b): nhiều Arg Text/JSON (JSON sai không gửi), Events lắng nghe, lọc/tìm log.
