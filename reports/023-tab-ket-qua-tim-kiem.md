# 023 — Giữ kết quả khi đổi request, thanh tab, tìm request theo URL

- Ngày: 2026-12-09
- Kết quả verify: **PASS**
- Nhánh: `claude/20261209-tab-ket-qua-tim-kiem` (tách từ dev @ 33505f5)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **bỏ qua** (1 file / 83 dòng, dưới ngưỡng 5 file / 200 dòng).
- `explore "open request tab switching, response stored per tab, select request from collection"`:
  `AppState::select` chỉ lấy lại `parked` (kết quả về lúc đang ở request khác) và ghi đè
  `self.response` → kết quả đã xem bị bỏ khi đổi request. Đó là gốc lỗi.
- `impact`: `select` 48 (phần lớn test state.rs), `receive` 10, `drop_orphans` 6 (`switch_collection`,
  `delete`, `confirm`), `mark` 6 (`tree`, `sidebar`), `sidebar` 8 (`draw` + test ui), `save_draft_as` 5.
- `affected state.rs ui.rs`: không có test tích hợp nào của crate app; test đều là unit trong
  `state.rs`/`ui.rs` → chạy toàn bộ test của bin `rest-tool`.
- Quyết định: dùng lại cơ chế `parked` (thêm cờ `unseen`) thay vì cấu trúc mới; chỉ giữ kết quả cho
  tab đang mở và giới hạn số tab để RAM có trần.

## Đã làm

- `state.rs`
  - `tabs: Vec<ItemId>`: request đã mở. `select` thêm tab, cất kết quả đang hiện (Done/Failed) của
    request cũ vào `parked` bằng `mem::replace` (chuyển, không chép). Bấm lại request đang mở: không
    làm gì (trước đây xoá kết quả đang hiện).
  - `Parked { id, state, unseen }`: chấm "có kết quả chưa xem" chỉ khi `unseen` (kết quả về lúc đang
    ở request khác), kết quả đã xem không hiện chấm.
  - `close_tab`: bỏ kết quả, huỷ job đang chạy của tab; đóng tab đang xem thì sang tab phải/trái,
    hết tab thì về request nháp.
  - `MAX_TABS = 10`: mở tab thứ 11 thì đóng tab cũ nhất không đang chạy.
  - Xoá request / đổi collection đóng tab tương ứng (`drop_orphans`); lưu nháp thành request thì mở tab.
  - `find_requests(query)`: request có URL chứa chuỗi (không phân biệt hoa thường; chuỗi ASCII so
    từng byte không cấp phát, có dấu thì `to_lowercase`), theo thứ tự trong cây.
- `ui.rs`
  - `tab_bar`/`tab_chip`: thanh ngang trên editor + response (bên phải cột trái), cuộn ngang khi nhiều.
    Mỗi tab: badge method, tên (cắt ở 160 px), dấu đang chạy "…"/chấm có kết quả, nút ×; chuột giữa
    cũng đóng; rê chuột thấy URL. Không có tab thì không vẽ thanh.
  - Ô "Tìm theo URL…" đầu cột trái (có nút × xoá). Có chữ thì cây được thay bằng danh sách phẳng:
    tên request + URL bên dưới; menu chuột phải giống trong cây.
  - Tách `short_method` dùng chung cho cây và tab.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Kết quả (cả lỗi) còn khi đổi request rồi quay lại; bấm lại request đang mở không xoá | PASS | `state::tests::result_survives_switching_tabs_and_back`, `ui::tests::tab_bar_switches_keeps_result_and_closes` |
