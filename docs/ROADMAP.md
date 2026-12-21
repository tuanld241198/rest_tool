# Lộ trình

| # | Task | Trạng thái |
|---|------|-----------|
| 001 | [HTTP request cơ bản + CLI `rt send`](tasks/001-http-request.md) | Xong — [report](../reports/001-http-request.md) |
| 002 | [Chuyển request ↔ lệnh curl](tasks/002-curl.md) | Xong — [report](../reports/002-curl.md) |
| 003 | [Gom request theo thư mục (collection, 1 file JSON)](tasks/003-collections.md) | Xong — [report](../reports/003-collections.md) |
| 004 | [Giao diện egui](tasks/004-gui.md) | Xong — [report](../reports/004-gui.md) |
| 005 | Tab Auth (Bearer/JWT), chọn kiểu body (text/json/xml/form/multipart), Content-Type tự động | Xong trên nhánh — [report](../reports/005-auth-body-type.md) |
| 005c | Hộp thoại chọn file (dòng file multipart, mở collection) | Xong trên nhánh — [report](../reports/005c-hop-thoai-chon-file.md) |
| 005b | WebSocket: kết nối, gửi/nhận text & binary, đóng kết nối | Lớp WS trong core xong ở task 015; chưa có giao diện WS thuần |
| 006 | Socket.IO v4: handshake, emit/on event, namespace, ack | Làm ở task 015 (GUI) |
| 007 | [Biến môi trường (`{{base_url}}`) cho collection](tasks/007-environments.md) | Xong trên nhánh — [report](../reports/007-environments.md) |
| 008 | [Cài đặt: proxy Tắt / Tuỳ chỉnh / Tự phát hiện](tasks/008-settings-proxy.md) | Xong trên nhánh — [report](../reports/008-settings-proxy.md) |
| 009 | [Quy trình release: nhánh `release_<version>` từ master, bản cài Inno Setup](tasks/009-release.md) | Xong trên nhánh — [report](../reports/009-release.md) |
| 010 | [Đo và giảm RAM GUI (trả working set khi rảnh)](tasks/010-giam-ram-gui.md) | Xong trên nhánh — [report](../reports/010-giam-ram-gui.md) |
| 013 | [Export / import collection: JSON, XML, Postman](tasks/013-export-import.md) | Xong trên nhánh — [report](../reports/013-export-import.md) |
| 014 | [Import file export của Yaak](tasks/014-import-yaak.md) | Xong trên nhánh — [report](../reports/014-import-yaak.md) |
| 015 | [Socket.IO trong GUI: kết nối, emit/ack, log event](tasks/015-socketio.md) | Xong trên nhánh — [report](../reports/015-socketio.md) |
| 016 | [Tab Params: biến query của URL giống Headers](tasks/016-query-params.md) | Xong trên nhánh — [report](../reports/016-query-params.md) |
| 017 | [Tối ưu RAM: hiển thị response lớn (114 → 7 MB heap)](tasks/017-toi-uu-ram-response.md) | Xong trên nhánh — [report](../reports/017-toi-uu-ram-response.md) |
| 018 | [Số dòng và thu gọn khối JSON trong body response](tasks/018-json-so-dong-thu-gon.md) | Xong trên nhánh — [report](../reports/018-json-so-dong-thu-gon.md) |
| 019 | [Huỷ request HTTP đang gửi](tasks/019-huy-request.md) | Xong trên nhánh — [report](../reports/019-huy-request.md) |
| 020 | [Request chạy song song khi chuyển request](tasks/020-request-song-song.md) | Xong trên nhánh — [report](../reports/020-request-song-song.md) |
| 021 | [Gọn thanh công cụ, chuyển Import/Export/cURL/giao diện vào Cài đặt](tasks/021-thanh-cong-cu.md) | Xong trên nhánh — [report](../reports/021-thanh-cong-cu.md) |
| 022 | [Bỏ dải tên app/collection trên thanh trên cùng](tasks/022-bo-ten-thanh-tren.md) | Xong trên nhánh — [report](../reports/022-bo-ten-thanh-tren.md) |
| 023 | [Giữ kết quả khi đổi request, thanh tab, tìm theo URL](tasks/023-tab-ket-qua-tim-kiem.md) | Xong trên nhánh — [report](../reports/023-tab-ket-qua-tim-kiem.md) |
| 024 | [Response body: xuống dòng field dài, giữ bôi đen khi cuộn](tasks/024-response-xuong-dong-boi-den.md) | Xong trên nhánh — [report](../reports/024-response-xuong-dong-boi-den.md) |
| 025 | [Phần xuống dòng giữa chuỗi JSON mất màu](tasks/025-mau-chuoi-xuong-dong.md) | Xong trên nhánh — [report](../reports/025-mau-chuoi-xuong-dong.md) |
| 026 | [Comment dòng body JSON (Ctrl+/), nút + trên thanh tab](tasks/026-comment-json-nut-them.md) | Xong trên nhánh — [report](../reports/026-comment-json-nut-them.md) |
| 027 | [Proxy tự quyết định theo host của request](tasks/027-proxy-tu-dong.md) | Xong trên nhánh — [report](../reports/027-proxy-tu-dong.md) |
| 028 | [Gợi ý biến môi trường khi gõ](tasks/028-goi-y-bien.md) | Xong trên nhánh — [report](../reports/028-goi-y-bien.md) |
| 030 | [Hiển thị ảnh trong response](tasks/030-hien-thi-anh.md) | Xong trên nhánh — [report](../reports/030-hien-thi-anh.md) |
| 031 | [Ô body request giãn hết chiều cao](tasks/031-o-body-cao.md) | Xong trên nhánh — [report](../reports/031-o-body-cao.md) |
| 011 | Version lấy lúc release (`RT_VERSION`), không cần PR nâng Cargo.toml | Xong trên nhánh — [report](../reports/011-version-khi-release.md) |

Thứ tự do người dùng chốt ngày 2026-11-30: curl → thư mục → UI, rồi mới WebSocket/Socket.IO.
Quyết định kỹ thuật: [ADR 0002 egui](adr/0002-gui-egui.md), [ADR 0003 collection 1 file](adr/0003-collection-format.md).

Mỗi task cần một file trong `docs/tasks/` có tiêu chí chấp nhận trước khi bắt đầu.
