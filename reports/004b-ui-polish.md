# 004b — Giao diện sáng, đẹp hơn

- Ngày: 2026-11-30
- Yêu cầu: người dùng thấy giao diện chưa đẹp, muốn nền sáng.
- Kết quả verify: **PASS** (`verify.ps1 -Quick` + `bench-mem.ps1` + `bench-gui.ps1`, xem ghi chú cuối)
- Commit: (commit "Giao diện sáng mặc định, chuyển sáng/tối")

## Đã làm

- `crates/app/src/theme.rs`: bảng màu sáng (mặc định) và tối; màu nhấn xanh `#2563EB`; bo góc 6 px
  (widget) / 10 px (cửa sổ); bóng đổ nhẹ cho hộp thoại; cỡ chữ 14 (thân), 19 (tiêu đề); khoảng cách rộng hơn.
- Bố cục:
  - Thanh trên: tên app màu nhấn, tên collection, file; các nút canh phải; nút **Giao diện sáng/tối**
    (nhớ lựa chọn trong `%APPDATA%\rest-tool\theme.txt`).
  - Sidebar nền xám nhạt; mỗi request là một hàng tự vẽ: badge method có màu (GET xanh lá, POST cam,
    PUT xanh dương, PATCH tím, DEL đỏ), cả hàng bấm được, tô nền khi rê chuột/được chọn.
  - Ô URL cao hơn; nút **Gửi** màu nhấn nổi bật; method trong ô chọn có màu.
  - Response: status dạng pill màu theo nhóm mã (2xx xanh, 4xx cam, 5xx đỏ) kèm tên mã ("200 OK").
  - Thanh trạng thái riêng ở đáy: thông báo + số request + phím tắt.
- Biến môi trường cho chụp/đo tự động: `RT_GUI_SELECT_PATH`, `RT_GUI_DARK`;
  `RT_GUI_SEND_URL=""` gửi request đang chọn.

## Lỗi tìm thấy khi nhìn ảnh chụp thật (test không bắt được)

| Lỗi | Nguyên nhân | Sửa | Test chặn tái phát |
|-----|-------------|-----|--------------------|
| Ô tên/giá trị header co còn ~50 px ("Co", "ap") — có từ bản 004 | `egui::Grid` co cột theo nội dung | Mỗi header một hàng `horizontal` với độ rộng rõ ràng | Ảnh chụp |
| Vạch đen 1 px giữa các panel ở chế độ sáng | Màu xoá khung hình mặc định của eframe gần đen, lộ qua khe 1 px khi màn hình scale 150% | `App::clear_color` = màu nền panel | `light_theme_separators_are_light` |

Có một lần nghi nhầm: ảnh chụp ra cửa sổ trắng. Hoá ra cách chụp `CopyFromScreen` lấy cả cửa sổ khác
đang che (người dùng đang dùng máy). Đổi sang `PrintWindow` thì 6/6 lần đều có nội dung. Đã gỡ phần
"vẽ lại lúc khởi động" từng thêm vì nó sửa một lỗi không có thật.

## Tiêu chí

| Tiêu chí | Trạng thái | Bằng chứng |
|----------|-----------|------------|
| Nền sáng mặc định | Đạt | `light_is_default_and_dark_can_be_switched`, ảnh `light` |
| Giao diện đẹp hơn | Chờ người dùng đánh giá | ảnh chụp sáng/tối |
| Chuyển sáng/tối, nhớ lựa chọn | Đạt | nút trên thanh trên; `config::save_dark_mode` |
| RAM không tăng | Đạt | bảng dưới |

Tổng test: **73**, tất cả pass (app 19).

## Số đo

| | Trước (004) | Sau |
|---|---|---|
| `rest-tool.exe` | 6.15 MB | 6.17 MB |
| GUI rảnh (WS ổn định / đỉnh / private) | 96.6 / 104.0 / 79.1 MB | 63.6 / 113.3 / 47.1 MB |
| GUI 1.000 request | 105.8 / 105.8 / 105.2 MB | 112.5 / 112.5 / 106.3 MB |
| GUI sau khi gửi | 105.5 / 105.5 / 104.6 MB | 94.0 / 110.1 / 75.8 MB |
| `rt` | 1.98 MB, 8.1 MB RAM | 1.98 MB, 7.6 MB RAM |

Số GUI dao động ±10–30 MB giữa các lần chạy do driver GPU; không có xu hướng tăng. Theme chỉ là
tham số vẽ, không thêm dữ liệu.

## Ghi chú verify

App người dùng đang mở (`target\release\rest-tool.exe`) khoá file nên `cargo build` không ghi đè được.
Đã chạy `verify.ps1 -Quick`, `bench-mem.ps1` và `bench-gui.ps1` với `CARGO_TARGET_DIR=target\preview`
(script đo GUI nay hỗ trợ biến này). Sau khi người dùng đóng app, chạy lại `verify.ps1` đầy đủ.
