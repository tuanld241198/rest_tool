# rest_tool — luật làm việc cho Claude

Ứng dụng gửi request nhẹ (giống curl/Postman) viết bằng Rust: HTTP, WebSocket, Socket.IO.
Ưu tiên số 1: **ít RAM, binary nhỏ**. Ưu tiên số 2: kiểm chứng được mọi thứ bằng lệnh.

## Ưu tiên số 1: RAM khi chạy càng thấp càng tốt

Người dùng yêu cầu rõ (2026-11-30): ứng dụng (cả CLI lẫn GUI) phải tốn **ít RAM nhất có thể**;
càng tiết kiệm càng tốt. Quy tắc:

- Khi có nhiều cách làm, chọn cách ít RAM hơn, kể cả khi code dài hơn hay giao diện kém đẹp hơn.
  Muốn đánh đổi RAM lấy thứ khác phải hỏi người dùng trước.
- Ngân sách trong `scripts/budgets.json` chỉ được **giảm**, không được tăng (trừ khi người dùng đồng ý).
- Mỗi report có bảng RAM trước/sau. RAM tăng hơn 5% phải giải thích và nêu cách giảm.
- Dependency: `default-features = false`, chỉ bật feature cần dùng; không thêm crate nặng khi tự viết
  được vài chục dòng.
- Không giữ nhiều bản sao dữ liệu lớn (body response, collection); không cache khi chưa có số đo
  chứng minh cần.
- GUI: backend `glow`, không bật accesskit, chỉ vẽ lại khi có input/sự kiện (không vẽ liên tục),
  font mặc định, một luồng worker cho mạng thay vì runtime đa luồng.

## Quy trình bắt buộc cho MỖI yêu cầu: nhánh riêng → push → người dùng tự tạo PR vào dev

Người dùng yêu cầu (2026-11-30, cập nhật 2026-12-01). Áp dụng cho mọi yêu cầu có sửa file trong repo:

1. **Bắt đầu** (skill `/bat-dau`): **bắt buộc pull dev mới nhất về trước** (`git fetch origin`,
   `git switch dev`, `git pull --ff-only origin dev`, kiểm tra `dev` == `origin/dev`), rồi tạo nhánh
   `git switch -c claude/<yyyymmdd>-<tên-ngắn> dev`. Mỗi yêu cầu một nhánh. Pull thất bại (dev local
   lệch) thì dừng và báo người dùng. Ghi tên nhánh vào `work/CURRENT.md`.
2. **Bắt buộc tra CodeGraph** trước khi sửa code Rust (bước 3 của `/bat-dau`), ghi kết quả vào
   `work/CURRENT.md` và report. "Thay đổi nhỏ" không phải lý do bỏ qua.
3. **Làm việc thoải mái trên nhánh đó**: commit bao nhiêu lần cũng được, push nhánh lên `origin`.
4. **Kết thúc** (skill `/ket-thuc`): chỉ khi verify đạt (hoặc không cần, xem dưới) và mọi yêu cầu đã
   xong: report (có mục "Phân tích CodeGraph" và "Gợi ý mô tả PR"), commit, push nhánh, gửi người
   dùng link `https://github.com/tuanld241198/rest_tool/compare/dev...<nhánh>?expand=1`.
   **Luôn hiện tên nhánh** cho người dùng: lúc tạo nhánh và ở dòng đầu khi kết thúc
   (`**Nhánh: \`claude/...\`**`).
   **Không chạy lại test khi logic code không đổi**, trừ khi người dùng yêu cầu (siết lại 2026-12-02):
   `scripts/needs-verify.ps1` quyết định. "Logic" chỉ gồm danh sách trong `scripts/logic-hash.ps1`
   (`crates/`, `Cargo.*`, cấu hình rustc/clippy/fmt, `verify.ps1`, `bench-*.ps1`, `budgets.json`);
   đổi tài liệu, skill, `release.ps1`, `installer/`, hook, `.gitignore` → `VERIFY: KHÔNG CẦN`.
   Code giống hệt lần verify PASS trước (so nội dung, không so thời gian) → `verify.ps1` tự bỏ qua.
   Cách chạy test của Claude: **một lần verify đầy đủ ở cuối**, không chạy `-Quick` rồi chạy lại bản đủ;
   test lẻ (`cargo test -p … --test …`) chỉ khi cần kiểm một điều cụ thể đang sửa.
5. **Claude KHÔNG tạo pull request** (không `gh pr create`, không connector `create_pull_request`):
   người dùng tự tạo và review. Claude không merge, không commit/merge/reset/push vào `dev`,
   `main`, `master`. Có góp ý → sửa tiếp trên cùng nhánh, push lại.

## Quy trình release (skill `/release`)

Người dùng yêu cầu (2026-12-01). Luồng: dev → (PR) → master → `release_<version>` → bản cài.

1. Pull master mới nhất, tạo nhánh `release_<version>` **từ master** (không phải dev, không phải
   `claude/...`), rồi build bản cài từ chính nhánh đó. Tất cả do một lệnh làm:
   `pwsh -NoProfile -File scripts/release.ps1 -Version X.Y.Z -Push`
   (Claude không đổi được `master` local nên script dùng `origin/master` sau `git fetch`).
