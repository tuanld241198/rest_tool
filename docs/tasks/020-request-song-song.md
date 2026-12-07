# 020 — Request chạy song song khi chuyển request

Người dùng (2026-12-07): đang gửi request A mà chuyển sang B thì không gửi B được, phải chờ A xong —
chưa hợp lý. Người dùng chọn: **A chạy tiếp, giữ kết quả** (chấp nhận tốn RAM hơn).

## Thiết kế

- `AppState.jobs: Vec<(Option<ItemId>, u64)>` thay `in_flight`: mỗi request tối đa một job, các request
  khác nhau chạy song song (worker vốn đã chạy mỗi request một task).
- Kết quả về khi đang xem request khác được giữ trong `parked` (một bản mỗi request). Quay lại request đó
  thì kết quả được **lấy ra** (không chép) thành response hiện tại.
- Quay lại request còn đang chạy: hiện "Đang gửi…", nút Huỷ chỉ huỷ request đang chọn.
- Cây request: "…" cạnh request đang gửi, chấm màu cạnh request có kết quả chưa xem (vẽ tĩnh, không
  làm app vẽ lại liên tục).
- Xoá request: huỷ job và bỏ kết quả của nó. Đổi file collection: huỷ hết, bỏ hết (id có thể trùng).
- Worker giữ `AbortHandle` cho mọi request HTTP đang chạy, bỏ handle của request đã xong.

## Tiêu chí chấp nhận

1. A đang gửi thì B gửi được; kết quả A về lúc ở B được giữ, hiện khi quay lại A, chỉ một bản; lỗi
   cũng được giữ; quay lại request đang chạy thì hiện chờ —
   `state::tests::requests_run_in_parallel_and_keep_result_until_viewed`.
2. Huỷ chỉ đụng request đang chọn; kết quả đã huỷ không được giữ —
   `state::tests::cancel_stops_waiting_and_ignores_late_result`.
3. Xoá request / đổi collection huỷ job và bỏ kết quả giữ —
   `state::tests::deleting_or_switching_collection_drops_jobs_and_kept_results`.
4. Worker: huỷ một request không ảnh hưởng request song song —
   `worker::tests::cancel_drops_running_request_without_result`.
5. Verify PASS; heap các kịch bản bench không tăng.
