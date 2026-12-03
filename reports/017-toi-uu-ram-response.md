# 017 — Tối ưu RAM: hiển thị response lớn

- Ngày: 2026-12-03
- Kết quả verify: **PASS**
- Nhánh: `claude/20261203-toi-uu-ram` (tách từ dev @ 4916dba; đã merge dev @ 0d0c282 sau PR #25, chỉ xung đột file nhật ký, verify lại PASS: binary rest-tool 7.04 MB, json ws 10.1 / priv 114.6 MB)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (3 file, 226 dòng > ngưỡng 200). Lần chạy đầu bị ngắt (EPIPE do
  cắt output), chạy lại thành công.
- `explore "response body storage ResponseView formatted json layout galley cache truncate big body"`
  và `explore "response body view rendering layouter LayoutJob json colors TextEdit search highlight"`:
  - body response vẽ ở `response_panel` (ui.rs) bằng `TextEdit::multiline` + layouter `code_job`.
  - `ResponseView` chỉ được dựng ở `ResponseView::from_data` (state.rs) → thêm trường `rows` an toàn.
  - `code_job` có 3 chỗ gọi (body request, body response, arg Socket.IO) → không đổi chữ ký, chỉ gọi theo dòng.
  - `format_body_json` 5 caller → không đụng.
- Quyết định: chỉ đổi phần vẽ body response; ô body request (sửa được) giữ `TextEdit`.

## Đo và phân tích

Heap đo bằng `scripts/bench-heap.ps1` (bộ đếm cấp phát, feature `heap-stats`), lúc app tự đóng sau 4 s:

| Tình huống | Heap trước | Heap sau | Đỉnh trước | Đỉnh sau |
|---|---|---|---|---|
| idle (collection rỗng) | 3.86 MB | 3.86 MB | 5.75 MB | 5.75 MB |
| big (1.000 request) | 4.34 MB | 4.34 MB | 6.22 MB | 6.22 MB |
| **json (response JSON 2 MB)** | **114.66 MB** | **7.01 MB** | **166.33 MB** | **8.99 MB** |

"Trước" = code của dev @ 4916dba (tạm chép `ui.rs`/`state.rs` của dev, đo, rồi khôi phục).

Nguyên nhân: body (định dạng đẹp, cắt còn 512 KB) nằm trong một `TextEdit`. egui dựng galley cho cả
văn bản — mỗi ký tự có glyph + 4 đỉnh + 6 chỉ số mesh, ~200 byte/ký tự — kể cả phần ngoài màn hình,
và giữ thêm bản của khung hình trước trong cache (đỉnh 166 MB).

Ngoài chỗ này, heap app lúc rảnh chỉ ~4 MB (chủ yếu font/egui), không còn chỗ lớn để giảm; phần còn
lại của Private Bytes là driver OpenGL (report 010).

## Đã làm

- `state.rs`: `ResponseView.rows: Vec<u32>` (byte đầu từng dòng hiển thị, ~4 byte/dòng), `display_rows`
  (tách theo `\n`, dòng > `MAX_ROW_BYTES` = 1 KB cắt đúng ranh giới ký tự), `row(i)` (bỏ `\r\n`), `row_of(byte)`.
- `ui.rs`: `response_body()` dùng `ScrollArea::show_rows`: chỉ dựng chữ các dòng đang thấy, mỗi dòng một
  `Label` (chọn/chép chữ được), tô màu JSON và tô chỗ khớp theo dòng. Tìm kiếm: đặt sẵn vị trí cuộn dọc cho
  dòng chứa chỗ khớp, rồi `scroll_to_rect` chính xác (cả ngang). Tô màu JSON giờ áp dụng cho mọi body hiển thị
  (trước bị tắt khi > 256 KB vì tốn).
- `heapstat.rs` + feature `heap-stats` (Cargo.toml app): bộ đếm cấp phát, ghi số đo khi tự đóng. Không có
  trong bản phát hành (binary không đổi: 7.02 MB).
- `testkit`: route `/json/{kb}` (JSON viết liền ~kb KB). `scripts/bench-heap.ps1` (mới, không nằm trong verify).
  `scripts/bench-gui.ps1`: thêm tình huống `json`.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test / kiểm chứng |
