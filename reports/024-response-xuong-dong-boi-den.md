# 024 — Response body: xuống dòng field dài, giữ bôi đen khi cuộn

- Ngày: 2026-12-09
- Kết quả verify: **PASS**
- Nhánh: `claude/20261209-response-xuong-dong-boi-den` (tách từ dev @ 33505f5; chưa gồm task 023)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **bỏ qua** (1 file / 83 dòng, dưới ngưỡng 5 file / 200 dòng).
- `explore "response body rendering show_rows selection ResponseView rows display_rows"`: body vẽ bằng
  `show_rows`, mỗi dòng một `Label` chọn được chữ → chọn của egui gắn với widget, dòng neo cuộn khỏi
  màn hình thì mất (lỗi 2, 3). Dòng dài cắt cứng `MAX_ROW_BYTES` = 1024 byte, khung `ScrollArea::both`
  → field dài chạy ngang (lỗi 1, 3).
- `impact`: `response_body` 3 (`response_panel`, `draw`), `response_panel` 8 (`draw` + test ui),
  `display_rows` 9 (`from_data` + 6 test state), `ResponseView` 37 (method của nó + test).
- Quyết định: giữ `show_rows` (RAM); xuống dòng theo bề rộng đo được để mọi dòng vẫn cao bằng nhau;
  vùng chọn lưu theo byte trong `ResponseView`, tự vẽ, không phụ thuộc widget.

## Đã làm

- `state.rs`
  - `wrap_rows(body, max_w, width)`: cắt dòng hiển thị theo bề rộng (ít nhất một ký tự mỗi dòng).
  - `ResponseView::rewrap(max_w, width)`: chỉ chạy khi bề rộng đổi (`wrap_px`); khối thu gọn đổi qua
    byte rồi về dòng mới nên không hỏng. Lúc mới nhận response vẫn cắt theo `display_rows` như cũ cho tới
    khung hình đầu tiên.
  - `ResponseView::sel` (byte neo, byte con trỏ) + `selection()`; `word_at` cho nháy đúp.
- `ui.rs`
  - `response_panel` gọi `rewrap` với bề rộng phần chữ (`BodyGeometry`: trừ cột số dòng, nút thu gọn,
    thanh cuộn). ASCII dùng bề rộng `0` của font đơn cách; ký tự khác (chữ có dấu lấy từ font hệ thống)
    hỏi font.
  - Body chỉ cuộn dọc (tab Headers vẫn cuộn hai chiều).
  - `response_body`: mỗi dòng vẽ galley trực tiếp, vùng nhận chuột phủ hết phần còn lại của dòng;
    nền bôi đen vẽ trước chữ. `select_in_body`: nhấn đặt neo (Shift giữ neo cũ, bỏ focus ô nhập), kéo
    kéo dài, kéo ra ngoài khung thì tự cuộn (chỉ vẽ lại liên tục trong lúc đó), thả tại chỗ bỏ chọn,
    nháy đúp chọn từ. `copy_selection`: Ctrl+C chép phần bôi đen khi không có ô nhập đang focus.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Field dài xuống dòng trong khung, không tràn, không mất chữ | PASS | `ui::tests::long_field_wraps_inside_response_panel`, `state::tests::long_lines_wrap_to_width` |
| 2 | Đổi bề rộng khung giữ khối thu gọn | PASS | `state::tests::rewrap_keeps_folds` |
| 3 | Bôi đen còn khi cuộn xa rồi về; kéo ra ngoài khung tự cuộn; Ctrl+C đúng; nhấn-thả bỏ chọn | PASS | `ui::tests::selection_survives_scrolling_and_extends_past_panel` |
| 4 | Nháy đúp chọn đúng một giá trị | PASS | `state::tests::word_at_stops_at_json_punctuation_and_selection_is_ordered` |
| 5 | Verify PASS, RAM trong ngân sách | PASS | bảng dưới |

## Số đo

Heap (`scripts/bench-heap.ps1`):

| Tình huống | Heap trước (022, dev) | Heap sau | Đỉnh trước | Đỉnh sau |
|---|---|---|---|---|
| idle | 3.84 MB | 3.84 MB | 5.67 MB | 5.67 MB |
| big | 4.32 MB | 4.32 MB | 6.14 MB | 6.14 MB |
| json 2 MB | 7.69 MB | 5.24 MB | 9.58 MB | 8.56 MB |

| Chỉ số | Trước | Sau | Ngân sách |
|---|---|---|---|
| binary rest-tool | 7.06 MB | 7.07 MB | 8 MB |
| binary rt | 2.47 MB | 2.47 MB | 3 MB |

Heap JSON giảm ~2.4 MB: các dòng không còn là label chọn được chữ (egui không phải giữ trạng thái
chọn/galley cho từng label). Bảng dòng hiển thị lớn hơn một chút khi có dòng dài (4 byte mỗi dòng xuống
dòng thêm).

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Xuống dòng cắt theo ký tự (không tìm chỗ khoảng trắng), giống trình soạn thảo code với giá trị dài
  không có khoảng trắng (token, base64).
- Ký tự rộng gấp đôi (chữ Hán…) đo theo font; nếu font dự phòng thiếu glyph thì có thể lệch vài px.
- Bôi đen tự làm: chưa có Ctrl+A trong body (nút "Copy body" vẫn chép cả body).
- Nhánh tách từ dev chưa có task 023 (thanh tab); hai nhánh sửa vùng khác nhau của `ui.rs`/`state.rs`.
- Chưa thử bằng tay trên app thật; test giao diện chạy qua egui không cửa sổ.

## Output verify

```text
==> bench
binary rt     : 2.47 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.77 MB (ngân sách 12 MB, 28 mẫu)
5000 request, trung bình 0.079 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      8.30      93.90  106.00      79
big       7.20      83.40  108.00      76
sent      6.80      46.20  107.30      78
json     11.20      86.90   82.40      79


binary rest-tool: 7.07 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    2.10
test      True   24.00
bench     True    1.10
bench-gui True  101.20


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Phần nhận response:
- Field quá dài cần xuống dòng.
- Bôi đen rồi cuộn chuột xuống thì mất bôi đen.
- Bôi đen khi kết quả dài: thanh trượt ngang bị đẩy ra giữa, kéo về đầu thì mất bôi đen.

## Đã làm

- Body response xuống dòng theo bề rộng khung, chỉ còn cuộn dọc (vẫn chỉ dựng các dòng đang thấy).
- Bôi đen tự quản lý theo vị trí trong body: không mất khi cuộn chuột, kéo thanh trượt; kéo chuột ra
  ngoài khung thì tự cuộn; Shift+bấm nối vùng chọn; nháy đúp chọn một giá trị; Ctrl+C chép.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| heap idle | 3.84 MB | 3.84 MB | — |
| heap json 2 MB | 7.69 MB | 5.24 MB | — |
| binary rest-tool | 7.06 MB | 7.07 MB | 8 MB |

## Rủi ro / còn lại

- Xuống dòng cắt theo ký tự, không theo từ.
- Chưa có Ctrl+A trong body.

## Cách tự thử

    git fetch origin
    git switch claude/20261209-response-xuong-dong-boi-den
    cargo run --release -p rest-tool

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
