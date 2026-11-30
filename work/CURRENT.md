# Đang làm

- Task: (không có)
- Nhánh: (chưa có — tạo bằng /bat-dau)
- Trạng thái: idle
- Cập nhật: 2026-12-01 02:30

## Mục tiêu

## Kế hoạch

## Bước tiếp theo

Chờ người dùng tạo PR mới cho nhánh claude/20261201-json-dep-mau-key (đã merge dev 475d84f vào, hết
xung đột): https://github.com/tuanld241198/rest_tool/compare/dev...claude/20261201-json-dep-mau-key?expand=1
Yêu cầu mới: /bat-dau (pull dev → nhánh mới → CodeGraph), xong /ket-thuc (push nhánh, KHÔNG tạo PR).

## Phân tích CodeGraph

(không có task đang làm)

## Quyết định đã chốt

- Mỗi yêu cầu: pull dev, nhánh claude/<ngày>-<tên> từ dev, CodeGraph trước khi sửa code Rust, xong
  push nhánh và gửi link; người dùng tự tạo PR. Claude không tạo PR, không merge.
- JSON: tự viết tokenize/pretty (giữ thứ tự key, số); không dùng serde_json::Value để hiển thị.
- Trước khi commit: xem git status, chỉ add file của task; sau khi gỡ xung đột phải đếm dấu
  xung đột = 0 trước khi commit.

## File đã đụng

## Verify gần nhất

claude/20261201-json-dep-mau-key sau khi merge dev: xem work/JOURNAL.md.

## Chờ người dùng

Tạo PR cho nhánh JSON; test app.
