# 005c — Hộp thoại chọn file

- Ngày: 2026-12-01
- Nhánh: `claude/20261201-hop-thoai-chon-file` (từ dev d0f4252)
- Kết quả verify: **PASS** (116 test)
- Commit: xem nhánh

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: bỏ qua (thay đổi dưới ngưỡng), dùng index hiện có.
- Lệnh đã chạy: `callers form_editor`, `impact FormRow`, `callers confirm`.
- Symbol bị ảnh hưởng: `form_editor` có 1 caller (`body_editor`); `FormRow` có 9 symbol liên quan
  (state.rs, ui.rs); `confirm` có 1 caller (`dialogs`). `body_editor` chỉ được gọi từ `editor`
  (đọc trực tiếp ui.rs).
- Quyết định rút ra: chỉ đổi chữ ký hàm nội bộ của ui.rs, không đụng core. Kết quả hộp thoại
  được đưa vào `AppState` (`apply_pick`) để test được không cần cửa sổ.

## Đã làm

- `crates/app/src/file_dialog.rs` (mới): mở hộp thoại chọn file của hệ điều hành trên luồng riêng
  "file-dialog". Kết quả trả về qua channel, rồi gọi `request_repaint` để vẽ lại.
  - Windows dùng `GetOpenFileNameW`, có bộ lọc `*.json` cho collection.
  - Linux dùng `zenity` hoặc `kdialog` nếu máy có; macOS dùng `osascript`.
  - Không có hộp thoại thì nút không hiện.
- `state.rs`:
  - `PickTarget` (dòng form hoặc collection).
  - `request_pick`: chỉ cho một hộp thoại mở một lúc.
  - `apply_pick`:
    - Bỏ qua kết quả không khớp hộp thoại đang mở, dòng đã bị xoá, hoặc khi người dùng huỷ.
    - Khi chọn được file: ghi đường dẫn vào dòng, đặt dòng thành kiểu File và lưu vào collection.
- `ui.rs`:
  - Dòng File của multipart có nút **Chọn…**.
  - Hộp thoại "Mở collection" có nút **Chọn file…**.
  - Hai nút bị khoá khi đang có hộp thoại mở.
  - `App` giữ receiver của hộp thoại đang mở; `logic()` nhận kết quả.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Hộp thoại thật trả về đường dẫn đã chọn (tên có dấu), Huỷ trả về None | Đạt | `file_dialog::tests::native_dialog_returns_chosen_unicode_path_and_none_on_cancel` |
| 2 | Bấm "Chọn…" ở dòng file mở hộp thoại cho đúng dòng; dòng text không có nút | Đạt | `ui::tests::pick_button_on_file_row_requests_dialog` |
| 3 | File đã chọn vào dòng form, dòng thành File, lưu vào collection | Đạt | `picked_file_fills_form_row_and_commits`, `picking_turns_text_row_into_file_row` |
| 4 | Huỷ không đổi gì | Đạt | `cancelled_pick_changes_nothing` |
| 5 | Một hộp thoại một lúc; kết quả cũ/dòng đã xoá bị bỏ qua, không panic | Đạt | `only_one_dialog_at_a_time_and_stale_results_ignored`, `pick_button_on_file_row_requests_dialog` |
| 6 | "Mở collection" nhận đường dẫn từ hộp thoại; hộp thoại đã đóng thì bỏ qua | Đạt | `picked_collection_path_goes_into_open_dialog` |

## Số đo

| Chỉ số | Trước (005) | Sau | Ngân sách |
|--------|-------------|-----|-----------|
| `rt.exe` | 2.06 MB | 2.06 MB | 3 MB |
| `rt` RAM đỉnh | 7.6 MB | 7.59 MB | 12 MB |
| `rest-tool.exe` | 6.24 MB | 6.26 MB (+0.3%) | 8 MB |
| GUI WS (rảnh / 1.000 req / gửi) | 50 / 110 / 110 MB | 109 / 112 / 111 MB | 130 MB |

