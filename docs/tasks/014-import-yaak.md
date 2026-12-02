# 014 — Import file export của Yaak

Người dùng yêu cầu (2026-12-02): import được file export của Yaak (`yaak.<workspace>.json`,
`yaakSchema` 4) vào collection.

## Phạm vi

- Chỉ **nhập** (Yaak không có trong danh sách định dạng xuất).
- Workspace → collection (nhiều workspace: mỗi workspace một thư mục). Folder lồng nhau theo
  `folderId`, thứ tự theo `sortPriority`.
- `httpRequests`: method, url + `urlParameters` (`:id` thay trong path, còn lại thành query), header,
  body (json/xml/text/urlencoded/multipart/graphql), bearer (kể cả prefix khác `Bearer`), timeout.
- Header và auth của workspace/folder được kế thừa xuống request như Yaak (`authenticationType` null =
  kế thừa).
- Biến `${[ tên ]}` → `{{tên}}`. Template phức tạp (hàm, `secure(...)`) giữ nguyên và cảnh báo.
- Môi trường: base → một môi trường (đang dùng); mỗi môi trường con → một môi trường đã gộp biến base.
- Không có tương đương (bỏ và cảnh báo): websocket/grpc request, auth kiểu khác, body binary, header/
  biến/param đang tắt, môi trường của folder.

## Tiêu chí chấp nhận

1. Nhập file Yaak đúng cây thư mục, thứ tự, method, url (path param + query), header (kế thừa), body
   các kiểu, bearer (kế thừa, prefix), timeout, môi trường (base + con gộp biến).
2. `${[ x ]}` đổi thành `{{x}}`; template phức tạp giữ nguyên và có cảnh báo.
3. Thứ không hỗ trợ có cảnh báo; file không phải Yaak (thiếu `resources`) báo lỗi rõ ràng.
4. Tự nhận diện định dạng Yaak khi import (`yaakSchema`).
5. CLI: `rt col import <file> <src> --format yaak` (và tự nhận diện); `export --format yaak` bị từ chối.
6. GUI: hộp Import có lựa chọn Yaak.
7. Không thêm crate mới; binary và RAM trong ngân sách.
