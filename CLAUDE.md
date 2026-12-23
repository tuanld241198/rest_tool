# rest_tool — luật làm việc cho Claude

Ứng dụng gửi request nhẹ (giống curl/Postman) viết bằng Rust: HTTP, WebSocket, Socket.IO.
Ưu tiên số 1: **ít RAM, binary nhỏ**. Ưu tiên số 2: kiểm chứng được mọi thứ bằng lệnh.
Chi tiết từng bước nằm trong skill; file này chỉ giữ luật cần có ở mọi phiên.

## Ưu tiên số 1: RAM khi chạy càng thấp càng tốt

Áp dụng cho cả CLI lẫn GUI (người dùng yêu cầu 2026-11-30):

- Có nhiều cách làm thì chọn cách ít RAM hơn, kể cả khi code dài hơn hay giao diện kém đẹp hơn.
  Muốn đánh đổi RAM lấy thứ khác phải hỏi người dùng trước.
- Ngân sách trong `scripts/budgets.json` chỉ được **giảm**, trừ khi người dùng đồng ý.
- Mỗi report có bảng RAM trước/sau. RAM tăng hơn 5% phải giải thích và nêu cách giảm.
- Dependency: `default-features = false`, chỉ bật feature cần dùng; không thêm crate nặng khi tự viết
  được vài chục dòng.
- Không giữ nhiều bản sao dữ liệu lớn (body response, collection); không cache khi chưa có số đo.
- GUI: backend `glow`, không bật accesskit, chỉ vẽ lại khi có input/sự kiện, font mặc định, một luồng
  worker cho mạng thay vì runtime đa luồng.

## Quy trình bắt buộc cho MỖI yêu cầu có sửa file trong repo

Mỗi yêu cầu một nhánh riêng → push → người dùng tự tạo PR vào `dev`.

1. **Bắt đầu: skill `/bat-dau`** trước khi sửa file đầu tiên: pull `dev` mới nhất, tạo nhánh
   `claude/<yyyymmdd>-<tên-ngắn>` từ `dev`. Pull thất bại thì dừng và báo người dùng.
2. **Tra CodeGraph trước khi sửa code Rust** (bước 3 của `/bat-dau`), ghi kết quả vào
   `work/CURRENT.md` và report. "Thay đổi nhỏ" không phải lý do bỏ qua.
3. Commit và push thoải mái trên nhánh đó. Có góp ý thì sửa tiếp trên cùng nhánh, push lại.
4. **Kết thúc: skill `/ket-thuc`** khi mọi yêu cầu đã xong: verify nếu cần, report, commit, push, gửi link
   tạo PR. **Luôn hiện tên nhánh** lúc tạo nhánh và ở dòng đầu khi kết thúc.
5. **Không chạy lại test khi logic code không đổi**, trừ khi người dùng yêu cầu:
   `scripts/needs-verify.ps1` quyết định. Chạy **một lần verify đầy đủ ở cuối**, không chạy `-Quick` rồi
   chạy lại bản đủ; test lẻ chỉ khi cần kiểm một điều cụ thể đang sửa.
6. **Claude KHÔNG tạo pull request** (không `gh pr create`, không connector `create_pull_request`), không
   merge, không commit/merge/reset/push vào `dev`, `main`, `master`. Git hook chặn các việc này; ngoại lệ
   duy nhất là fast-forward `dev` lên đúng `origin/dev`.
7. Không sửa, xoá hay vô hiệu hoá `scripts/git-hooks/`, không đổi `core.hooksPath`.

## Quy trình release

Chỉ làm theo skill `/release` (dev → PR → master → `release_<version>` → bản cài). Version đặt bằng
`RT_VERSION` lúc build, không nâng trong `Cargo.toml`. Không commit/sửa code trên nhánh release, không
tạo tag hay GitHub Release khi người dùng chưa yêu cầu.

## Cấu trúc

