# 021 — Gọn thanh công cụ: chỉ Lưu, Mở, môi trường; còn lại vào Cài đặt

Người dùng yêu cầu (2026-12-07): thanh công cụ trên cùng chỉ giữ Lưu, Mở, biến môi trường; còn lại
đưa vào Cài đặt; bố cục hài hoà hơn.

## Thiết kế

- Thanh trên cùng: `rest-tool │ <collection> <file> ● chưa lưu` ở trái;
  `[môi trường ▾] [Biến…] │ [Mở…] [Lưu] │ ⚙` ở phải. Mở/Lưu cùng độ rộng; Lưu tô màu nhấn khi có
  thay đổi chưa lưu. Chữ trên thanh không chọn được (không bị bôi xanh khi kéo chuột).
- Hộp thoại Cài đặt có ba mục: **Giao diện** (Sáng/Tối, áp dụng ngay), **Dữ liệu** (Import collection…,
  Export collection…, Import cURL… — mở hộp thoại tương ứng thay cho Cài đặt), **Proxy** (như cũ, áp dụng khi OK).

## Tiêu chí chấp nhận

1. Cài đặt vẽ được ở cả sáng/tối; Import/Export/cURL mở đúng hộp thoại —
   `ui::tests::settings_dialog_opens_import_export_and_curl`.
2. Nút bánh răng vẫn mở Cài đặt với cài đặt hiện tại —
   `ui::tests::clicking_settings_icon_opens_dialog_with_current_settings`.
3. Thanh trên cùng nằm trọn trong cửa sổ hẹp 900 px — `ui::tests::top_bar_fits_narrow_window`.
4. Verify PASS, heap không tăng.
