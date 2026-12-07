# 020 — Request chạy song song khi chuyển request

- Ngày: 2026-12-07
- Kết quả verify: **PASS**
- Nhánh: `claude/20261207-request-song-song` (tách từ dev @ e8c9898)

## Yêu cầu

Đang gửi request A mà chuyển sang B thì không gửi B được, phải chờ A xong. Người dùng chọn cách
"A chạy tiếp, giữ kết quả" và chấp nhận tốn RAM hơn (hỏi qua AskUserQuestion, 2026-12-07).

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **bỏ qua** (3 file, 180 dòng < ngưỡng 200); với các file vừa sửa ở task 019, đọc
  trực tiếp file.
- `callers clear_selection`: 2 (`delete`, `switch_collection`) → hai chỗ phải xử lý job/kết quả giữ.
- `callers receive`: 6 (`App::logic` và 5 test); `callers is_sending`: 2 (`editor` trong ui, 1 test).
- Quyết định: thay `in_flight: Option<u64>` bằng `jobs` theo request; `is_sending` đổi nghĩa thành
  "request đang chọn đang gửi" nên nút Gửi/Huỷ và Esc trong ui không phải sửa. Worker vốn chạy mỗi
  request một task → chỉ cần giữ nhiều `AbortHandle`.

## Đã làm

- `state.rs`:
  - `jobs: Vec<(Option<ItemId>, u64)>`, `parked: Vec<(ItemId, ResponseState)>`, `cancel: Vec<u64>`, `enum Mark`.
  - `send` chỉ chặn khi chính request đang chọn đang gửi; `cancel_send` chỉ huỷ request đang chọn.
  - `receive`: kết quả của request đang chọn thì hiện; của request khác thì giữ (thay bản cũ).
  - `select`: không huỷ nữa; hiện "Đang gửi…" nếu request đó đang chạy, hoặc lấy kết quả đang giữ.
  - `drop_orphans`: xoá request thì huỷ job và bỏ kết quả của nó; đổi collection thì bỏ hết.
- `worker.rs`: `Vec<(u64, AbortHandle)>`, bỏ handle đã xong mỗi lần thêm/huỷ.
- `ui.rs`: cây request có "…" (đang gửi) và chấm màu (có kết quả chưa xem), kèm tooltip; dispatch
  gửi mọi lệnh huỷ.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | B gửi được khi A đang chạy; kết quả A giữ và hiện khi quay lại, một bản; lỗi cũng giữ | PASS | `state::tests::requests_run_in_parallel_and_keep_result_until_viewed` |
| 2 | Huỷ chỉ request đang chọn; kết quả đã huỷ không giữ | PASS | `state::tests::cancel_stops_waiting_and_ignores_late_result` |
| 3 | Xoá request / đổi collection huỷ job, bỏ kết quả giữ | PASS | `state::tests::deleting_or_switching_collection_drops_jobs_and_kept_results` |
| 4 | Worker: huỷ một request không ảnh hưởng request song song | PASS | `worker::tests::cancel_drops_running_request_without_result` |
| 5 | Verify PASS, heap bench không tăng | PASS | bảng dưới |

## Số đo

Heap (`scripts/bench-heap.ps1`), "trước" = dev @ e8c9898 (đo ở task 019 trên cùng máy):

| Tình huống | Heap trước | Heap sau | Đỉnh trước | Đỉnh sau |
|---|---|---|---|---|
| idle | 3.86 MB | 3.86 MB | 5.75 MB | 5.75 MB |
| big | 4.34 MB | 4.34 MB | 6.23 MB | 6.23 MB |
| json 2 MB | 7.71 MB | 7.71 MB | 9.66 MB | 9.66 MB |

**RAM tăng có chủ đích (người dùng đồng ý):** mỗi request có kết quả về lúc đang xem request khác giữ
một response, cỡ bằng response đang hiện (JSON 2 MB ≈ 7.71 − 3.86 ≈ 3.9 MB heap). Không có kết quả chờ
thì không tốn gì thêm (hai `Vec` rỗng). Cách giảm đã áp dụng: chỉ giữ một bản mỗi request, lấy ra (không
chép) khi xem, xoá request hoặc đổi collection thì bỏ. Nếu cần siết thêm: giới hạn số kết quả giữ, hoặc
chỉ giữ status + header khi body lớn.

| Chỉ số | Trước | Sau | Ngân sách |
|---|---|---|---|
| binary rest-tool | 7.05 MB | 7.06 MB | 8 MB |
| binary rt | 2.47 MB | 2.47 MB | 3 MB |

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Kết quả chỉ được giữ khi về lúc đang xem request khác; kết quả đã xem rồi chuyển đi thì mất như trước.
- 2026-12-07: người dùng đã thử bằng tay trên app thật (bản release của nhánh + mock server `/slow`): ổn.

## Output verify

```text
==> bench
binary rt     : 2.47 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.73 MB (ngân sách 12 MB, 28 mẫu)
5000 request, trung bình 0.084 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     10.70      84.80   51.00      84
big      11.40      87.80   52.80      83
sent      7.70      97.50  109.70      79
json     11.70      50.50  115.10      83


binary rest-tool: 7.06 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    2.40
test      True   23.70
bench     True    1.00
bench-gui True  102.70


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Đang gửi request A mà chuyển sang B thì không gửi B được, phải chờ A xong.

## Đã làm

- Các request khác nhau chạy song song: chuyển sang B gửi được ngay, A chạy tiếp.
- Kết quả A về lúc đang ở B được giữ, quay lại A thì thấy (một bản, lấy ra khi xem).
- Cây request: "…" cạnh request đang gửi, chấm màu cạnh request có kết quả chưa xem.
- Nút Huỷ / Esc chỉ huỷ request đang chọn.
- Xoá request hoặc đổi collection thì huỷ job và bỏ kết quả giữ.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [x] Đã thử trên app thật

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| heap, response JSON 2 MB | 7.71 MB | 7.71 MB | — |
| binary rest-tool | 7.05 MB | 7.06 MB | 8 MB |

Tăng có chủ đích (đã hỏi người dùng): mỗi kết quả chờ xem giữ một response (JSON 2 MB ≈ 3.9 MB).

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
