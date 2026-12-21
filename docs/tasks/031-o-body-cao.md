# 031 — Ô body request giãn hết chiều cao trống

Người dùng (2026-12-21), khi thử bản 030: "cái khoảng để chứa body json nó đang hơi bé".

## Thiết kế

- Ô body thô (JSON/Text/XML) trước cố định 10 dòng (`desired_rows(10)`), phía dưới còn trống khi cửa sổ cao.
- Giờ ô chiếm hết chiều cao còn lại của khung editor (`min_size` = chiều cao vùng cuộn, `auto_shrink`
  tắt), tối thiểu vẫn 10 dòng; kéo khung response lên/xuống thì ô co/giãn theo. Bấm vào chỗ trống phía
  dưới vẫn đặt được con trỏ.
- RAM: chỉ đổi kích thước khung vẽ, không thêm bộ đệm.

## Tiêu chí chấp nhận

1. Cửa sổ 1200×1000: ô body cao hơn 10 dòng rõ rệt, đáy chạm sát (≤ 40 px) khung response và không đè lên nó.
2. Verify PASS.