|---|----------|-----------|-------------------|
| 1 | Số đo heap trước/sau | Đạt | bảng trên |
| 2 | Heap JSON 2 MB < 20 MB, tình huống khác không tăng | Đạt | 114.66 → 7.01 MB; idle/big giữ nguyên |
| 3 | Chia dòng / cắt dòng dài đúng | Đạt | `state::tests::display_rows_split_lines_and_chunk_long_ones` |
| 4 | Tìm kiếm cuộn tới dòng xa | Đạt | `ui::tests::search_scrolls_to_match_on_far_row_of_long_body`, `ctrl_f_searches_response_body` |
| 5 | Không crate mới, binary trong ngân sách, verify PASS | Đạt | 7.02 MB; output dưới |

## Số đo (bench-gui)

| Tình huống | ws trước | ws sau | ws đỉnh trước | ws đỉnh sau | priv trước | priv sau |
|---|---|---|---|---|---|---|
| idle | 11.6 | 9.3 | 78.0 | 71.3 | 69.2 | 63.3 |
| big | 6.8 | 6.7 | 81.1 | 77.2 | 106.3 | 110.1 |
| sent | 6.2 | 6.3 | 56.1 | 80.5 | 105.4 | 109.3 |
| **json** | 11.8 | 10.2 | **143.1** | **78.6** | 80.2 | 114.4 |

(MB; "trước" đo trên code dev bằng `bench-gui.ps1` mới với `CARGO_TARGET_DIR=target\before`.)
Private Bytes và ws đỉnh dao động mạnh giữa các lần chạy vì phụ thuộc driver OpenGL (cùng tình huống idle:
63–109 MB); ws ổn định thấp ở cả hai bản vì trình trim (task 010) đẩy trang không dùng ra khỏi RAM vật lý.
Số đáng tin là heap ở bảng trên. Binary: rt 2.45 MB, rest-tool 7.02 MB (không đổi).

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Ngân sách hiện tại (ws ổn định 40 MB, private 125 MB) **không chặn được** lỗi này quay lại: bản cũ vẫn
  qua ngân sách. Muốn verify chặn thì cần ngân sách mới, ví dụ ws đỉnh tình huống `json` hoặc chạy
  `bench-heap.ps1` trong verify với ngân sách heap — cần người dùng đồng ý.
- Ô body của **request** vẫn là `TextEdit` dựng cả văn bản: dán body vài trăm KB vào đó cũng tốn tương tự.
- Chọn chữ trong body response: kéo chọn qua nhiều dòng được (label chọn được của egui), nhưng chỉ trong
  phần đang thấy; chép cả body dùng nút "Copy body".
- Dòng dài > 1 KB hiển thị thành nhiều dòng (cắt cứng), JSON trong đoạn bị cắt có thể tô màu sai ở chỗ cắt.
- Chưa thử bằng tay trên app thật.

## Output verify

```text
==> bench
binary rt     : 2.45 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.04 MB (ngân sách 12 MB, 25 mẫu)
5000 request, trung bình 0.079 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      9.30      71.30   63.30      82
big       6.70      77.20  110.10      81
sent      6.30      80.50  109.30      82
json     10.20      78.60  114.40      77


binary rest-tool: 7.02 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    4.20
test      True   38.20
bench     True   45.80
bench-gui True  112.30


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Tối ưu RAM của app, xem có tối ưu được gì không.

## Đã làm

- Đo heap của app (feature `heap-stats` + `scripts/bench-heap.ps1`, không có trong bản phát hành): rảnh ~4 MB; hiển thị response JSON 2 MB lên 114 MB (đỉnh 166 MB).
- Body response giờ chỉ dựng chữ cho các dòng đang thấy (`ScrollArea::show_rows`) thay vì một TextEdit chứa cả body: **114.66 → 7.01 MB heap, đỉnh 166 → 9 MB**. Vẫn tô màu JSON, chọn/chép chữ, Ctrl+F cuộn tới chỗ khớp.
- testkit `/json/{kb}`; bench-gui thêm tình huống `json`.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| heap, response JSON 2 MB | 114.66 MB | 7.01 MB | — |
| heap đỉnh, response JSON 2 MB | 166.33 MB | 8.99 MB | — |
| ws đỉnh, tình huống json | 143.1 MB | 78.6 MB | — |
| binary rest-tool | 7.02 MB | 7.02 MB | 8 MB |

## Rủi ro / còn lại

- Ngân sách hiện tại chưa chặn được lỗi này quay lại.
- Ô body của request vẫn dựng cả văn bản.

## Cách tự thử

    git fetch origin
    git switch claude/20261203-toi-uu-ram
    cargo run --release -p rest-tool

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
