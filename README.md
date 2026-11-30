# rest_tool

Công cụ gửi request nhẹ (giống Postman/curl) viết bằng Rust, ưu tiên tốn ít RAM.

## Chạy giao diện

```powershell
cargo run --release -p rest-tool
```

Hoặc mở một collection cụ thể:

```powershell
cargo run --release -p rest-tool -- D:\duong\dan\api.json
```

Bản đã build nằm ở `target\release\rest-tool.exe`.

- Cây bên trái: chuột phải vào thư mục/request để tạo, đổi tên, xoá, di chuyển.
- Dán lệnh curl vào ô URL là tự điền request; hoặc bấm **Import cURL**.
- **Copy as cURL** chép lệnh curl (kiểu bash) của request đang mở.
- `Ctrl+Enter` gửi, `Ctrl+S` lưu. Đóng app thì tự lưu.
- Collection mặc định: `%APPDATA%\rest-tool\collection.json`; app nhớ collection mở gần nhất.

## Dòng lệnh (`rt`)

```powershell
cargo run --release -p rt -- send https://httpbin.org/get
cargo run --release -p rt -- from-curl "curl -X POST https://x -d a=1"
cargo run --release -p rt -- col ls api.json
```

Mọi lệnh in JSON. Xem `rt --help`, `rt col --help`.

## Phát triển

Xem `CLAUDE.md` (quy tắc, định nghĩa "xong"), `docs/ROADMAP.md`, `reports/`.

Claude làm mỗi yêu cầu trên một nhánh `claude/...` riêng và mở pull request vào `dev` để bạn review.
Sau khi clone, bật git hook (chặn Claude commit/push vào `dev`/`main`/`master`; không ảnh hưởng bạn):

```powershell
git config core.hooksPath scripts/git-hooks
```
Kiểm tra toàn bộ: `pwsh -NoProfile -File scripts/verify.ps1`.
