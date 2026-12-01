# Quy trình: hiện tên nhánh, bỏ chạy test khi không đổi logic code

- Ngày: 2026-12-01
- Yêu cầu: "show ra tên nhánh bạn đặt cho tính năng và nếu tính năng không ảnh hưởng đến logic code thì
  không cần chạy lại test trừ khi tôi yêu cầu"
- Nhánh: `claude/20261201-hien-nhanh-bo-test` (tách từ `dev` @ `aa7ca6d`, đã pull trước)
- Kết quả verify: **PASS** (chạy vì nhánh thêm một script PowerShell, `needs-verify` báo CẦN)

## Phân tích CodeGraph

Không đụng code Rust (chỉ script PowerShell, skill, tài liệu), nên bỏ qua theo quy tắc.

## Đã làm

- **`scripts/needs-verify.ps1`** (mới): quyết định có cần verify dựa trên các file đã đổi so với `dev`
  (đã commit, chưa commit, file mới chưa track). Nếu **mọi** file đổi thuộc nhóm tài liệu/nhật ký
  (`*.md`, `docs/`, `reports/`, `work/`, `.claude/skills/`, `.github/pull_request_template.md`) thì in
  `VERIFY: KHÔNG CẦN`. Còn lại (code Rust, `Cargo.*`, `scripts/`, CI, `.claude/settings.json`…) thì in
  `VERIFY: CẦN`. Script in danh sách file kèm nhãn, nên người dùng thấy vì sao.
- **`/ket-thuc`**: chạy `needs-verify.ps1` trước. `KHÔNG CẦN` và người dùng không yêu cầu test thì bỏ
  qua verify và báo rõ lý do. Người dùng yêu cầu test thì luôn chạy. Dòng đầu của báo cáo cuối luôn là
  `**Nhánh: \`claude/...\`**`.
- **`/bat-dau`**: sau khi tạo nhánh phải hiện `**Nhánh: \`claude/...\`**` ngay trong tin nhắn đầu tiên.
- **`CLAUDE.md`**: ghi hai luật trên vào quy trình và định nghĩa "xong".

## Kiểm tra

`needs-verify.ps1` trên bản clone tạm, so với một nhánh gốc giả lập `dev`:

| Thay đổi | Mong đợi | Kết quả |
|---|---|---|
| Chỉ `CLAUDE.md`, report, `work/`, skill, `docs/` | KHÔNG CẦN | KHÔNG CẦN |
| Rust + tài liệu | CẦN | CẦN |
| `Cargo.toml` | CẦN | CẦN |
| Git hook | CẦN | CẦN |
| CI workflow | CẦN | CẦN |
| `.claude/settings.json` | CẦN | CẦN |
| Không đổi gì | KHÔNG CẦN | KHÔNG CẦN |
| Chưa commit, chỉ thêm `.md` mới | KHÔNG CẦN | KHÔNG CẦN |
| Chưa commit, thêm `.rs` mới | CẦN | CẦN |

Hai lỗi phát hiện lúc thử, đã sửa:
- Tiếng Việt bị lỗi ("C?N") khi gọi script từ shell khác: script nay tự đặt output UTF-8.
- Lần thử đầu cho kết quả sai ở ca chỉ sửa tài liệu do **bản thử**: file script được chép vào dưới dạng
  chưa track nên bị tính là file logic. Sửa bằng cách commit script vào nhánh gốc giả lập trước khi thử.

`verify.ps1` đầy đủ: PASS, 91 test (rt 1.98 MB / 7.56 MB; GUI 6.18 MB, 109–115 MB).

## Gợi ý mô tả PR

Tiêu đề: `Quy trình: hiện tên nhánh, bỏ chạy test khi chỉ đổi tài liệu`. Phần mô tả có thể chép các mục
"Đã làm" và "Kiểm tra" ở trên.
Tạo PR: https://github.com/tuanld241198/rest_tool/compare/dev...claude/20261201-hien-nhanh-bo-test?expand=1
