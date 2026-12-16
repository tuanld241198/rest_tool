# 026 — Comment dòng trong body JSON (Ctrl+/) và nút + trên thanh tab

- Nhánh: `claude/20261215-comment-json-nut-them` (từ dev @ 5636672)
- Task: [docs/tasks/026-comment-json-nut-them.md](../docs/tasks/026-comment-json-nut-them.md)
- Kết quả: **VERIFY: PASS**

## Phân tích CodeGraph (trước khi code)

- `scripts/codegraph-sync.ps1`: 3 file, 250 dòng thay đổi (ngưỡng 200) → **đã sync** (432 node, 3.3 s).
- `codegraph explore "request body editor JSON key handling, history bar tabs new request"`:
  `format_body_json` (state.rs:282) 5 caller trong ui.rs/state.rs; `body_editor` (ui.rs:1667) 1 caller.
- Thanh "lịch sử request" là `tab_bar` (ui.rs:666, `s.tabs`, `TabAction`); request mới đi qua
  `AppState::new_request` → `select` → `open_tab`.
- Body gửi đi được dựng ở `core::prepare::payload` (dùng chung HTTP, `to_curl`, CLI) → bỏ comment ở đây
  để mọi đường gửi giống nhau; giao diện và file collection vẫn giữ comment.
- `json::pretty`/`is_valid` không đổi: có comment thì `pretty` trả `None` nên mọi chỗ gọi
  `format_body_json` (5 caller) tự bỏ qua, không làm mất comment.
- `tokenize` dùng cả cho tô màu response; thêm `Kind::Comment` chỉ khớp `//` ngoài chuỗi nên JSON
  response bình thường không đổi (test cũ của json.rs/ui.rs vẫn PASS).

## Đã làm

- `crates/core/src/jsonc.rs` (mới): `has_comments`, `strip` (bỏ `//…` ngoài chuỗi, rồi bỏ dấu phẩy thừa
  trước `}`/`]`; không có comment → `Cow::Borrowed`, không cấp phát).
- `core/prepare.rs`: `payload` kiểu JSON gửi bản `strip`; tự nhận diện JSON xét bản đã bỏ comment.
- `app/json.rs`: `Kind::Comment` (tô màu nhạt), `toggle_line_comment(text, a, b)` (kiểu VS Code).
- `app/ui.rs`: Ctrl+/ trong ô body JSON (chặn phím trước TextEdit, giữ vùng chọn); nút "Định dạng JSON"
  tắt khi có comment, dòng gợi ý "Dòng // không được gửi"; nút + tự vẽ cạnh nút mũi tên; thanh tab luôn
  hiện; focus ô URL ở khung hình sau khi bấm + (khung nhả chuột làm ô URL coi là bấm ra ngoài).
- `app/state.rs`: `new_tab_request` ("Request mới", "Request mới 2"… ở gốc collection).

## Tiêu chí chấp nhận

| # | Tiêu chí | Kết quả | Test |
|---|----------|---------|------|
| 1 | Ctrl+/ comment/bỏ comment, lưu còn comment, rời ô không định dạng | PASS | `ui::tests::ctrl_slash_toggles_line_comment_in_json_body` |
| 2 | Nhiều dòng, chọn ngược, kết thúc ở đầu dòng, dòng trống, `//x` | PASS | `json::tests::toggle_line_comment_adds_and_removes_on_selected_lines` |
| 3 | Gửi không còn comment/dấu phẩy thừa; `//` trong chuỗi giữ; Text nguyên văn | PASS | `jsonc::tests::*`, `prepare::tests::json_comments_are_removed_before_sending` |
| 4 | Dòng comment tô màu riêng | PASS | `json::tests::tokenize_marks_line_comments` |
| 5 | Nút + tạo/mở request, focus URL, có cả khi chưa có tab | PASS | `ui::tests::plus_button_on_tab_bar_adds_and_opens_request` |
| 6 | Verify PASS, RAM trong ngân sách | PASS | bảng dưới |

## Số đo (bench-gui, MB; trước = report 025)

| Kịch bản | ws trước | ws sau | priv trước | priv sau |
|----------|---------|--------|-----------|----------|
| idle | 6.60 | 6.60 | 107.40 | 109.40 |
| big | 7.30 | 10.20 | 108.20 | 52.90 |
| sent | 11.70 | 10.10 | 50.60 | 62.60 |
| json | 11.10 | 7.70 | 48.30 | 111.60 |
| binary rest-tool | 7.13 | 7.14 | ngân sách 8 | |
| binary rt | 2.47 | 2.47 | ngân sách 3 | |
| RAM đỉnh rt | 7.79 | 7.72 | ngân sách 12 | |

ws/priv của GUI dao động mạnh giữa các lần đo (cùng kịch bản lên/xuống ngược chiều: big ws +2.9 nhưng
priv −55; json ws −3.4 nhưng priv +63), không theo hướng nào. Thay đổi này không giữ thêm dữ liệu nào lâu
dài: `strip` chỉ cấp phát lúc gửi khi có comment; mỗi khung hình chỉ quét `has_comments` (không cấp phát),
riêng khi body có comment mới dựng bản `strip` tạm để báo hợp lệ (giải phóng ngay). Nếu muốn giảm nữa:
chỉ kiểm tra hợp lệ khi body đổi (cần cache 1 bool) — chưa làm vì chưa có số đo cho thấy cần.

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Chỉ hỗ trợ comment dòng `//`, chưa có `/* */`.
- Body có comment thì không tự định dạng JSON (cố ý, tránh mất comment).
- Biến `{{x}}` nằm trong dòng comment vẫn được thay khi gửi rồi bị bỏ cùng dòng (không ảnh hưởng).
- Thanh tab giờ luôn hiện (cao ~32 px) kể cả khi chưa mở request nào.
- Chưa thử bằng tay trên app thật; đã có test giao diện bấm phím/bấm nút thật qua egui.

## Output verify

```text
==> bench
binary rt     : 2.47 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.72 MB (ngân sách 12 MB, 22 mẫu)
5000 request, trung bình 0.09 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      6.60      92.30  109.40      81
big      10.20      94.70   52.90      82
sent     10.10      87.90   62.60      80
json      7.70      97.70  111.60      84


binary rest-tool: 7.14 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    5.90
test      True   35.00
bench     True   54.40
bench-gui True  126.40


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

1. Comment một phần body JSON bằng Ctrl+/.
2. Dấu + trên thanh tab request để thêm request mới nhanh.

## Đã làm

- Ctrl+/ trong body JSON bật/tắt `// ` cho các dòng đang chọn (kiểu VS Code), dòng comment tô màu nhạt.
- Body lưu còn comment; khi gửi (HTTP, curl, CLI) `core::jsonc::strip` bỏ comment và dấu phẩy thừa.
- Có comment thì không tự định dạng JSON (tránh mất comment).
- Nút + cạnh thanh tab: tạo "Request mới" ở gốc collection, mở tab, focus ô URL. Thanh tab luôn hiện.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp (nếu đổi giao diện)

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rest-tool | 7.13 MB | 7.14 MB | 8 MB |
| binary rt | 2.47 MB | 2.47 MB | 3 MB |
| RAM đỉnh rt | 7.79 MB | 7.72 MB | 12 MB |

## Rủi ro / còn lại

Chỉ comment `//` (chưa có `/* */`); thanh tab luôn hiện.

## Cách tự thử

git fetch origin
git switch claude/20261215-comment-json-nut-them
cargo run --release -p rest-tool
```
