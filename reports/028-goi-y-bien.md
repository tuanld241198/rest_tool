# 028 — Gợi ý biến môi trường realtime khi gõ tên

- Nhánh: `claude/20261215-goi-y-bien` (từ dev @ 627f5ed, đã gồm task 026, 027)
- Task: [docs/tasks/028-goi-y-bien.md](../docs/tasks/028-goi-y-bien.md)
- Kết quả: **VERIFY: PASS**

## Phân tích CodeGraph (trước khi code)

- `scripts/codegraph-sync.ps1`: 7 file, 677 dòng thay đổi (ngưỡng 200) → **đã sync**.
- `codegraph explore "environment variable autocomplete suggestion popup when typing {{ in single line field"`:
  chưa có gợi ý biến nào; chỉ có tô màu biến (`vars::spans`/`append`) và popup Ctrl + rê chuột
  (`vars::hit_test`/`popup`). Blast radius liên quan: `environment_mut` (11 caller, không sửa).
- Mọi ô một dòng có biến đi qua `vars::show` (vars.rs:143): ô URL (ui.rs `editor`), `single` (param, header,
  form), token, các ô Socket.IO → nối gợi ý ở một chỗ là phủ hết. Body thô có `TextEdit` riêng trong
  `raw_body_editor` → nối thêm ở đó.
- Danh sách biến đã có sẵn ở `VarCtx.vars` / `collection.variables()` (mượn, không sao chép).
- Quyết định: module mới `suggest.rs` (hàm thuần `partial`/`matches`/`insert` + `before`/`after` quanh ô
  text), không đổi chữ ký `vars::show` nên các caller không phải sửa.

## Đã làm

- `crates/app/src/suggest.rs` (mới): nhận diện `{{phần-đang-gõ` theo con trỏ, lọc biến, chèn `{{tên}}`;
  `before` lấy ↑/↓/Enter/Tab/Esc trước ô text khi popup mở; `after` vẽ popup dưới con trỏ, xử lý chọn
  (phím hoặc chuột), đặt lại con trỏ sau `}}`. Khi popup mở, đặt focus-lock filter để egui không dùng
  Tab/mũi tên/Esc để chuyển hoặc bỏ focus ở đầu khung hình sau.
- `vars.rs::show`: id ô cố định trước khi vẽ (`next_auto_id` nếu chưa có), gọi `suggest::before/after`,
  chèn biến thì `mark_changed`.
- `ui.rs::raw_body_editor`: gọi gợi ý; đã chèn biến (bấm chuột làm ô mất focus trong khung đó) thì không
  coi là rời ô nên không tự định dạng JSON giữa chừng.

## Tiêu chí chấp nhận

| # | Tiêu chí | Kết quả | Test |
|---|----------|---------|------|
| 1 | Gõ `{{` hiện biến, lọc mỗi phím, Enter chèn không gửi, ↓+Tab, không khớp thì ẩn, Esc | PASS | `ui::tests::typing_double_brace_in_url_suggests_and_filters_variables` |
| 2 | Bấm chuột vào gợi ý trong body: chèn, lưu, giữ focus | PASS | `ui::tests::clicking_suggestion_in_body_inserts_variable` |
| 3 | Nhận diện phần tên đang gõ | PASS | `suggest::tests::partial_finds_name_being_typed` |
| 4 | Lọc, xếp khớp đầu trước, bỏ trùng, tối đa 10 | PASS | `suggest::tests::matches_prefix_first_case_insensitive_without_duplicates` |
| 5 | Chèn thay đúng phần | PASS | `suggest::tests::insert_replaces_typed_part_and_existing_rest` |
| 6 | Verify PASS, RAM trong ngân sách | PASS | bảng dưới |

## Số đo

| Chỉ số | Trước (report 027) | Sau | Ngân sách |
|--------|-------------------|-----|-----------|
| binary rest-tool | 7.16 MB | 7.17 MB | 8 MB |
| binary rt | 2.49 MB | 2.49 MB | 3 MB |
| RAM đỉnh rt | 7.74 MB | 7.75 MB | 12 MB |

bench-gui, ws_mb (MB), mỗi cột một lần đo:

| Kịch bản | 027 lần 1 | 027 lần 2 | 028 verify | 028 đo lại |
|----------|-----------|-----------|------------|------------|
| idle | 11.10 | 9.90 | 14.80 | 11.70 |
| big | 7.20 | 9.10 | 7.30 | 13.60 |
| sent | 13.00 | 6.70 | 12.70 | 10.00 |
| json | 14.70 | 7.50 | 8.30 | 7.70 |

idle lần verify cao hơn 5% (14.8 so với 9.9–11.1), đo lại còn 11.7, trong khi `big` lại nhảy từ 7.3 lên
13.6: dao động đo, không theo hướng nào. Các kịch bản bench không focus ô nhập nào nên code gợi ý thoát
ngay (một lần đọc `State` từ bộ nhớ tạm); khi popup mở chỉ giữ thêm ≤ 10 chỉ số và vài chuỗi tạm cho
dòng hiển thị trong một khung hình. Nếu cần giảm nữa: bỏ phần xem trước giá trị trong popup (bớt cấp
phát chuỗi mỗi khung hình khi popup mở).

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- Chỉ gợi ý biến của môi trường đang dùng; chưa chọn môi trường thì không có gợi ý.
- Khi popup mở, Esc chỉ đóng popup; các xử lý Esc ở cấp app chạy trước ô nhập (ví dụ huỷ request
  đang gửi) vẫn nhận phím như cũ.
- Chưa thử bằng tay trên app thật; test giao diện mô phỏng gõ phím, phím mũi tên, Tab, Esc và bấm chuột qua egui.

## Output verify

```text
==> bench
binary rt     : 2.49 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.75 MB (ngân sách 12 MB, 21 mẫu)
5000 request, trung bình 0.08 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     14.80      90.10   69.30      81
big       7.30      96.30  110.10      83
sent     12.70      87.60   52.80      83
json      8.30      84.90  111.80      81


binary rest-tool: 7.17 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.50
clippy    True    4.10
test      True   39.10
bench     True   47.50
bench-gui True  115.00


VERIFY: PASS
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

Tìm kiếm realtime khi gõ tên biến môi trường.

## Đã làm

- Gõ `{{` trong ô URL, param, header, form, token, Socket.IO hoặc body: popup dưới con trỏ liệt kê biến
  của môi trường đang dùng, lọc theo từng ký tự gõ (khớp đầu tên trước, không phân biệt hoa thường).
- ↑/↓ chọn, Enter/Tab chèn `{{tên}}`, Esc đóng, bấm chuột để chèn. Enter trong URL khi popup mở không gửi request.
- Module mới `crates/app/src/suggest.rs`; nối vào `vars::show` và `raw_body_editor`.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp (nếu đổi giao diện)

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rest-tool | 7.16 MB | 7.17 MB | 8 MB |
| binary rt | 2.49 MB | 2.49 MB | 3 MB |
| RAM đỉnh rt | 7.74 MB | 7.75 MB | 12 MB |

## Rủi ro / còn lại

Chỉ gợi ý biến của môi trường đang dùng.

## Cách tự thử

git fetch origin
git switch claude/20261215-goi-y-bien
cargo run --release -p rest-tool
```
