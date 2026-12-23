---
name: bat-dau
description: Bắt đầu một yêu cầu mới của rest_tool theo quy trình bắt buộc - pull dev mới nhất về rồi tạo nhánh riêng từ dev trước khi sửa bất kỳ file nào. Dùng ngay khi người dùng đưa yêu cầu mới cần sửa code/tài liệu/cấu hình (thêm tính năng, sửa lỗi, đổi giao diện...), hoặc khi người dùng gõ /bat-dau.
---

# Bắt đầu yêu cầu: tạo nhánh riêng

Làm các bước này TRƯỚC khi sửa file đầu tiên của yêu cầu.

1. Kiểm tra trạng thái:
   ```powershell
   git status --short
   git branch --show-current
   ```
   - Có thay đổi chưa commit: KHÔNG mang sang nhánh mới. Nếu là phần việc dở của yêu cầu trước
     (xem `work/CURRENT.md`), hỏi người dùng nên làm gì. Nếu là file lạ của người dùng, để nguyên và
     không add vào commit.
   - Nếu yêu cầu là góp ý/sửa tiếp cho một PR đang mở: KHÔNG tạo nhánh mới, `git switch` về nhánh của
     PR đó rồi làm tiếp.
2. **Bắt buộc pull dev về trước** (người dùng yêu cầu), rồi mới tách nhánh từ dev:
   ```powershell
   git fetch origin
   git switch dev
   git pull --ff-only origin dev
   git rev-parse dev origin/dev      # hai mã phải giống nhau
   git switch -c claude/<yyyymmdd>-<ten-ngan> dev
   ```
   - Hook cho phép đúng một việc trên dev: tiến lên bằng `origin/dev` (pull fast-forward). Mọi thay
     đổi khác vào dev vẫn bị chặn.
   - `git pull --ff-only` thất bại (dev local có commit chưa push của người dùng, bị lệch khỏi
     origin/dev): **dừng lại, báo người dùng**, không tự reset/merge dev.
   - `git switch dev` thất bại vì còn thay đổi chưa commit: xử lý theo bước 1 trước.
   - `<ten-ngan>`: chữ thường không dấu, nối bằng `-`, mô tả yêu cầu (ví dụ `claude/20261201-tim-kiem-body`).
3. **Bắt buộc tra CodeGraph trước khi sửa code** (bỏ qua chỉ khi yêu cầu không đụng file `.rs`,
   ví dụ chỉ sửa tài liệu/script — ghi rõ "không đụng code Rust" vào `work/CURRENT.md`):
   ```powershell
   pwsh -NoProfile -File scripts/codegraph-sync.ps1
   codegraph explore "<vùng code / tính năng sắp sửa>"
   codegraph impact <symbol sắp sửa>        # mỗi hàm/struct/trait định sửa
   codegraph affected <file sắp sửa>         # test nào cần chạy lại
   ```
   `codegraph` không có trong PATH thì dùng `& "$env:LOCALAPPDATA\codegraph\current\bin\codegraph.cmd"`.
   Ghi vào `work/CURRENT.md` mục "Phân tích CodeGraph": sync hay bỏ qua (số file/dòng), lệnh đã chạy,
   symbol bị ảnh hưởng (số chỗ phụ thuộc), test bị ảnh hưởng, **quyết định thiết kế rút ra**.
   "Thay đổi nhỏ" KHÔNG phải lý do để bỏ bước này.
   - Không thêm `-Force`, không tự chạy `codegraph sync`/`index`: script chỉ sync khi code khác lần sync
     trước vượt ngưỡng trong `scripts/codegraph.json`, dưới ngưỡng thì dùng index hiện có.
   - Dùng CLI, không dùng MCP server của CodeGraph (để nó không chạy nền). `codegraph callers <symbol>`
     cũng cho biết chỗ bị ảnh hưởng.
   - Index có thể cũ hơn code một chút: file vừa sửa trong lượt này thì đọc trực tiếp.
   - Không chạy được CodeGraph: ghi rõ trong report và tiếp tục bằng cách đọc code trực tiếp.
4. Ghi vào `work/CURRENT.md` theo `work/TEMPLATE.md`: task, mục tiêu, kế hoạch, và dòng
   `- Nhánh: claude/...`, `Trạng thái: in_progress`. Trong lúc làm:
   - **Trước mỗi bước**: đánh dấu `[>]`, ghi "Bước tiếp theo" là việc sắp làm (bị ngắt giữa chừng thì
     phiên sau biết đang làm gì).
   - **Sau mỗi bước**: đánh dấu `[x]` kèm kết quả ngắn; cập nhật "Bước tiếp theo", "File đã đụng",
     "Verify gần nhất"; thêm một dòng vào `work/JOURNAL.md`.
   - Ghi điều đã quyết vào "Quyết định đã chốt" để phiên sau không phải suy nghĩ lại.
   - Viết ngắn, dùng `file:dòng`: CURRENT.md là trạng thái, không phải tài liệu.
5. **Hiện tên nhánh cho người dùng** (người dùng yêu cầu 2026-12-01), ngay trong tin nhắn đầu tiên
   sau khi tạo nhánh, dạng `**Nhánh: \`claude/...\`**` (tách từ dev @ <commit>), kèm một câu
   CodeGraph cho thấy gì quan trọng (hoặc "không đụng code Rust").

Từ đây làm việc thoải mái trên nhánh này (commit, push nhánh). Xong việc thì dùng skill `/ket-thuc`.