- GUI lúc rảnh đo được 109 MB, so với 50 MB ở lần đo trước.
  - Số rảnh dao động mạnh giữa các lần đo vì phần lớn là driver OpenGL (AMD ~60 MB).
  - Ở report 004, số rảnh là 114 MB.
  - Code mới chỉ chạy khi bấm nút nên không gây ra mức tăng này.
- Hộp thoại không tốn RAM khi chưa mở.
  - Luồng "file-dialog" chỉ được tạo khi bấm nút và kết thúc ngay sau khi chọn.
  - comdlg32 chỉ được nạp lúc mở hộp thoại.

## Dependency mới (và lý do)

- `windows-sys 0.61` (chỉ trên Windows), bật feature `Win32_Foundation` và `Win32_UI_Controls_Dialogs`.
  - Crate này đã có trong cây phụ thuộc qua winit, nên Cargo.lock chỉ thêm 1 dòng và binary chỉ tăng 0.02 MB.
  - Không dùng `rfd`: crate đó kéo theo COM/IFileDialog cùng nhiều crate windows khác, và trên Linux là GTK hoặc portal.
- Test dùng thêm `Win32_UI_WindowsAndMessaging` và `Win32_System_Threading` (chỉ là dev-dependency).

## Rủi ro / việc còn lại

- Linux cần cài `zenity` hoặc `kdialog`; không có thì nút không hiện và vẫn gõ đường dẫn được.
- Bản macOS chưa có bộ lọc `.json` và chưa chạy thử trên máy Mac.
- Test hộp thoại thật chỉ chạy trên Windows, vì nó điều khiển cửa sổ hộp thoại.

## Gỡ xung đột với dev (biến môi trường, PR #7)

- Đã merge origin/dev 4a479a7 vào nhánh.
- Các chỗ xung đột:
  - `state.rs`: khối "Chọn file" và doc comment mới của `copy_as_curl` nằm cạnh nhau. Giữ cả hai, đưa khối chọn file lên trước mục curl.
  - `ui.rs`: dòng import, gộp `EnvDraft` và `PickTarget`.
  - `work/CURRENT.md`, `work/JOURNAL.md`: giữ cả hai phía.
- Không có dấu xung đột nào còn sót lại.
- Kết quả verify sau merge: **PASS**, 135 test (dev 128 + 7 test của nhánh này).

| Chỉ số | Sau merge | Ngân sách |
|--------|-----------|-----------|
| `rt.exe` | 2.15 MB (tăng do phần biến môi trường của dev) | 3 MB |
| `rt` RAM đỉnh | 7.66 MB | 12 MB |
| `rest-tool.exe` | 6.31 MB | 8 MB |
| GUI WS (rảnh / 1.000 req / gửi) | 68 / 81 / 122 MB | 130 MB |

## Gợi ý mô tả PR

**Thêm hộp thoại chọn file**

- Nút "Chọn…" ở dòng File của body multipart và nút "Chọn file…" trong hộp thoại "Mở collection".
- Windows dùng hộp thoại hệ thống (GetOpenFileNameW), Linux dùng zenity/kdialog, macOS dùng osascript. Không thêm crate GUI.
- Một hộp thoại một lúc; huỷ không đổi gì; có test với hộp thoại thật trên Windows.
- RAM: binary GUI 6.24 → 6.26 MB; không tốn RAM khi chưa mở hộp thoại.

## Output verify

```text
binary rt     : 2.06 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.59 MB (ngân sách 12 MB, 22 mẫu)

scenario  ws_mb ws_peak_mb priv_mb samples
--------  ----- ---------- ------- -------
idle     109.20     109.20  109.40      83
big      112.20     112.20  110.10      79
sent     110.70     110.70  109.30      81

binary rest-tool: 6.26 MB (ngân sách 8 MB)
GUI trong ngân sách.

step        ok seconds
----        -- -------
fmt       True    0.30
clippy    True   20.40
test      True   36.40
bench     True   31.60
bench-gui True  110.50

VERIFY: PASS
```
