# 011 — Version lấy lúc release (không nâng Cargo.toml)

- Ngày: 2026-12-02
- Kết quả verify: **PASS**
- Nhánh: `claude/20261201-version-khi-release`

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: bỏ qua (dưới ngưỡng 5 file / 200 dòng).
- `explore "HttpClient new user_agent reqwest Client builder"`: version chỉ dùng ở User-Agent, `crates/core/src/http.rs:52`.
  App và CLI không hiển thị version ở chỗ nào khác.
- `HttpClient::new`: 5 nơi gọi (cli `main.rs`, `col.rs`; test `http.rs`, `curl.rs`). `affected http.rs` → 6 file test core/cli.
- Quyết định: thêm `rest_tool_core::VERSION` (const), giữ nguyên chữ ký `HttpClient::with_proxy`.

## Đã làm

Người dùng chọn cách A (2026-12-02): release chỉ cần một lệnh, không cần PR nâng version.

- `crates/core/src/lib.rs`: `pub const VERSION` = `option_env!("RT_VERSION")`, không có thì `CARGO_PKG_VERSION`.
- `crates/core/src/http.rs`: User-Agent `rest_tool/{VERSION}`. Mỗi lần tạo client có thêm một `String` nhỏ (không đáng kể).
- `scripts/release.ps1`: bỏ bước so với Cargo.toml; thêm kiểm tra version phải lớn hơn mọi nhánh
  `release_*` (local + origin); đặt `RT_VERSION` ngay sau khi tạo nhánh (verify và build đều dùng).
- `CLAUDE.md`, skill `/release`: cập nhật quy trình.
- Xoá nhánh `claude/20261201-version-0-2-0` (local + origin): chưa merge, không còn cần.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Kiểm chứng |
|---|----------|-----------|------------|
| 1 | Build thường: version = Cargo.toml | Đạt | `version_defaults_to_cargo_version`; `rt send /headers` → `rest_tool/0.1.0` |
| 2 | Build có `RT_VERSION`: version theo biến | Đạt | `RT_VERSION=9.9.9` → `rt send /headers` → `rest_tool/9.9.9` (cargo tự build lại khi biến đổi) |
| 3 | User-Agent đúng version | Đạt | `custom_headers_reach_server` so chính xác `rest_tool/{VERSION}` |
| 4 | Release từ chối version không tăng | Đạt | `-Version 0.0.9` → "không lớn hơn bản đã release gần nhất (0.1.0)"; `-Version 0.1.0` → nhánh đã có |

## Số đo

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| GUI ws idle / big / sent | 8.6 / 16.2 / 14.8 MB | 6.5 / 7.3 / 12.2 MB | 40 MB |
| binary rest-tool | 6.36 MB | 6.37 MB | 8 MB |

Không đổi đáng kể (dao động giữa các lần đo).

## Dependency mới (và lý do)

Không có.

## Rủi ro / việc còn lại

- `Cargo.toml` vẫn ghi 0.1.0. Bản build tay không qua script sẽ báo 0.1.0, đúng như thiết kế.
- Sau khi merge dev → master: `scripts/release.ps1 -Version 0.2.0 -Push`.

## Gợi ý mô tả PR

**Release: version lấy từ `RT_VERSION` lúc build, không cần PR nâng Cargo.toml**

- `rest_tool_core::VERSION` = `RT_VERSION` lúc biên dịch, mặc định là version trong Cargo.toml; User-Agent dùng nó.
- `release.ps1`: bỏ so Cargo.toml, thêm kiểm tra version lớn hơn các nhánh `release_*`, đặt `RT_VERSION` khi build.
- Release từ nay chỉ một lệnh: `scripts/release.ps1 -Version X.Y.Z -Push`.
- Verify: PASS.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Output verify

```text
scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      6.50      89.60  109.20      84
big       7.30      98.20  110.30      80
sent     12.20      88.40   53.20      73

binary rest-tool: 6.37 MB (ngân sách 8 MB)
GUI trong ngân sách.

step        ok seconds
----        -- -------
fmt       True    0.30
clippy    True    2.10
test      True   22.50
bench     True   35.80
bench-gui True   91.80

VERIFY: PASS
```
