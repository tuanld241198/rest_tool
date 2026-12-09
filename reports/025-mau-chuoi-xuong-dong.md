# 025 — Phần xuống dòng giữa chuỗi JSON mất màu

- Ngày: 2026-12-09
- Kết quả verify: **PASS**
- Nhánh: `claude/20261209-mau-chuoi-xuong-dong` (tách từ dev @ 079824d, đã có 023 và 024)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (2 file, 1527 dòng > ngưỡng 200).
- `impact code_job`: 7 (`sio_log`, `response_body`, `raw_body_editor`, `body_editor`, `response_panel`,
  1 test) → không đổi chữ ký `code_job`, thêm `code_job_from` chỉ dùng cho body response.
- `impact tokenize`: 18 (`pretty` + test json.rs, `code_job`) → không đổi `tokenize`, thêm `tokenize_from`.
- `impact wrap_rows`: 5 (`rewrap`, 2 test, `response_panel`) → đổi kiểu trả về thành `Wrapped`, chỉ
  `rewrap` dùng.
- Gốc lỗi: `response_body` tô màu từng dòng hiển thị độc lập, dòng cắt giữa chuỗi bị coi là ngoài chuỗi.

## Đã làm

- `state.rs`: `wrap_rows` theo dõi trạng thái trong chuỗi (có `\"`), trả `Wrapped { rows, cont,
  str_cont }`; không cắt giữa `\` và ký tự nó thoát (cắt trước `\`). `ResponseView::str_cont` +
  `starts_in_string(i)`.
- `json.rs`: `tokenize_from(text, in_str, f)`.
- `ui.rs`: `code_job_from(…, json: Option<bool>, …)` (Some(đang giữa chuỗi)); `code_job` gọi nó với
  Some(false); `response_body` truyền `v.starts_in_string(i)`.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Phần xuống dòng của chuỗi dài giữ màu chuỗi | PASS | `ui::tests::wrapped_string_keeps_string_color` |
| 2 | Đánh dấu đúng dòng bắt đầu giữa chuỗi; số dài không bị coi là chuỗi; không tách `\` | PASS | `state::tests::wrap_marks_rows_starting_inside_string` |
| 3 | Tokenizer bắt đầu giữa chuỗi (chuỗi/key/`\"`/chưa đóng) | PASS | `json::tests::tokenize_from_inside_string_continues_the_string` |
| 4 | Verify PASS, RAM trong ngân sách | PASS | bảng dưới |

## Số đo

Heap (`scripts/bench-heap.ps1`):

| Tình huống | Heap trước (024) | Heap sau | Đỉnh trước | Đỉnh sau |
|---|---|---|---|---|
| big | 4.32 MB | 4.32 MB | 6.14 MB | 6.13 MB |
| json 2 MB | 5.24 MB | 5.27 MB | 8.56 MB | 8.57 MB |

| Chỉ số | Trước | Sau | Ngân sách |
|---|---|---|---|
| binary rest-tool | 7.12 MB | 7.13 MB | 8 MB |
| binary rt | 2.47 MB | 2.47 MB | 3 MB |

`str_cont` chỉ giữ chỉ số các dòng cắt giữa chuỗi (4 byte mỗi dòng); heap json +0.03 MB (<1%).

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Key dài bị xuống dòng mà dấu `"` đóng nằm ở dòng sau nữa: phần giữa tô màu chuỗi thay vì màu key (hiếm).
- Chưa thử bằng tay trên app thật; test giao diện chạy qua egui không cửa sổ.

## Output verify

```text
==> bench
binary rt     : 2.47 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.79 MB (ngân sách 12 MB, 27 mẫu)
5000 request, trung bình 0.078 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      6.60      87.60  107.40      78
big       7.30      86.60  108.20      76
sent     11.70      84.10   50.60      75
json     11.10      55.20   48.30      81


binary rest-tool: 7.13 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    2.00
test      True   24.40
bench     True    1.00
bench-gui True  104.00


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Giá trị chuỗi dài (URL) xuống dòng thì phần ở dòng dưới mất màu xanh của chuỗi.

## Đã làm

- Khi xuống dòng, ghi lại dòng nào bắt đầu giữa một chuỗi; dòng đó tô màu tiếp chuỗi tới dấu `"` đóng.
- Không cắt giữa `\` và ký tự nó thoát (ví dụ `\"`).

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| heap json 2 MB | 5.24 MB | 5.27 MB | — |
| binary rest-tool | 7.12 MB | 7.13 MB | 8 MB |

## Cách tự thử

    git fetch origin
    git switch claude/20261209-mau-chuoi-xuong-dong
    cargo run --release -p rest-tool

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
