# 001 — HTTP request cơ bản

## Mục tiêu

Thư viện `core` gửi được một HTTP request bất kỳ, và CLI `rt send` dùng được như một `curl` tối giản
với output JSON.

## Tiêu chí chấp nhận

| # | Tiêu chí | Test chứng minh |
|---|----------|-----------------|
| 1 | GET trả về status, header, body, kích thước, thời gian | `core/tests/http.rs::get_returns_status_and_body` |
| 2 | POST gửi được body và header | `core/tests/http.rs::post_sends_body_and_headers` |
| 3 | Phương thức không phân biệt hoa thường | `core/tests/http.rs::method_is_case_insensitive` |
| 4 | Header tự đặt đến được server, có User-Agent `rest_tool/…` | `core/tests/http.rs::custom_headers_reach_server` |
| 5 | Mã 4xx/5xx là response bình thường, không phải lỗi | `core/tests/http.rs::error_status_is_a_response_not_an_error` |
| 6 | Timeout báo lỗi `Timeout` | `core/tests/http.rs::timeout_is_reported` |
| 7 | Không kết nối được báo lỗi `Connect` | `core/tests/http.rs::connection_refused_is_reported` |
| 8 | Method/header sai dạng bị từ chối trước khi gửi | `core/tests/http.rs::invalid_method_and_header_are_rejected` |
| 9 | `rt send` in JSON, hỗ trợ `-X -H -d --timeout` | `cli/tests/cli.rs` (3 test) |
| 10 | `rt send --repeat N` in thống kê | `cli/tests/cli.rs::repeat_prints_summary` |
| 11 | Binary ≤ 10 MB, RAM đỉnh ≤ 30 MB khi gửi 5000 request | `scripts/bench-mem.ps1` |

## Ngoài phạm vi

HTTPS với chứng chỉ tự ký, upload file/multipart, cookie, redirect tùy chỉnh, proxy.
