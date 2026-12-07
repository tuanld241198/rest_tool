# 021 — Gọn thanh công cụ: chỉ Lưu, Mở, môi trường; còn lại vào Cài đặt

- Ngày: 2026-12-07
- Kết quả verify: **PASS**
- Nhánh: `claude/20261207-thanh-cong-cu` (tách từ dev @ 340fd87)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (3 file, 402 dòng > ngưỡng 200).
- `codegraph explore` thanh công cụ + hộp thoại Cài đặt: `top_bar`, `gear_button`, `environment_picker`,
  `dialogs`, `settings_dialog`, `confirm`.
- `impact top_bar`: 7 (`draw`, test `top_bar_shows_active_environment_and_resolved_url_renders`, test theme
  `light_theme_separators_are_light` — đếm vạch kẻ, nên vạch ngăn mới phải cùng màu viền).
- `impact gear_button`: 3; `settings_dialog`: 1 caller (`dialogs`).
- Quyết định: không đổi `AppState`; nút trong Cài đặt trả về `SettingsAction`, `dialogs()` xử lý sau cửa
  sổ (đổi giao diện cần `Context`, Export cần `export_path`).

## Đã làm

- `top_bar`: bỏ Giao diện sáng/tối, Import…, Export…, Import cURL. Bố cục:
  `rest-tool │ <collection> <file> ● chưa lưu` … `[môi trường ▾] [Biến…] │ [Mở…] [Lưu] │ ⚙`.
  Mở/Lưu cùng độ rộng; Lưu tô màu nhấn khi có thay đổi chưa lưu; chữ trên thanh không chọn được
  (trước đây kéo chuột làm "rest-tool" bị bôi xanh).
- `settings_dialog`: ba mục Giao diện (Sáng/Tối, áp dụng ngay và lưu như nút cũ), Dữ liệu (Import collection…,
  Export collection…, Import cURL… + mẹo dán curl vào ô URL), Proxy (như cũ).
- `SettingsAction` + `settings_action`: Import/Export/cURL thay chỗ Cài đặt (mỗi lúc một hộp thoại).
- Đã chụp app thật (bản release, PrintWindow) ở thanh chính, Cài đặt sáng và tối để kiểm tra bố cục.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Cài đặt vẽ được sáng/tối; Import/Export/cURL mở đúng hộp thoại | PASS | `ui::tests::settings_dialog_opens_import_export_and_curl` |
| 2 | Bánh răng mở Cài đặt với cài đặt hiện tại | PASS | `ui::tests::clicking_settings_icon_opens_dialog_with_current_settings` |
| 3 | Thanh trên cùng nằm trọn trong cửa sổ 900 px | PASS | `ui::tests::top_bar_fits_narrow_window` |
| 4 | Verify PASS, heap không tăng | PASS | bảng dưới |

## Số đo

Heap (`scripts/bench-heap.ps1`):

| Tình huống | Heap trước (020) | Heap sau | Đỉnh trước | Đỉnh sau |
|---|---|---|---|---|
| idle | 3.86 MB | 3.85 MB | 5.75 MB | 5.70 MB |
| big | 4.34 MB | 4.33 MB | 6.23 MB | 6.17 MB |
| json 2 MB | 7.71 MB | 7.70 MB | 9.66 MB | 9.60 MB |

| Chỉ số | Trước | Sau | Ngân sách |
|---|---|---|---|
| binary rest-tool | 7.06 MB | 7.06 MB | 8 MB |
| binary rt | 2.47 MB | 2.47 MB | 3 MB |
| ws idle | 10.7 MB (020, nhiễu) | 6.6 MB | — |

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Đổi giao diện giờ cần hai bước (⚙ → Sáng/Tối) thay vì một nút trên thanh.
- 2026-12-07: người dùng đã thử bằng tay trên app thật (bản release của nhánh): ổn.

## Output verify

```text
==> bench
binary rt     : 2.47 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.73 MB (ngân sách 12 MB, 28 mẫu)
5000 request, trung bình 0.085 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      6.60      92.20  108.90      79
big       7.40      65.70  110.30      80
sent      6.80      84.60  109.40      78
json     11.20      54.60  115.00      81


binary rest-tool: 7.06 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    2.20
test      True   23.60
bench     True    1.00
bench-gui True  101.00


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Thanh công cụ trên cùng chỉ giữ Lưu, Mở, biến môi trường; còn lại đưa vào Cài đặt; bố cục hài hoà hơn.

## Đã làm

- Thanh trên cùng: `rest-tool │ collection` bên trái; `[môi trường ▾] [Biến…] │ [Mở…] [Lưu] │ ⚙` bên phải.
- Lưu tô màu nhấn khi có thay đổi chưa lưu; Mở/Lưu cùng độ rộng; chữ trên thanh không bị bôi xanh khi kéo chuột.
- Cài đặt có ba mục: Giao diện (Sáng/Tối), Dữ liệu (Import collection, Export collection, Import cURL), Proxy.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [x] Đã thử trên app thật

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| heap idle | 3.86 MB | 3.85 MB | — |
| binary rest-tool | 7.06 MB | 7.06 MB | 8 MB |

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
