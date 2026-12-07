# 022 — Bỏ dải tên app/collection trên thanh trên cùng

- Ngày: 2026-12-07
- Kết quả verify: **PASS**
- Nhánh: `claude/20261207-bo-ten-thanh-tren` (tách từ dev @ 156781f)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (1 file, 223 dòng > ngưỡng 200).
- `impact top_bar`: 8 (`draw`, test `top_bar_shows_active_environment_and_resolved_url_renders`,
  `top_bar_fits_narrow_window`, test theme đếm vạch kẻ).
- `impact sidebar`: 8 (cùng các chỗ gọi qua `draw`).
- Quyết định: chỉ đổi phần vẽ; không đổi state. Bỏ hẳn nhãn ở `top_bar`, đặt tên collection ở đầu
  `sidebar` thay chữ "COLLECTION" để thông tin không mất mà cũng không lặp.

## Đã làm

- `top_bar`: bỏ "rest-tool", vạch ngăn, tên collection, tên file, nhãn "● chưa lưu". Thanh chỉ còn
  `[môi trường ▾] [Biến…] │ [Mở…] [Lưu] │ ⚙`. Tooltip nút Lưu: "Có thay đổi chưa lưu (Ctrl+S)" /
  "Đã lưu (Ctrl+S)".
- `sidebar`: tiêu đề cột trái là tên collection (chữ hoa nhỏ, mờ, cắt bớt nếu dài, không chọn được),
  rê chuột thấy đường dẫn file.
- Đã chụp app thật (bản release) để kiểm tra bố cục.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Không vẽ tên app/tên file/"● chưa lưu"; tên collection đúng một lần | PASS | `ui::tests::no_duplicate_app_or_collection_name` |
| 2 | Thanh nằm trọn cửa sổ 900 px; bánh răng mở Cài đặt | PASS | `ui::tests::top_bar_fits_narrow_window`, `ui::tests::clicking_settings_icon_opens_dialog_with_current_settings` |
| 3 | Verify PASS, heap không tăng | PASS | bảng dưới |

## Số đo

Heap (`scripts/bench-heap.ps1`):

| Tình huống | Heap trước (021) | Heap sau | Đỉnh trước | Đỉnh sau |
|---|---|---|---|---|
| idle | 3.85 MB | 3.84 MB | 5.70 MB | 5.67 MB |
| big | 4.33 MB | 4.32 MB | 6.17 MB | 6.14 MB |
| json 2 MB | 7.70 MB | 7.69 MB | 9.60 MB | 9.58 MB |

| Chỉ số | Trước | Sau | Ngân sách |
|---|---|---|---|
| binary rest-tool | 7.06 MB | 7.06 MB | 8 MB |
| binary rt | 2.47 MB | 2.47 MB | 3 MB |
| ws idle | 6.6 MB | 9.0 MB | — |

ws idle 9.0 MB (+36%) là nhiễu đo working set: heap idle giảm (3.85 → 3.84 MB), và các lần đo trước
của cùng code đã dao động 6.2–12.7 MB (report 019, 020).

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Tên file collection chỉ còn trong tooltip (rê chuột vào tên collection ở cột trái).
- 2026-12-07: người dùng đã thử bằng tay trên app thật (bản release của nhánh): ổn.

## Output verify

```text
==> bench
binary rt     : 2.47 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.73 MB (ngân sách 12 MB, 29 mẫu)
5000 request, trung bình 0.085 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      9.00      67.80   50.80      84
big      10.30      87.50   60.30      82
sent      8.80      89.20  109.00      84
json     11.70      91.40  115.40      83


binary rest-tool: 7.06 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    1.80
test      True   22.40
bench     True    1.00
bench-gui True  100.70


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Dải "rest-tool │ tên collection │ tên file" trên thanh trên cùng hơi thừa.

## Đã làm

- Thanh trên cùng chỉ còn các nút: `[môi trường ▾] [Biến…] │ [Mở…] [Lưu] │ ⚙`.
- Tên collection chuyển lên đầu cột trái (thay chữ "COLLECTION"); rê chuột thấy đường dẫn file.
- Bỏ nhãn "● chưa lưu" (nút Lưu đã đổi màu, tooltip nói rõ trạng thái).

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [x] Đã thử trên app thật

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| heap idle | 3.85 MB | 3.84 MB | — |
| binary rest-tool | 7.06 MB | 7.06 MB | 8 MB |

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
