# 022 — Bỏ dải tên app/collection trên thanh trên cùng

Người dùng (2026-12-07): dải `rest-tool │ <collection> <file>` trên thanh trên cùng hơi thừa.

## Thiết kế

- Thanh trên cùng chỉ còn các nút bên phải: `[môi trường ▾] [Biến…] │ [Mở…] [Lưu] │ ⚙`.
- Tên app bỏ (đã có trên thanh tiêu đề cửa sổ). Tên collection chuyển lên đầu cột trái, thay chữ
  "COLLECTION" (chữ hoa nhỏ, rê chuột thấy đường dẫn file). Tên file chỉ còn trong tooltip.
- Nhãn "● chưa lưu" bỏ: nút Lưu đã đổi màu khi có thay đổi chưa lưu; tooltip nút Lưu nói rõ trạng thái.

## Tiêu chí chấp nhận

1. Không vẽ tên app, tên file, nhãn "● chưa lưu"; tên collection vẽ đúng một lần —
   `ui::tests::no_duplicate_app_or_collection_name`.
2. Thanh trên cùng vẫn nằm trọn trong cửa sổ 900 px, bánh răng vẫn mở Cài đặt —
   `ui::tests::top_bar_fits_narrow_window`, `ui::tests::clicking_settings_icon_opens_dialog_with_current_settings`.
3. Verify PASS, heap không tăng.
