# 019 — Huỷ request HTTP đang gửi

- Ngày: 2026-12-06
- Kết quả verify: **PASS**
- Nhánh: `claude/20261206-huy-request` (tách từ dev @ 65100f8)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (2 file, 519 dòng > ngưỡng 200).
- `codegraph explore` luồng gửi request GUI → worker: `AppState::send/receive/is_sending`, `App::dispatch`,
  `Worker::spawn/submit`.
- `codegraph impact ResponseState`: 71 symbol (đa số test), match đầy đủ duy nhất ở `response_panel`
  → thêm biến thể `Cancelled` chỉ phải sửa một chỗ vẽ.
- `impact select`: 44 (chủ yếu test); `impact dispatch`: 2; `impact Worker::spawn`: 5 (2 test worker, dispatch).
- `codegraph affected` 3 file app: chỉ liệt kê test crate core/cli (không đụng) → test cần chạy là unit test crate app.
- Quyết định: thao tác huỷ đi qua `AppState` (test được không cần màn hình/mạng); worker chỉ giữ một
  `AbortHandle` cho request HTTP gần nhất vì GUI chỉ gửi một request một lúc.

## Đã làm

- `state.rs`: `ResponseState::Cancelled`; `AppState::cancel_send` (nút Huỷ, Esc) và `abort_send`
  (chưa tới worker thì rút khỏi `outbox`, đã tới thì đặt `cancel = Some(job)` cho App báo worker);
  `select`/`clear_selection` huỷ request đang gửi.
- `worker.rs`: `Msg::Cancel(id)`, `Worker::cancel`; giữ `(id, AbortHandle)` của request HTTP gần nhất,
  `abort()` khi id khớp → future bị huỷ, kết nối đóng, không gửi kết quả.
- `ui.rs`: `dispatch` chuyển lệnh huỷ cho worker; nút Gửi thành **Huỷ** khi đang gửi; nút Huỷ cạnh
  "Đang gửi…"; Esc huỷ (không khi hộp thoại/popup biến mở); màn "Đã huỷ request.".
- Thay đổi hành vi: chuyển sang request khác khi đang gửi giờ là huỷ. Trước đây kết quả của request cũ
  hiện dưới request mới.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Huỷ trước/sau khi tới worker, bỏ kết quả muộn, gửi lại, chọn request khác thì huỷ | PASS | `state::tests::cancel_stops_waiting_and_ignores_late_result` |
| 2 | Worker dừng request đang chạy, không trả kết quả, request sau vẫn chạy | PASS | `worker::tests::cancel_drops_running_request_without_result` |
| 3 | Esc huỷ (trừ khi hộp thoại mở), vẽ "Đã huỷ", Ctrl+Enter gửi lại | PASS | `ui::tests::escape_cancels_sending_request_unless_dialog_is_open` |
| 4 | Heap không tăng, verify PASS | PASS | bảng dưới |

## Số đo

Heap (`scripts/bench-heap.ps1`), "trước" đo trên chính dev @ 65100f8 (stash thay đổi) cùng máy, cùng lúc:

| Tình huống | Heap trước | Heap sau | Đỉnh trước | Đỉnh sau |
|---|---|---|---|---|
| idle | 3.86 MB | 3.86 MB | 5.75 MB | 5.75 MB |
| big | 4.34 MB | 4.34 MB | 6.23 MB | 6.23 MB |
| json 2 MB | 7.71 MB | 7.71 MB | 9.66 MB | 9.66 MB |

Ghi chú: report 018 ghi json 7.04 MB; đo lại dev hôm nay ra 7.71 MB cả trước lẫn sau thay đổi này
(3 lần đo giống nhau) → chênh lệch không đến từ task 019. Nguyên nhân chưa tìm; nếu cần sẽ xem riêng.

bench-gui (working set, nhiễu lớn như các report trước):

| Chỉ số | Trước (018) | Sau (lần verify) | Sau (đo lại) | Ngân sách |
|---|---|---|---|---|
| binary rest-tool | 7.05 MB | 7.05 MB | 7.05 MB | 8 MB |
| binary rt | 2.47 MB | 2.47 MB | — | 3 MB |
| ws idle | 6.2 MB | 12.7 MB | 6.6 MB | — |
| ws json | 11.8 MB | 11.4 MB | 12.0 MB | 40 MB |

ws idle 12.7 MB ở lần verify là nhiễu: idle không tạo luồng mạng (đường code mới không chạy), heap idle
không đổi, đo lại ra 6.6 MB.

## Dependency mới (và lý do)

Không có. `tokio::task::AbortHandle` có sẵn trong tokio đang dùng.

## Rủi ro / việc còn lại

- Huỷ chỉ áp dụng request HTTP trong GUI; Socket.IO dùng nút Ngắt sẵn có; CLI dùng Ctrl+C.
- 2026-12-07: người dùng đã thử bằng tay trên app thật (bản release của nhánh + mock server `/slow`): ổn.

## Output verify

```text
==> bench
binary rt     : 2.47 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.86 MB (ngân sách 12 MB, 34 mẫu)
5000 request, trung bình 0.1 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     12.70      93.50  109.10      76
big      11.30      94.50   52.70      82
sent      7.70      94.10  109.80      80
json     11.40      79.80  114.60      82


binary rest-tool: 7.05 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    5.50
test      True   34.50
bench     True    3.60
bench-gui True  114.70


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Thêm tính năng cancel request.

## Đã làm

- Đang gửi: nút Gửi thành **Huỷ**, có thêm nút Huỷ cạnh "Đang gửi…", phím **Esc** cũng huỷ
  (trừ khi hộp thoại đang mở).
- Huỷ thật trên luồng mạng (abort task, đóng kết nối), không chỉ ẩn kết quả.
- Response hiện "Đã huỷ request."; gửi lại được ngay.
- Chọn request khác khi đang gửi cũng huỷ (trước đây kết quả cũ hiện dưới request mới).

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [x] Đã thử trên app thật

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| heap, response JSON 2 MB | 7.71 MB | 7.71 MB | — |
| binary rest-tool | 7.05 MB | 7.05 MB | 8 MB |

## Cách tự thử

    git fetch origin
    git switch claude/20261206-huy-request
    cargo run --release -p rest-tool
    # gửi tới một URL chậm rồi bấm Huỷ hoặc Esc

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
