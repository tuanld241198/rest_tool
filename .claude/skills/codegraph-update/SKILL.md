---
name: codegraph-update
description: Cập nhật lại index CodeGraph của rest_tool. Dùng khi người dùng nói "cập nhật codegraph", "sync codegraph", "index lại", "làm mới đồ thị code", hoặc khi kết quả CodeGraph có vẻ cũ/sai so với code hiện tại.
---

# Cập nhật index CodeGraph

Lệnh `codegraph` có thể chưa có trong PATH của phiên hiện tại (PATH mới chỉ có sau khi mở lại
terminal/ứng dụng). Nếu `codegraph` không chạy được, dùng đường dẫn đầy đủ:
`& "$env:LOCALAPPDATA\codegraph\current\bin\codegraph.cmd"`.

## Các bước

1. Mặc định chạy cập nhật tăng dần:
   ```powershell
   codegraph sync
   ```
2. Chỉ chạy dựng lại toàn bộ khi người dùng yêu cầu ("index lại từ đầu", "rebuild") hoặc
   `sync` báo lỗi/kết quả rõ ràng sai:
   ```powershell
   codegraph index
   ```
3. Nếu báo đang bị khóa (lock), kiểm tra không còn tiến trình codegraph nào đang index rồi chạy
   `codegraph unlock`, sau đó thử lại bước 1.
4. Chạy `codegraph status` và báo lại cho người dùng ngắn gọn:
   - đã chạy `sync` hay `index`, có lỗi không;
   - số file, node, edge (so với trước nếu biết);
   - ngôn ngữ được index.

Không xoá `.codegraph/` hay chạy `codegraph uninit` nếu người dùng không yêu cầu rõ.
