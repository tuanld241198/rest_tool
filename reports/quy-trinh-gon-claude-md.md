# Quy trình: rút gọn CLAUDE.md

- Ngày: 2026-12-23
- Yêu cầu: "Rút gọn CLAUDE.md" (giữ nguyên mọi luật), để giảm token nạp sẵn mỗi phiên
- Nhánh: `claude/20261223-gon-claude-md` (tách từ `dev` @ `b20fcb6`, đã pull trước)
- Kết quả verify: **không chạy** — `needs-verify.ps1` in `VERIFY: KHÔNG CẦN`

## Phân tích CodeGraph

Không đụng code Rust, nên bỏ qua theo quy tắc.

## Đã làm

`CLAUDE.md`: 12963 → 6809 byte, 178 → 101 dòng. Phần chi tiết chuyển vào skill, chỉ nạp khi gọi skill.

| Mục cũ | Nay ở đâu |
|---|---|
| RAM, cấu trúc, định nghĩa "xong", quy tắc code | Giữ trong CLAUDE.md, bỏ câu lặp |
| Quy trình nhánh/PR | Luật giữ lại; từng bước ở `/bat-dau`, `/ket-thuc` (đã có sẵn) |
| Danh sách file tính là "logic", git hook chặn thế nào | Thêm vào `/ket-thuc` |
| Cách tra CodeGraph (ngưỡng sync, không MCP, khi lỗi) | Thêm vào `/bat-dau` bước 3 |
| Cách ghi CURRENT.md, JOURNAL.md | Luật chính giữ lại; chi tiết thêm vào `/bat-dau` bước 4 |
| Release | Luật chính giữ lại; chi tiết ở `/release` (đã có sẵn) |
| Lệnh hay dùng | Không đổi |

Sửa một chỗ đã cũ: `crates/app` ghi "chưa làm", trong khi GUI egui đã có.

## Kiểm tra

- Đối chiếu bằng cách đọc từng mục của bản cũ với CLAUDE.md mới và các skill; không có test tự động.

## Rủi ro / còn lại

- Chi tiết trong skill chỉ có tác dụng khi skill được gọi, nên CLAUDE.md vẫn bắt buộc gọi
  `/bat-dau` và `/ket-thuc`.
- Nhánh `claude/20261223-them-rtk` cũng sửa CLAUDE.md và nhật ký trong `work/`.

## Gợi ý mô tả PR

Tiêu đề: `Quy trình: rút gọn CLAUDE.md, chuyển chi tiết sang skill`. Phần mô tả có thể chép mục "Đã làm".
Tạo PR: https://github.com/tuanld241198/rest_tool/compare/dev...claude/20261223-gon-claude-md?expand=1