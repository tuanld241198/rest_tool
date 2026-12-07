# 018 — Số dòng và thu gọn khối JSON trong body response

- Ngày: 2026-12-04
- Kết quả verify: **PASS**
- Nhánh: `claude/20261204-json-so-dong-thu-gon` (tách từ dev @ ec678b7)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (11 file, 702 dòng > ngưỡng 200).
- `codegraph impact ResponseView`: 16 symbol, chỉ trong `crates/app/src/state.rs` và `ui.rs`
  (`from_data`, `receive`, `response_body`, `response_panel`, `App::logic` và các test).
- `codegraph callers response_body`: 1 (`response_panel`); `callers display_rows`: 1 (`from_data`)
  → đổi kiểu trả về của hai hàm này an toàn.
- Quyết định: toàn bộ trạng thái thu gọn nằm trong `ResponseView` (mất khi có response mới, đúng ý);
  thao tác đi qua `AppState::toggle_fold` / `reveal_search_target` để test được không cần màn hình.

## Đã làm

- `state.rs` (`ResponseView`):
  - `cont`: chỉ số dòng hiển thị là phần cắt tiếp của dòng dài (thường rỗng); `line_no(i)`, `line_count()`.
  - `pretty`, `folds: Vec<(u32, u32)>`, `visible: Vec<u32>` (chỉ có khi có khối thu gọn).
  - `fold_opener` (dòng kết thúc bằng `{`/`[`, chỉ JSON đẹp), `fold_end` (tìm dấu đóng khớp, bỏ qua ngoặc
    trong chuỗi; body bị cắt thì tới dòng cuối), `toggle_fold`, `reveal`, `visible_len/row/index`.
  - `display_rows` trả thêm danh sách dòng cắt tiếp.
- `AppState::toggle_fold`, `AppState::reveal_search_target`.
- `ui.rs` `response_body`: mỗi dòng = cột số dòng (painter, căn phải, màu mờ) + nút tam giác (vẽ tay) +
  nội dung; dòng đã thu gọn thêm `… }  (N dòng)`. Cuộn tới chỗ khớp tính theo dòng đang hiện.
- 018b — người dùng thấy hai dòng hơi thưa. Nguyên nhân: theme đặt `interact_size.y = 28` (cho nút
  bấm), `ui.horizontal` của mỗi dòng giữ chiều cao tối thiểu đó, cộng `item_spacing.y = 7`
  → mỗi dòng 35 px trong khi chữ monospace cao 15 px. Sửa: `tight_lines` (trong `ui.scope` riêng của body)
  đặt khoảng cách 1 px và chiều cao tối thiểu = một dòng chữ → **35 → 16 px mỗi dòng**.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Số dòng, bỏ phần cắt tiếp | PASS | `state::tests::line_numbers_skip_continuation_rows` |
| 2 | Dòng mở/đóng khối, thu gọn lồng nhau, dòng đang hiện | PASS | `state::tests::json_blocks_fold_and_unfold` |
| 3 | Văn bản thường không thu gọn; JSON bị cắt | PASS | `state::tests::plain_text_and_truncated_json_folding` |
| 4 | Vẽ khối thu gọn; tìm trong khối thu gọn thì mở ra và cuộn tới | PASS | `ui::tests::folded_json_renders_and_search_inside_fold_reveals_it` |
| 5 | Heap không tăng đáng kể, verify PASS | PASS | bảng dưới |
| 6 | (018b) Dòng body sát nhau: cao bằng một dòng chữ, cách nhau 1 px (theme thật) | PASS | `ui::tests::body_rows_are_as_tall_as_one_text_line` |

## Số đo

Heap (`scripts/bench-heap.ps1`):

| Tình huống | Heap trước (017) | Heap sau | Đỉnh trước | Đỉnh sau |
|---|---|---|---|---|
| idle | 3.86 MB | 3.86 MB | 5.75 MB | 5.75 MB |
| big | 4.34 MB | 4.34 MB | 6.22 MB | 6.23 MB |
| json 2 MB | 7.01 MB | 7.04 MB | 8.99 MB | 8.32 MB |

bench-gui:

| Chỉ số | Trước (017 sau merge) | Sau | Ngân sách |
|---|---|---|---|
| binary rest-tool | 7.04 MB | 7.05 MB | 8 MB |
| binary rt | 2.47 MB | 2.47 MB | 3 MB |
| ws json | 10.1 MB | 33.8 / 14.6 / 11.1 MB (3 lần đo) | 40 MB |

Lần verify đo ws `json` 33.8 MB; đo lại hai lần ngay sau đó được 14.6 và 11.1 MB, trong khi heap gần như
không đổi (7.01 → 7.04 MB) → là nhiễu đo working set (cùng lúc `sent` dao động 6.4–11.0 MB, private
51–110 MB do driver OpenGL), không phải do code.

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Thu gọn chỉ có với JSON đã định dạng đẹp (≤ 2 MB). JSON lớn hơn hiển thị nguyên văn, không thu gọn.
- Body bị cắt ở 512 KB: khối mở mà không có dấu đóng thì thu gọn tới dòng cuối.
- Trạng thái thu gọn mất khi gửi lại request (response mới).
- Chưa thử bằng tay trên app thật.

## Output verify (018b, lần chạy cuối)

```text
==> bench
binary rt     : 2.47 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.05 MB (ngân sách 12 MB, 17 mẫu)
5000 request, trung bình 0.078 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      6.20      89.20  107.10      84
big       6.90      76.50  108.30      83
sent      6.30      79.50  107.40      81
json     11.80      83.10   52.10      81


binary rest-tool: 7.05 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.30
clippy    True    1.40
test      True   20.90
bench     True    1.00
bench-gui True  101.30


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Response JSON chưa hiển thị số thứ tự dòng; thêm tính năng thu gọn field JSON.

## Đã làm

- Cột số dòng bên trái body response (không lẫn vào chữ khi chép; dòng dài bị cắt chỉ dòng đầu có số).
- Nút tam giác ở dòng mở `{`/`[` của JSON: thu gọn thành `… }  (N dòng)`, khối lồng nhau thu gọn độc lập.
- Ctrl+F trúng chỗ nằm trong khối thu gọn thì tự mở khối và cuộn tới.
- Dòng body sát nhau như trình soạn thảo: 35 px → 16 px mỗi dòng.
- Ít RAM: số dòng tính khi vẽ; chỉ lưu các khối đang thu gọn; dấu đóng tìm khi bấm.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| heap, response JSON 2 MB | 7.01 MB | 7.04 MB | — |
| binary rest-tool | 7.04 MB | 7.05 MB | 8 MB |

## Rủi ro / còn lại

- Chỉ thu gọn được JSON đã định dạng đẹp (≤ 2 MB).

## Cách tự thử

    git fetch origin
    git switch claude/20261204-json-so-dong-thu-gon
    cargo run --release -p rest-tool

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
