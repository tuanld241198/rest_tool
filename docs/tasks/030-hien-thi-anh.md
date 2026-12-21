# 030 — Hiển thị ảnh trong response

Người dùng (2026-12-21): gửi GET tới một ảnh JPEG (CDN trả `content-type: application/octet-stream`),
"muốn hiển thị được ảnh thay vì bytecode".

## Thiết kế

- core: response là ảnh khi Content-Type `image/*` (trừ SVG — văn bản), hoặc Content-Type không nói rõ
  (không có, `application/octet-stream`…, không phải text/JSON/XML/HTML) mà bytes đầu là chữ ký
  PNG/JPEG/GIF/WebP/BMP. Khi đó `ResponseData.image = Some(bytes)` (không sao chép `Bytes`), `body` rỗng:
  chỉ một bản dữ liệu, không còn chuỗi lossy vỡ. `image` không xuất ra JSON (CLI in `"body": ""`).
- GUI: tab Body hiện ảnh thay cho chữ: dòng "Ảnh R×C", ảnh vừa bề rộng khung (không phóng to quá cỡ
  thật), cuộn khi cao hơn khung. Không có nút Copy body / Tìm; Ctrl+F không mở tìm kiếm.
- Giải mã bằng crate `image` (đã có trong GUI qua eframe với png+bmp), chỉ bật thêm jpeg (+~0.15 MB).
  GIF/WebP (+~0.3 MB nữa) chưa bật: vẫn nhận là ảnh nhưng hiện lỗi định dạng; chờ người dùng quyết.
- RAM: chỉ giải mã một lần cho mỗi lần nhận (cache theo `response_gen` trong bộ nhớ tạm egui, một texture
  sống mỗi lúc, bỏ ngay khi response hiện tại không còn là ảnh). Từ chối ảnh > 8 MP trước khi giải mã
  (chỉ đọc header). Ảnh cạnh > 2048 px thu nhỏ theo hệ số nguyên (trung bình khối) → texture ≤ 16 MB.
  Bộ đệm giải mã là tạm thời. Ảnh hỏng: báo "Không hiển thị được ảnh: …", lưu lỗi để không thử lại mỗi khung.

## Tiêu chí chấp nhận

1. Response `image/png` giữ đúng bytes, body rỗng, không xuất `image` ra JSON; SVG và văn bản giữ nguyên.
2. `application/octet-stream` (hay không có Content-Type) với bytes ảnh được nhận là ảnh; văn bản/JSON
   không bao giờ bị nhận là ảnh.
3. Giải mã PNG (đúng màu điểm ảnh) và JPEG; ảnh lớn thu nhỏ ≤ 2048, ảnh quá 8 MP bị từ chối; dữ liệu rác
   báo lỗi không panic.
4. GUI vẽ ảnh thành một texture đúng cỡ, không giải mã lại ở khung sau, không có Copy/Tìm, Ctrl+F không
   mở tìm; chuyển sang response văn bản thì texture được bỏ; ảnh hỏng hiện lỗi.
5. Verify PASS, binary và RAM trong ngân sách.
