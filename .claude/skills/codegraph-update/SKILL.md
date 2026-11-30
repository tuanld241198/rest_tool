---
name: codegraph-update
description: Cập nhật lại index CodeGraph của rest_tool. Dùng khi người dùng nói "cập nhật codegraph", "sync codegraph", "index lại", "làm mới đồ thị code", hoặc khi kết quả CodeGraph có vẻ cũ/sai so với code hiện tại.
---

# Cập nhật index CodeGraph

CodeGraph trong dự án này **không chạy nền**: không có MCP server, không có file watcher,
không có hook theo prompt. Index chỉ được cập nhật qua `scripts/codegraph-sync.ps1`.

## Khi người dùng yêu cầu cập nhật

Người dùng đã ra lệnh nên luôn sync, bỏ qua ngưỡng:

```powershell
pwsh -NoProfile -File scripts/codegraph-sync.ps1 -Force
```

Chỉ khi người dùng nói "index lại từ đầu" / "rebuild", hoặc kết quả sync rõ ràng sai:

```powershell
pwsh -NoProfile -File scripts/codegraph-sync.ps1 -Rebuild
```

Nếu báo lỗi lock: kiểm tra không còn tiến trình codegraph nào đang chạy, chạy `codegraph unlock`
(hoặc `& "$env:LOCALAPPDATA\codegraph\current\bin\codegraph.cmd" unlock`) rồi thử lại.

## Báo lại cho người dùng

- Đã chạy `sync` hay `index`, và vì sao (dòng "Chạy ... vì: ..." trong output).
- Số file, node, edge (từ phần `codegraph status` ở cuối output).

Không xoá `.codegraph/` hay chạy `codegraph uninit` nếu người dùng không yêu cầu rõ.
Ngưỡng tự động nằm trong `scripts/codegraph.json`; chỉ đổi khi người dùng yêu cầu.
