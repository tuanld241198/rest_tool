# 008 — Cài đặt: proxy

## Mục tiêu

GUI có nút bánh răng (Cài đặt) trên thanh trên cùng, mở hộp thoại "Cài đặt". Mục đầu tiên là
Proxy với ba chế độ: **Tắt**, **Tuỳ chỉnh**, **Tự phát hiện**. Cài đặt được lưu và áp dụng cho
request gửi sau đó, không cần mở lại app.

## Tiêu chí chấp nhận

| # | Tiêu chí |
|---|----------|
| 1 | Nút bánh răng hiện ở góc phải thanh trên cùng (vẽ được, không phụ thuộc glyph font); bấm mở hộp thoại với cài đặt hiện tại |
| 2 | Hộp thoại có 3 lựa chọn proxy; Tuỳ chỉnh có ô địa chỉ và danh sách bỏ qua; mọi chế độ vẽ được |
| 3 | Tắt: kết nối trực tiếp, bỏ qua mọi proxy (kể cả biến môi trường) |
| 4 | Tuỳ chỉnh: request http/https đi qua proxy đã nhập (thiếu scheme hiểu là `http://`, có thể kèm user:pass); host trong danh sách bỏ qua kết nối trực tiếp |
| 5 | Tự phát hiện (mặc định): biến môi trường `HTTP(S)_PROXY`/`NO_PROXY` và proxy hệ thống (Windows registry, macOS) |
| 6 | Địa chỉ proxy sai (trống, scheme không hỗ trợ như socks5) bị từ chối khi bấm OK, hộp thoại còn mở, cài đặt cũ giữ nguyên |
| 7 | Cài đặt lưu ở `settings.json` trong thư mục cấu hình, file hỏng/thiếu trường thì dùng mặc định |
| 8 | Đổi proxy khi luồng mạng đang chạy: request kế tiếp dùng proxy mới |

## Ngoài phạm vi (để sau)

Proxy SOCKS, PAC/WPAD, cờ `--proxy` cho CLI, proxy riêng cho từng request/collection.