2. Version **không** lấy từ `Cargo.toml` và không cần commit nâng version (người dùng chọn 2026-12-01):
   script đặt biến `RT_VERSION=X.Y.Z` lúc build, `rest_tool_core::VERSION` đọc nó (User-Agent, bản cài).
   `X.Y.Z` phải lớn hơn mọi nhánh `release_*` đã có. Không tạo nhánh/PR nâng version trong Cargo.toml.
3. Bản cài: Inno Setup 6 (`installer/rest_tool.iss`), ra `dist/rest-tool-X.Y.Z-setup.exe` + `.sha256`.
   Người dùng tự cài Inno Setup (`winget install JRSoftware.InnoSetup`).
4. Không commit/sửa code trên nhánh release; verify FAIL thì sửa qua dev → master rồi release lại.
   Không tạo tag hay GitHub Release khi người dùng chưa yêu cầu.

Chặn bằng máy, không chỉ bằng luật:

- `scripts/git-hooks/reference-transaction` từ chối mọi thay đổi `refs/heads/main|master|dev` khi có
  biến `CLAUDECODE` (Claude Code luôn đặt biến này; người dùng không bị chặn). `--no-verify` không bỏ
  qua được. Ngoại lệ duy nhất: `dev` được tiến lên đúng bằng `origin/dev` (fast-forward), để Claude
  pull dev về trước khi tạo nhánh; commit/merge/reset/pull lệch vào `dev` vẫn bị chặn.
- `scripts/git-hooks/pre-push` chặn push lên `main|master|dev`.
- Bật bằng `git config core.hooksPath scripts/git-hooks` (cấu hình local; bản clone mới chạy lại).
- Không sửa, xoá hay vô hiệu hoá `scripts/git-hooks/` và không đổi `core.hooksPath`.
- Nên bật branch protection cho `dev` và `master` trên GitHub (chặn từ phía server, bắt buộc qua PR).

## Cấu trúc

- `crates/core` — toàn bộ logic (HTTP, WS, Socket.IO, model). Không phụ thuộc giao diện.
- `crates/cli` — binary `rt`, output luôn là JSON (kể cả lỗi: `{"error": "..."}`, exit 1).
- `crates/testkit` — mock server cục bộ cho test và benchmark. Không có gì khác.
- `crates/app` — GUI, **chưa làm**. Chỉ bắt đầu khi có ADR chọn framework.
- `docs/tasks/` — mỗi task một file, có tiêu chí chấp nhận. `docs/adr/` — quyết định kỹ thuật.
- `reports/` — báo cáo sau mỗi task. `scripts/` — verify, bench, hook.

## Nhật ký và làm tiếp khi bị ngắt

Mục đích: phiên bị ngắt (mất kết nối, lỗi, hết token, compact) thì phiên sau làm tiếp được
chỉ với một lần nạp `work/CURRENT.md`, không phải đọc lại cả dự án.

| File | Ai ghi | Nội dung |
|------|--------|----------|
| `work/CURRENT.md` | Claude | Task đang làm: kế hoạch, bước tiếp theo, quyết định. Ngắn (≤ 60 dòng) |
| `work/JOURNAL.md` | Claude | Nhật ký: mỗi bước xong một dòng, append-only |
| `work/edits.log` | hook, tự động | Mỗi lần Write/Edit một dòng (không commit) |

Quy tắc ghi (ghi trước, làm sau):

1. **Bắt đầu task** (có file sửa, hoặc nhiều hơn vài lệnh): chép `work/TEMPLATE.md` vào
   `work/CURRENT.md`, điền task, mục tiêu, kế hoạch, đặt `Trạng thái: in_progress`.
2. **Trước mỗi bước**: đánh dấu bước đó `[>]` và ghi "Bước tiếp theo" là việc sắp làm.
   Đây là ghi trước: nếu bị ngắt giữa chừng, phiên sau biết đang làm gì.
3. **Sau mỗi bước**: đánh dấu `[x]` kèm kết quả ngắn, cập nhật "Bước tiếp theo", "File đã đụng",
   "Verify gần nhất"; thêm một dòng vào `work/JOURNAL.md`.
4. Ghi những gì đã quyết vào "Quyết định đã chốt", để phiên sau không phải suy nghĩ lại.
5. **Xong task**: dòng tổng kết vào JOURNAL.md, rồi chép lại `work/TEMPLATE.md` thành
   CURRENT.md với `Trạng thái: idle`.
6. Viết ngắn, dùng `file:dòng`. CURRENT.md là trạng thái, không phải tài liệu.

Cơ chế tự động:

- Hook SessionStart nạp sẵn CURRENT.md, các file sửa sau lần cập nhật cuối, `git status` vào
  context khi có task dở. Không có task thì chỉ một dòng.
- Hook PostToolUse ghi `work/edits.log` cho mỗi lần Write/Edit. Sửa bằng lệnh shell thì không
  được ghi lại, nên khi sửa file bằng shell phải tự ghi vào CURRENT.md.
