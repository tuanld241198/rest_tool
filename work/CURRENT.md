# Đang làm

- Task: (không có)
- Nhánh: (chưa có — tạo bằng /bat-dau)
- Trạng thái: idle
- Cập nhật: 2026-12-01 03:00

## Mục tiêu

## Kế hoạch

## Bước tiếp theo

Chờ người dùng tạo PR cho nhánh claude/20261201-hien-nhanh-bo-test:
https://github.com/tuanld241198/rest_tool/compare/dev...claude/20261201-hien-nhanh-bo-test?expand=1
Yêu cầu mới: /bat-dau (pull dev → nhánh mới → HIỆN TÊN NHÁNH → CodeGraph), xong /ket-thuc
(needs-verify.ps1 quyết định có chạy test; push nhánh; KHÔNG tạo PR).

## Phân tích CodeGraph

(không có task đang làm)

## Quyết định đã chốt

- Mỗi yêu cầu: pull dev, nhánh claude/<ngày>-<tên> từ dev, hiện tên nhánh, CodeGraph trước khi sửa
  code Rust, xong push nhánh và gửi link; người dùng tự tạo PR. Claude không tạo PR, không merge.
- Chỉ đổi tài liệu/nhật ký/report/skill → không chạy test (scripts/needs-verify.ps1 quyết định), trừ
  khi người dùng yêu cầu.
- Trước khi commit: xem git status, chỉ add file của task; gỡ xung đột xong phải đếm dấu = 0.

## Verify gần nhất

claude/20261201-hien-nhanh-bo-test: full PASS 91 test.

## Chờ người dùng

Tạo PR cho nhánh hien-nhanh-bo-test; quyết định dọn các nhánh claude/* đã merge và nhánh main cũ.
