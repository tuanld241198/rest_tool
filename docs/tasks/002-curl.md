# 002 — Chuyển request ↔ lệnh curl

## Mục tiêu

`core` có hai hàm thuần: `to_curl(&RequestSpec) -> String` và
`parse_curl(&str) -> Result<ParsedCurl, CurlError>`. CLI có `rt to-curl` và `rt from-curl`.
UI (task 004) sẽ dùng lại hai hàm này cho "Copy as cURL" và "dán curl".

## Tiêu chí chấp nhận

| # | Tiêu chí |
|---|----------|
| 1 | `to_curl` xuất một dòng kiểu bash, quote bằng nháy đơn, escape đúng nháy đơn trong giá trị |
| 2 | Chạy **curl thật** với lệnh do `to_curl` xuất ra thì server nhận đúng method, header, body (kể cả ký tự đặc biệt, Unicode, xuống dòng) |
| 3 | `parse_curl(to_curl(spec)) == spec` với các spec có Content-Type khi có body |
| 4 | Hiểu quoting bash: nháy đơn, nháy kép có escape, `$'...'`, `\` xuống dòng |
| 5 | Hiểu định dạng "Copy as cURL (cmd)" của Chrome trên Windows (`^"`, `^` xuống dòng) |
| 6 | Hiểu các cờ: `-X`, `-H`, `-d/--data/--data-raw/--data-binary/--data-ascii`, `--data-urlencode`, `--json`, `-G`, `-I`, `-u`, `-A`, `-e`, `-b`, `--url`, `-m`, cờ gộp kiểu `-sSL`, dạng dính `-XPOST` |
| 7 | Hành vi giống curl: có `-d` mà không có `-X` → POST và thêm `Content-Type: application/x-www-form-urlencoded` nếu chưa có; nhiều `-d` nối bằng `&`; URL thiếu scheme → `http://` |
| 8 | Cờ không hỗ trợ (`-F`, `-k`, `-x`, `-o`, `@file`...) không làm hỏng việc parse mà trả về danh sách cảnh báo |
| 9 | Đầu vào không phải curl hoặc không có URL → lỗi rõ ràng |
| 10 | `rt to-curl` (đọc RequestSpec JSON) và `rt from-curl` (đọc lệnh curl, in RequestSpec + cảnh báo) hoạt động, có test |
| 11 | Không thêm dependency mới cho `core`; ngân sách binary/RAM vẫn đạt |

## Ngoài phạm vi

Xuất curl kiểu cmd/PowerShell, multipart (`-F`), đọc file `@file`, cookie jar, proxy, TLS options.
