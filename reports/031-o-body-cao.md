# 031 — Ô body request giãn hết chiều cao trống

- Nhánh: `claude/20261221-o-body-cao` (từ dev @ 66d8b1a, đã gồm task 030)
- Task: [docs/tasks/031-o-body-cao.md](../docs/tasks/031-o-body-cao.md)
- Kết quả: **VERIFY: PASS** (verify -Quick + bench-mem + bench-gui với `CARGO_TARGET_DIR=target\preview`,
  vì app người dùng đang mở khoá `target\release\rest-tool.exe`)

## Phân tích CodeGraph (trước khi code)

- `scripts/codegraph-sync.ps1`: 9 file, 537 dòng thay đổi (ngưỡng 200) → **đã sync**.
- `codegraph callers raw_body_editor`: 1 (`body_editor` ← tab Body trong `editor`); không nằm trong
  ScrollArea ngoài nào, nên chiều cao trống của khung là chiều cao cuộn được dùng.
- `codegraph affected crates/app/src/ui.rs`: chỉ test trong ui.rs liên quan tới ô body.
- Quyết định: chỉ sửa `raw_body_editor` (ui.rs), giữ `desired_rows(10)` làm mức tối thiểu.

## Đã làm

- `raw_body_editor`: `ScrollArea` tắt auto_shrink, `TextEdit.min_size` = chiều cao còn lại → ô body
  giãn tới sát khung response, co/giãn khi kéo khung response.
- Test `ui::tests::body_editor_fills_free_height` (cửa sổ 1200×1000). Đã kiểm ngược: bỏ phần sửa thì
  test fail (ô chỉ cao 155 px = 10 dòng).

## Tiêu chí chấp nhận

| # | Tiêu chí | Kết quả | Test |
|---|----------|---------|------|
| 1 | Ô body giãn tới sát khung response, không đè | PASS | `ui::tests::body_editor_fills_free_height` |
| 2 | Verify PASS | PASS | bên dưới |

## Số đo

| Chỉ số | Trước (report 030) | Sau | Ngân sách |
|--------|-------------------|-----|-----------|
| binary rest-tool | 7.75 MB | 7.75 MB | 8 MB |
| binary rt | 2.49 MB | 2.49 MB | 3 MB |
| RAM đỉnh rt | 6.54 MB | 6.53 MB | 12 MB |

bench-gui ws_mb: idle 10.4 / big 6.9 / sent 11.3 / json 12.0 (030: 5.9 / 10.7 / 11.0 / 11.5). Dao động
đo như các lần trước; bench không mở tab Body. Ô lớn hơn chỉ là khung vẽ, chữ vẫn chỉ dựng theo nội dung.

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Cửa sổ thấp (khung editor < 10 dòng) thì ô vẫn 10 dòng và cuộn như cũ.
- Chưa thử bằng tay trên app thật.

## Output verify

```text

step     ok seconds
----     -- -------
fmt    True    0.40
clippy True   31.30
test   True   79.30


VERIFY: PASS

----    -- -------
binary rt     : 2.49 MB (ngân sách 3 MB)
RAM đỉnh rt   : 6.53 MB (ngân sách 12 MB, 26 mẫu)
5000 request, trung bình 0.079 ms/request
Trong ngân sách.
scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     10.40      80.70   51.40      84
big       6.90      93.20  110.30      79
sent     11.30      87.00   51.50      84
json     12.00      70.70   51.90      83
binary rest-tool: 7.75 MB (ngân sách 8 MB)
GUI trong ngân sách.
```

## Gợi ý mô tả PR

## Yêu cầu

"Cái khoảng để chứa body json nó đang hơi bé".

## Đã làm

- Ô body request (JSON/Text/XML) giãn hết chiều cao trống phía trên khung response, tối thiểu 10 dòng

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp

## RAM / kích thước

Không đổi (binary rest-tool 7.75 MB, RAM đỉnh rt 6.53 MB).

## Cách tự thử

```powershell
git fetch origin
git switch claude/20261221-o-body-cao
cargo run --release -p rest-tool
```