| 2 | Thanh tab hiện request đã mở, bấm chuyển, × đóng | PASS | `ui::tests::tab_bar_switches_keeps_result_and_closes` |
| 3 | Đóng tab bỏ kết quả, huỷ job, chọn tab bên cạnh / về nháp | PASS | `state::tests::closing_tab_frees_result_cancels_job_and_selects_neighbour`, `state::tests::closing_selected_tab_picks_right_then_left` |
| 4 | Giới hạn số tab, tab đang chạy không bị đóng tự động; xoá request đóng tab | PASS | `state::tests::tabs_are_capped_and_oldest_idle_tab_is_dropped`, `state::tests::deleting_request_closes_its_tab` |
| 5 | Tìm theo URL không phân biệt hoa thường; ô tìm thay cây, bấm để mở | PASS | `state::tests::find_requests_matches_url_case_insensitively`, `ui::tests::request_filter_lists_matching_urls_and_opens_on_click` |
| 6 | Verify PASS, RAM trong ngân sách | PASS | bảng dưới |

## Số đo

Heap (`scripts/bench-heap.ps1`):

| Tình huống | Heap trước (022) | Heap sau | Đỉnh trước | Đỉnh sau |
|---|---|---|---|---|
| idle | 3.84 MB | 3.84 MB | 5.67 MB | 5.68 MB |
| big | 4.32 MB | 4.32 MB | 6.14 MB | 6.13 MB |
| json 2 MB | 7.69 MB | 7.70 MB | 9.58 MB | 9.59 MB |

| Chỉ số | Trước | Sau | Ngân sách |
|---|---|---|---|
| binary rest-tool | 7.06 MB | 7.09 MB | 8 MB |
| binary rt | 2.47 MB | 2.47 MB | 3 MB |

Không tăng ở các tình huống bench. Lưu ý thiết kế: giữ kết quả cho tab nghĩa là RAM tăng theo tổng
kích thước response của các tab đang mở (tối đa 10). Muốn giảm: đóng tab không dùng; hoặc hạ
`MAX_TABS` (state.rs) nếu cần trần thấp hơn. ws/priv của bench-gui dao động mạnh giữa các lần đo
(xem report 019–022), nên dùng heap làm số so sánh.

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Tìm theo URL thô (ví dụ `{{base}}/users`), chưa theo URL đã thay biến; không tìm theo tên request.
- Request nháp (chưa lưu) không có tab.
- Chưa thử bằng tay trên app thật; test giao diện chạy qua egui không cửa sổ.

## Output verify

```text
==> bench
binary rt     : 2.47 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.73 MB (ngân sách 12 MB, 19 mẫu)
5000 request, trung bình 0.076 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     12.60      89.30  109.10      81
big       7.10      73.10  110.20      80
sent     13.40      82.90   70.90      81
json     10.50      97.00   52.60      74


binary rest-tool: 7.09 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.50
clippy    True    4.80
test      True   27.50
bench     True    2.80
bench-gui True  105.50


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

- Chuyển sang request khác rồi quay lại thì mất kết quả.
- Thêm thanh ngang hiện các request đang mở.
- Tìm request theo URL.

## Đã làm

- Kết quả (thành công hoặc lỗi) của mỗi tab đang mở được giữ và hiện lại khi quay về; bấm lại
  request đang mở không còn xoá kết quả.
- Thanh tab trên editor/response: bấm để chuyển, × hoặc chuột giữa để đóng (đóng = bỏ kết quả, huỷ
  request đang chạy). Tối đa 10 tab, mở thêm thì đóng tab cũ nhất không đang chạy.
- Ô "Tìm theo URL…" ở cột trái: lọc request theo URL, không phân biệt hoa thường.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| heap idle | 3.84 MB | 3.84 MB | — |
| heap json 2 MB | 7.69 MB | 7.70 MB | — |
| binary rest-tool | 7.06 MB | 7.09 MB | 8 MB |

## Rủi ro / còn lại

- RAM tăng theo kích thước response của các tab đang mở (trần 10 tab).
- Tìm theo URL thô (chưa thay biến).

## Cách tự thử

    git fetch origin
    git switch claude/20261209-tab-ket-qua-tim-kiem
    cargo run --release -p rest-tool

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
