# rest_tool — luật làm việc cho Claude

Ứng dụng gửi request nhẹ (giống curl/Postman) viết bằng Rust: HTTP, WebSocket, Socket.IO.
Ưu tiên số 1: **ít RAM, binary nhỏ**. Ưu tiên số 2: kiểm chứng được mọi thứ bằng lệnh.

## Cấu trúc

- `crates/core` — toàn bộ logic (HTTP, WS, Socket.IO, model). Không phụ thuộc giao diện.
- `crates/cli` — binary `rt`, output luôn là JSON (kể cả lỗi: `{"error": "..."}`, exit 1).
- `crates/testkit` — mock server cục bộ cho test và benchmark. Không có gì khác.
- `crates/app` — GUI, **chưa làm**. Chỉ bắt đầu khi có ADR chọn framework.
- `docs/tasks/` — mỗi task một file, có tiêu chí chấp nhận. `docs/adr/` — quyết định kỹ thuật.
- `reports/` — báo cáo sau mỗi task. `scripts/` — verify, bench, hook.

## Trước khi phát triển tính năng: tra CodeGraph

Bắt buộc trước khi viết code cho một task hay tính năng mới (không cần với sửa lỗi chính tả, tài liệu):

1. Cập nhật index: `codegraph sync` (xem skill `/codegraph-update`).
2. Tra vùng code liên quan bằng tool MCP `codegraph_explore`, hoặc `codegraph explore "<câu hỏi>"`
   nếu MCP chưa có trong phiên.
3. Với mỗi symbol định sửa (hàm, struct, trait), chạy `codegraph impact <symbol>` hoặc
   `codegraph callers <symbol>` để biết những chỗ bị ảnh hưởng, và `codegraph affected <file>`
   để biết test nào cần chạy lại.
4. Ghi kết quả vào mục "Phân tích CodeGraph" của report: đã hỏi gì, symbol nào bị ảnh hưởng,
   quyết định thiết kế rút ra từ đó.

Nếu không chạy được CodeGraph thì ghi rõ trong report và tiếp tục bằng cách đọc code trực tiếp.

## Định nghĩa "xong"

Một task chỉ được báo là xong khi **tất cả** điều sau đúng:

1. `pwsh -NoProfile -File scripts/verify.ps1` in `VERIFY: PASS` (fmt, clippy `-D warnings`, test, bench).
2. Mỗi tiêu chí chấp nhận trong `docs/tasks/NNN-*.md` có ít nhất một test chứng minh.
3. Đã viết `reports/NNN-*.md` theo `reports/TEMPLATE.md`, dán **output thật** của verify.
4. Đã commit (một task = một hoặc vài commit có nghĩa).

Nếu verify FAIL mà không sửa được: dừng lại, ghi rõ trong report là **FAIL**, kèm output và
nguyên nhân phỏng đoán. Không bao giờ báo "xong" khi verify chưa pass.

## Quy tắc code

- Test không được gọi ra internet. Mọi server dùng trong test phải nằm trong `testkit`.
- Viết test trước hoặc cùng lúc với code. Test tích hợp đặt trong `crates/<crate>/tests/`.
- Không thêm dependency mới khi chưa ghi lý do trong report (ảnh hưởng RAM/binary).
  Ưu tiên `default-features = false`. TLS dùng `native-tls` (xem `docs/adr/0001-tls.md`).
- CLI chạy tokio `current_thread` để tiết kiệm RAM. Không đổi nếu không có số liệu bench.
- Không nới `scripts/budgets.json`, không tắt lint, không thêm `#[ignore]` hay bỏ test
  để cho verify pass. Muốn đổi ngân sách phải hỏi người dùng.
- Không sửa `scripts/hooks/`, `scripts/verify.ps1`, `.claude/settings.json`, `.github/`
  trừ khi task yêu cầu rõ.

## Lệnh hay dùng

```powershell
pwsh -NoProfile -File scripts/verify.ps1          # đầy đủ, dùng trước khi báo xong
pwsh -NoProfile -File scripts/verify.ps1 -Quick   # bỏ bench, dùng khi đang code
cargo run -p rt -- send http://127.0.0.1:PORT/hello
```

Hook Stop (`scripts/hooks/stop-verify.ps1`) tự chạy `verify -Quick` khi code Rust thay đổi
và chặn kết thúc lượt nếu fail.