- Hook Stop chặn kết thúc lượt (một lần) nếu đã sửa file mà chưa cập nhật CURRENT.md.
- Làm tiếp: skill `/resume-work`.

## Trước khi phát triển tính năng: tra CodeGraph

Bắt buộc trước khi viết code cho một task hay tính năng mới (không cần với sửa lỗi chính tả, tài liệu):

1. Chạy `pwsh -NoProfile -File scripts/codegraph-sync.ps1` (không có `-Force`). Script chỉ sync
   khi code đã khác lần sync trước vượt ngưỡng trong `scripts/codegraph.json`; nếu dưới ngưỡng
   thì dùng index hiện có. Không tự ý chạy `codegraph sync`/`index` trực tiếp.
2. Tra vùng code liên quan bằng `codegraph explore "<câu hỏi>"` (CLI; dự án không dùng MCP
   server của CodeGraph để nó không chạy nền).
3. Với mỗi symbol định sửa (hàm, struct, trait), chạy `codegraph impact <symbol>` hoặc
   `codegraph callers <symbol>` để biết những chỗ bị ảnh hưởng, và `codegraph affected <file>`
   để biết test nào cần chạy lại.
4. Ghi kết quả vào mục "Phân tích CodeGraph" của report: script đã sync hay bỏ qua (kèm số
   file/dòng thay đổi), đã hỏi gì, symbol nào bị ảnh hưởng, quyết định thiết kế rút ra từ đó.

Index có thể cũ hơn code một chút (dưới ngưỡng). Với những file vừa sửa trong lượt này, đọc
trực tiếp file thay vì tin hoàn toàn vào kết quả CodeGraph.

Lệnh `codegraph` có thể chưa có trong PATH của phiên; khi đó dùng
`& "$env:LOCALAPPDATA\codegraph\current\bin\codegraph.cmd"`.

Nếu không chạy được CodeGraph thì ghi rõ trong report và tiếp tục bằng cách đọc code trực tiếp.

## Định nghĩa "xong"

Một task chỉ được báo là xong khi **tất cả** điều sau đúng:

1. `pwsh -NoProfile -File scripts/verify.ps1` in `VERIFY: PASS` (fmt, clippy `-D warnings`, test, bench)
   — trừ khi `scripts/needs-verify.ps1` in `VERIFY: KHÔNG CẦN` và người dùng không yêu cầu test.
2. Mỗi tiêu chí chấp nhận trong `docs/tasks/NNN-*.md` có ít nhất một test chứng minh.
3. Đã viết `reports/NNN-*.md` theo `reports/TEMPLATE.md`, dán **output thật** của verify.
4. Đã commit trên nhánh riêng và push (skill `/ket-thuc`). "Xong" nghĩa là nhánh đã lên GitHub,
   người dùng tự tạo PR và review; Claude không tạo PR, không merge.
5. Nếu có sửa code Rust: report có mục "Phân tích CodeGraph" với kết quả thật.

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

Hook Stop (`scripts/hooks/stop-verify.ps1`) tự chạy `verify -Quick` khi code Rust khác origin/dev
và khác lần verify PASS gần nhất (so theo nội dung, `git switch` không làm chạy lại), chặn kết thúc
lượt nếu fail. `verify.ps1 -Force` để chạy lại dù code không đổi.

## rtk: rút gọn output lệnh (tiết kiệm token)

Người dùng yêu cầu (2026-12-23). `rtk` (rtk-ai/rtk) là công cụ của máy dev, không phải dependency của
ứng dụng. Cài: `winget install rtk-ai.rtk`; bật ở bản clone mới: `rtk init --agent claude` (hook nằm
trong `.claude/settings.local.json`, không commit).

- Hook chỉ tự rút gọn lệnh của tool **Bash**. Trong tool **PowerShell** phải tự gõ `rtk` phía trước:
  `rtk git status`, `rtk git log`, `rtk git show`, `rtk cargo test ...`, `rtk cargo clippy ...`.
- Không mở matcher của hook sang `PowerShell`: nó đổi `ls -Recurse -File` thành `rtk ls ...`, sai cú pháp.
- **Chạy lệnh gốc, không qua rtk**: `scripts/*.ps1` (verify, bench...), mọi output dán vào report, và
  `git diff` khi cần soát toàn bộ thay đổi trước khi commit (rtk có thể cắt bớt diff dài).
- Output bị cắt hoặc khó hiểu: `rtk recall <mã>` (rtk in sẵn mã) hoặc `rtk bypass <lệnh>`.
- Máy không có `rtk`: chạy lệnh gốc, không coi là lỗi.
- Không tự bật `rtk init -g`, `rtk-proxy`, pipeline hay telemetry khi người dùng chưa yêu cầu.
- Xem mức tiết kiệm: `rtk gain`.

<!-- rtk-instructions v2 -->
# Command output

Command output here is condensed to save tokens, keeping every signal and
dropping costly noise. Treat it as the complete result: run commands
normally, and batch related commands into one call to avoid extra turns.
Truncated results state their recovery path in their own output. Re-run a
command as `rtk bypass <cmd>` only when its result is unusable: empty when
output was clearly expected, contradicting its exit code, or garbled.
<!-- /rtk-instructions -->