- `crates/core` — toàn bộ logic (HTTP, WS, Socket.IO, model). Không phụ thuộc giao diện.
- `crates/cli` — binary `rt`, output luôn là JSON (kể cả lỗi: `{"error": "..."}`, exit 1).
- `crates/testkit` — mock server cục bộ cho test và benchmark. Không có gì khác.
- `crates/app` — GUI egui, binary `rest-tool` (`docs/adr/0002-gui-egui.md`).
- `docs/tasks/` — mỗi task một file, có tiêu chí chấp nhận. `docs/adr/` — quyết định kỹ thuật.
- `reports/` — báo cáo sau mỗi task. `scripts/` — verify, bench, hook.

## Nhật ký (để làm tiếp khi phiên bị ngắt)

Áp dụng khi task có sửa file hoặc nhiều hơn vài lệnh. Cách ghi chi tiết: bước 4 của `/bat-dau`.

- `work/CURRENT.md` (≤ 60 dòng): **ghi trước, làm sau**. Trước mỗi bước đánh dấu `[>]` và ghi "Bước tiếp
  theo"; sau mỗi bước đánh dấu `[x]`, cập nhật file đã đụng, verify gần nhất, quyết định đã chốt.
- `work/JOURNAL.md`: mỗi bước xong một dòng, chỉ thêm vào cuối.
- Xong task: chép lại `work/TEMPLATE.md` thành CURRENT.md (`Trạng thái: idle`).
- Hook tự ghi `work/edits.log` khi Write/Edit. Sửa file bằng shell thì phải tự ghi vào CURRENT.md.
- Hook Stop chặn kết thúc lượt (một lần) nếu đã sửa file mà chưa cập nhật CURRENT.md.
- Làm tiếp việc dở: skill `/resume-work`.

## Định nghĩa "xong"

Một task chỉ được báo là xong khi **tất cả** điều sau đúng:

1. `scripts/verify.ps1` in `VERIFY: PASS`, trừ khi `scripts/needs-verify.ps1` in `VERIFY: KHÔNG CẦN` và
   người dùng không yêu cầu test.
2. Mỗi tiêu chí chấp nhận trong `docs/tasks/NNN-*.md` có ít nhất một test chứng minh.
3. Đã viết `reports/NNN-*.md` theo `reports/TEMPLATE.md`, dán **output thật** của verify; có sửa code Rust
   thì có mục "Phân tích CodeGraph" với kết quả thật.
4. Đã commit trên nhánh riêng và push lên GitHub.

Verify FAIL mà không sửa được: dừng lại, ghi rõ **FAIL** trong report kèm output và nguyên nhân phỏng
đoán. Không bao giờ báo "xong" khi verify chưa pass.

## Quy tắc code

- Test không được gọi ra internet. Mọi server dùng trong test phải nằm trong `testkit`.
- Viết test trước hoặc cùng lúc với code. Test tích hợp đặt trong `crates/<crate>/tests/`.
- Dependency mới phải ghi lý do trong report (ảnh hưởng RAM/binary). TLS dùng `native-tls`
  (`docs/adr/0001-tls.md`).
- CLI chạy tokio `current_thread` để tiết kiệm RAM. Không đổi nếu không có số liệu bench.
- Không tắt lint, không thêm `#[ignore]` hay bỏ test để cho verify pass.
- Không sửa `scripts/hooks/`, `scripts/verify.ps1`, `.claude/settings.json`, `.github/`
  trừ khi task yêu cầu rõ.
## Lệnh hay dùng

```powershell
pwsh -NoProfile -File scripts/verify.ps1          # đầy đủ, dùng trước khi báo xong
pwsh -NoProfile -File scripts/verify.ps1 -Quick   # bỏ bench, dùng khi đang code
cargo run -p rt -- send http://127.0.0.1:PORT/hello
```

Hook Stop (`scripts/hooks/stop-verify.ps1`) tự chạy `verify -Quick` khi code Rust khác origin/dev
và khác lần verify PASS gần nhất (so theo nội dung, `git switch` không làm chạy lại), chặn kết thúc
lượt nếu fail. `verify.ps1 -Force` để chạy lại dù code không đổi.
