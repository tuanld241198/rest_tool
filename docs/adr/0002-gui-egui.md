# ADR 0002 — Giao diện dùng egui (eframe)

- Ngày: 2026-11-30
- Trạng thái: Chấp nhận (người dùng chọn)

## Bối cảnh

Cần giao diện cho rest_tool nhưng mục tiêu số 1 vẫn là ít RAM, binary nhỏ. Các lựa chọn đã cân nhắc:
egui, iced, Tauri.

## Quyết định

Dùng `egui` qua `eframe`, backend `glow` (OpenGL), tắt các feature mặc định không cần.
GUI nằm ở `crates/app`, chỉ gọi vào `core`; không có logic nghiệp vụ trong `app`.

## Hệ quả

- Rust thuần, không webview: RAM và binary thấp hơn nhiều so với Tauri.
- Immediate mode: code UI ngắn, dễ sửa. Giao diện kiểu công cụ dev, ít bóng bẩy.
- Trạng thái UI tách thành struct thuần (`AppState`) với các hành động test được không cần
  màn hình; phần vẽ có thể test headless bằng `egui_kittest`.
- Cần ngân sách RAM riêng cho GUI (đặt ở task 004 sau khi đo bản đầu tiên).

## Cập nhật sau task 004 (đo thực tế)

- glow: ~97–106 MB Working Set, phần lớn là driver OpenGL (`atio6axx.dll` ~60 MB trên máy AMD).
- wgpu (DX12) đã thử: 316–339 MB đỉnh, binary 10.4 MB → loại.
- Font mặc định của egui thiếu chữ tiếng Việt; app nạp font hệ thống (Verdana 238 KB trước tiên).
- Hướng giảm tiếp: renderer CPU (không driver GPU) — chờ người dùng quyết.
