# 001 — HTTP request cơ bản

- Ngày: 2026-11-30
- Kết quả verify: **PASS**
- Commit: commit đầu tiên của repo ("Dựng khung dự án và task 001")

## Đã làm

- Dựng Cargo workspace gồm `core`, `cli` (`rt`), `testkit`. Bản release bật LTO, strip và panic=abort.
- `core`: `HttpClient::execute(&RequestSpec) -> ResponseData`, có lỗi phân loại rõ
  (`InvalidMethod`, `InvalidHeader`, `Timeout`, `Connect`, `Http`).
- `cli`: `rt send URL [-X] [-H]... [-d] [--timeout] [--repeat N]`, output JSON. Chạy tokio `current_thread`.
- `testkit`: mock HTTP server axum trên cổng ngẫu nhiên, và binary `mock-server` cho benchmark.
- Script: `verify.ps1` (fmt → clippy → test → bench), `bench-mem.ps1`, hook `stop-verify.ps1`; CI GitHub Actions.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1–8 | Hành vi HTTP của core | Đạt | 8 test trong `crates/core/tests/http.rs` |
| 9–10 | CLI `rt send`, `--repeat` | Đạt | 4 test trong `crates/cli/tests/cli.rs` |
| 11 | Ngân sách binary/RAM | Đạt | `scripts/bench-mem.ps1` |

Thêm 4 unit test cho phân tích header và giá trị mặc định của `RequestSpec`. Tổng cộng 16 test, tất cả pass.

## Số đo (từ `target/bench/latest.json`, Windows 11, máy local)

| Chỉ số | Giá trị | Ngân sách |
|--------|---------|-----------|
| Kích thước `rt.exe` | 1.68 MB | 10 MB |
| RAM đỉnh khi gửi 5000 request | 7.42 MB | 30 MB |
| Thời gian trung bình / request (localhost) | 0.085 ms | — |

RAM đỉnh lấy bằng cách lấy mẫu `PeakWorkingSet` mỗi ~5 ms (29 mẫu), nên là giá trị xấp xỉ.

## Dependency mới (và lý do)

| Crate | Dùng ở | Lý do |
|-------|--------|-------|
| reqwest 0.13 (native-tls, http2, charset) | core | HTTP client chuẩn; xem ADR 0001 về TLS |
| serde, thiserror | core | Model JSON, kiểu lỗi |
| clap 4, anyhow, tokio (rt) | cli | Parse tham số, xử lý lỗi, runtime đơn luồng |
| axum 0.8, tokio | testkit | Mock server, chỉ dùng cho test/bench |

## Rủi ro / việc còn lại

- `.claude/settings.json` (quyền cargo + hook Stop) **chưa được bật**: Claude không được phép
  tự ghi file này. Nội dung đề xuất nằm ở `docs/claude-settings.proposed.json`, chờ người dùng duyệt.
- CI chưa chạy lần nào vì repo chưa có remote GitHub.
- Test `connection_refused_is_reported` mất ~2 s trên Windows (hệ điều hành thử lại kết nối bị từ chối).
- Body response đang đọc hết vào RAM. Với file lớn sẽ cần streaming (task sau).

## Output verify

```text
==> bench
binary rt     : 1.68 MB (ngân sách 10 MB)
RAM đỉnh rt   : 7.42 MB (ngân sách 30 MB, 29 mẫu)
5000 request, trung bình 0.085 ms/request
Trong ngân sách.

step     ok seconds
----     -- -------
fmt    True    0.20
clippy True    0.40
test   True    2.70
bench  True   21.90

VERIFY: PASS
```
