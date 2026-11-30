# Đang làm

- Task: 003-collections (docs/tasks/003-collections.md), sau đó 004-gui
- Trạng thái: in_progress
- Cập nhật: 2026-11-30 11:50
- Gốc: main @ fccdd5b

## Mục tiêu

core: cây thư mục + request lưu trong 1 file JSON, thao tác theo id, ghi an toàn. CLI `rt col ...`.
Người dùng sẽ test sau khi xong task 004 (GUI); làm liền 003 rồi 004.

## Kế hoạch

- [x] 0. Ghi quy tắc RAM-first vào CLAUDE.md
- [x] 1. Chốt tiêu chí 003 + CodeGraph — sync chạy (1360 dòng đổi); cli `run` là 1 match lớn → lệnh col để module riêng cli/src/col.rs
- [x] 2. core/src/collection.rs + tests/collection.rs — 11 test pass; 1000 request = 384 KB, lưu+đọc 65 ms
- [x] 3. CLI rt col new/ls/mkdir/add/rm/mv/rename/run/show (cli/src/col.rs) + 2 test e2e — 10/10 cli pass
- [>] 4. verify, report 003, commit
- [ ] 5. Task 004 (GUI) — kế hoạch riêng khi bắt đầu

## Bước tiếp theo

Chạy verify.ps1 đầy đủ; viết reports/003-collections.md; ROADMAP 003=Xong; JOURNAL; commit "Task 003".

## Quyết định đã chốt

- Collection 1 file JSON (ADR 0003), có `version` = 1.
- Item = enum Folder{id,name,items} | Request{id,name, ...RequestSpec flatten}; serde tag "type".
- Id u64 duy nhất trong collection, lưu trong file; id mới = max+1. Id trùng khi load → lỗi.
- Tên trùng được phép; tìm theo đường dẫn "A/B/C" lấy cái đầu tiên. Tên chứa '/' không tìm được qua CLI.
- Ghi an toàn: file tạm cùng thư mục → flush → rename.
- core cần thêm serde_json (lần đầu ở [dependencies]) để đọc/ghi file.
- RAM là ưu tiên số 1 (CLAUDE.md).

## File đã đụng

CLAUDE.md

## Verify gần nhất

fccdd5b: full PASS.

## Chờ người dùng
