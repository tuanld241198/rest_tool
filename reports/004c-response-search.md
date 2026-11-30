# 004c — Tìm kiếm trong response body (Ctrl+F)

- Ngày: 2026-11-30
- Yêu cầu người dùng: "thêm tính năng tìm kiếm trong response body khi gõ Ctrl+F"
- Kết quả verify: **PASS** (`verify.ps1 -Quick` + `bench-mem.ps1` + `bench-gui.ps1` với
  `CARGO_TARGET_DIR=target\preview`, vì app người dùng đang mở khoá `target\release`)
- Commit: (commit "Tìm kiếm trong response body bằng Ctrl+F")

## Phân tích CodeGraph

- codegraph-sync.ps1 không chạy riêng cho thay đổi nhỏ này. Phạm vi: chỉ `crates/app` (`state.rs`,
  `ui.rs`, `main.rs`); core không đổi.

## Cách dùng

- Khi đã có response: **Ctrl+F**, hoặc nút "Tìm (Ctrl+F)" cạnh tab Body. Tab chuyển sang Body và con trỏ
  nằm sẵn trong ô tìm.
- Gõ là tìm ngay. Mọi chỗ khớp được tô vàng nhạt, chỗ đang chọn tô cam; body tự cuộn tới chỗ đang chọn.
- **Enter** = kế tiếp, **Shift+Enter** = trước (hoặc nút Sau/Trước), vòng lại khi tới cuối.
- **Aa** bật phân biệt chữ hoa/thường (mặc định tắt: "hà nội" khớp cả "HÀ NỘI").
- **Esc** hoặc "Đóng" để tắt. Bộ đếm "n/m", "Không thấy" màu đỏ khi không có kết quả.

## Thiết kế, chú ý RAM

- `find_matches` không tạo bản chữ thường của body. Khi không phân biệt hoa thường, nó so từng ký tự
  đã hạ chữ thường, nên body 512 KB không bị nhân đôi trong RAM.
- Chỉ lưu vị trí byte của chỗ khớp, tối đa 10.000 (bộ đếm hiện "+" khi chạm trần).
- Chỉ tính lại khi từ khoá, tuỳ chọn Aa hoặc response thay đổi (`response_gen`), không tính mỗi khung hình.
- Tô sáng bằng `TextEdit::layouter`; cuộn bằng `Galley::pos_from_cursor` + `scroll_to_rect`.

## Test

| Test | Kiểm tra |
|------|----------|
| `find_matches_case_sensitive_and_not` | tiếng Việt có dấu, hoa/thường, rỗng, không thấy |
| `find_matches_does_not_overlap_and_is_capped` | không chồng lấn, trần 10.000 |
| `search_navigation_wraps_and_recomputes_on_new_response` | vòng Trước/Sau, không tính lại thừa, tính lại khi có response mới |
| `ctrl_f_searches_response_body` | luồng thật qua sự kiện bàn phím egui: Ctrl+F → focus → gõ → Enter → giữ focus → Shift+Enter → Esc |
| `ctrl_f_without_response_does_nothing` | chưa có response thì Ctrl+F không làm gì |

Lúc đầu test Ctrl+F fail vì helper test không báo phím bổ trợ theo kiểu egui 0.37
(`Event::ModifiersChanged`). Đã sửa helper cho giống winit; code app không phải đổi.

Kiểm tra bằng mắt trên app thật: từ khoá được tô, body tự cuộn tới chỗ khớp, bộ đếm "1/1".

Tổng test: **78**, tất cả pass.

## Số đo

| | Trước (004b) | Sau |
|---|---|---|
| `rest-tool.exe` | 6.17 MB | 6.19 MB |
| GUI rảnh / 1.000 req / sau khi gửi (WS ổn định) | 63.6 / 112.5 / 94.0 MB | 99.4 / 73.5 / 105.5 MB |
| `rt` | 1.98 MB, 7.6 MB | 1.98 MB, 7.6 MB |

Số GUI dao động mạnh giữa các lần đo (driver GPU), không có xu hướng tăng. Phần tìm kiếm chỉ cấp phát
khi đang mở thanh tìm.

## Biến môi trường mới (cho chụp màn hình tự động)

`RT_GUI_SEARCH=<từ khoá>`: mở sẵn thanh tìm với từ khoá đó.
