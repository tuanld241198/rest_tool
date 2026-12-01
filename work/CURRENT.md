# Đang làm

- Task: (không có)
- Nhánh: (chưa có — tạo bằng /bat-dau)
- Trạng thái: idle
- Cập nhật: 2026-12-01 11:30

## Mục tiêu

## Kế hoạch

## Bước tiếp theo

Chờ người dùng tạo PR cho nhánh claude/20261201-hop-thoai-chon-file:
https://github.com/tuanld241198/rest_tool/compare/dev...claude/20261201-hop-thoai-chon-file?expand=1

## Phân tích CodeGraph

(không có task đang làm)

## Quyết định đã chốt

- Mỗi yêu cầu: pull dev → nhánh claude/<ngày>-<tên> → hiện tên nhánh → CodeGraph → làm → needs-verify
  quyết định test → push nhánh, gửi link. Claude không tạo PR, không merge.
- Request: auth/body_kind/form nằm trong RequestSpec (serde default); mọi logic gửi đi qua core::prepare.
- Header người dùng tự đặt luôn thắng header tự động.
- Hộp thoại chọn file: crates/app/src/file_dialog.rs, luồng riêng, một hộp thoại một lúc.

## Verify gần nhất

claude/20261201-hop-thoai-chon-file: full PASS 116 test.

## Chờ người dùng

Tạo PR nhánh hop-thoai-chon-file; dọn các nhánh claude/* đã merge và nhánh main cũ (chưa trả lời).
