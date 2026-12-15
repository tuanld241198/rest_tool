# 027 — Proxy tự quyết định theo host của request

- Nhánh: `claude/20261215-proxy-tu-dong` (từ dev @ 385a0f0)
- Task: [docs/tasks/027-proxy-tu-dong.md](../docs/tasks/027-proxy-tu-dong.md)
- Kết quả: **VERIFY: PASS**

## Phân tích CodeGraph (trước khi code)

- `scripts/codegraph-sync.ps1`: index đã mới (`[OK] Index is up to date`) → **bỏ qua sync**.
- `codegraph explore "ProxySettings ProxyMode bypass proxy decision HttpClient websocket connect"`:
  `ProxyMode` 14 caller, `ProxySettings` 10 caller (app config/ui/worker, core http), `HttpClient` 14
  caller. WebSocket dựng trên chính `reqwest::Client` của `HttpClient` (`http.rs:115` →
  `ws.rs:82`), Socket.IO đi qua `websocket` → chỉ cần đổi một chỗ là `HttpClient::with_proxy`, cả HTTP,
  WS, Socket.IO cùng theo.
- `codegraph impact with_proxy`: 22 symbol (`HttpClient::new`, `cli col.rs run`, test proxy/curl/http).
- `codegraph affected crates/core/src/proxy.rs crates/core/src/http.rs`: 10 file test (cli, collection,
  curl, environments, exchange, http, proxy, socketio, websocket, yaak) → đều chạy trong verify.
- Quyết định rút ra: dùng `reqwest::Proxy::custom` (closure gọi theo từng request). Vì gọi `.proxy()`
  thì reqwest tắt proxy tự phát hiện, chế độ Auto tự gọi lại đúng bộ đọc của reqwest
  (`hyper_util` `Matcher::from_system`) để giữ nguyên hành vi đọc env/registry. Đọc thêm code nguồn
  reqwest/hyper-util: `Custom::call` dựng proxy từ URL trả về nên `user:pass` trong URL vẫn được dùng.

## Đã làm

- Người dùng chốt 3 điểm (2026-12-15, "oke"): không thử lại thẳng↔proxy; Tuỳ chỉnh cũng tự đi thẳng
  host nội bộ, có ô tick mặc định bật; CLI `rt` cũng áp dụng.
- `core/proxy.rs`: trường `direct_internal` (mặc định `true`, file cũ thiếu trường cũng `true`);
  hàm thuần `ProxySettings::goes_direct`, `is_internal_host` (localhost, `*.localhost`, loopback, IP
  private/link-local/ULA/unspecified, IPv4-mapped, tên không dấu chấm), `bypass_matches` (`*`,
  `<local>`, `*.domain`, `.domain`, `domain` + subdomain, CIDR v4/v6, IP, glob `*`, `host:port`,
  phân cách `,` `;` khoảng trắng). Tự viết ~150 dòng, không thêm crate.
- `core/http.rs`: Custom/Auto dùng `Proxy::custom`; Auto lấy proxy từ `Matcher::from_system()` (đọc một
  lần lúc dựng client, như trước), dựng lại URL kèm tài khoản (`intercept_url`, giải mã base64 tự viết).
- `app/ui.rs`: Cài đặt → Proxy: ô "Bỏ qua" và ô tick "Tự đi thẳng tới host nội bộ" có ở cả Tự phát
  hiện lẫn Tuỳ chỉnh, kèm dòng giải thích quy tắc.
- Test cũ bị đổi do hành vi mới: `tests/proxy.rs` (đích `127.0.0.1:1` giờ đi thẳng → dùng host
  `api.example.invalid` cho nhánh qua proxy), `worker::tests::set_proxy_applies_to_next_request` (tắt
  `direct_internal` để đích nội bộ vẫn qua proxy).

## Tiêu chí chấp nhận

| # | Tiêu chí | Kết quả | Test |
|---|----------|---------|------|
| 1 | Nhận đúng host nội bộ / công khai | PASS | `proxy::tests::internal_hosts` |
| 2 | Cú pháp bypass | PASS | `proxy::tests::bypass_list_syntax`, `glob_matches_star_only` |
| 3 | Ô tick tắt → chỉ còn bypass; file cũ mặc định bật | PASS | `proxy::tests::direct_internal_flag_and_default`, `tests/proxy.rs::settings_roundtrip_json_and_default_is_auto` |
| 4 | Tuỳ chỉnh: công khai qua proxy, nội bộ đi thẳng, bỏ tick thì qua proxy, bypass đi thẳng | PASS | `tests/proxy.rs::custom_proxy_*` (5 test) |
| 5 | WebSocket theo cùng quyết định | PASS | `tests/proxy.rs::websocket_follows_host_decision` |
| 6 | CLI (Auto, `HTTP_PROXY`): công khai qua proxy, `127.0.0.1` đi thẳng | PASS | `cli.rs::auto_proxy_from_env_decides_by_host` |
| 7 | GUI có ô tick + Bỏ qua ở Tự phát hiện và Tuỳ chỉnh, bấm được | PASS | `ui::tests::proxy_settings_show_bypass_and_direct_internal_toggle` |
| 8 | Verify PASS, RAM trong ngân sách | PASS | bảng dưới |

Test tích hợp không gọi internet: proxy là `testkit::http_server`; nhánh "qua proxy" dùng host
`.invalid` (client chỉ kết nối tới proxy, không phân giải DNS); nhánh "đi thẳng" chỉ dùng
`127.0.0.1:1`/`localhost:1` (cổng đóng).
`intercept_url` (tài khoản proxy từ env/hệ thống) có test đơn vị `http::tests::*`.

## Số đo (trước = report 026)

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rest-tool | 7.14 MB | 7.16 MB (+0.3%) | 8 MB |
| binary rt | 2.47 MB | 2.49 MB (+0.8%) | 3 MB |
| RAM đỉnh rt | 7.72 MB | 7.74 MB (+0.3%) | 12 MB |
| GUI ws idle (lần 1 / lần 2) | 6.60 | 11.10 / 9.90 | |
| GUI ws big | 10.20 | 7.20 / 9.10 | |
| GUI ws sent | 10.10 | 13.00 / 6.70 | |
| GUI ws json | 7.70 | 14.70 / 7.50 | |
| GUI priv idle/big/sent/json | 109.4/52.9/62.6/111.6 | 50.9/110.2/69.8/51.7 (lần 1) | |

GUI ws idle cao hơn report 026 (> 5%): đã đo lại bench-gui một lần, các kịch bản khác lên/xuống ngược
chiều giữa hai lần đo (sent 13.0 → 6.7, json 14.7 → 7.5), priv idle giảm một nửa, nên đây là dao động đo
chứ không theo hướng nào (giống nhận xét ở report 026). Thay đổi không giữ thêm dữ liệu: closure chỉ giữ
một bản `ProxySettings` (vài chuỗi ngắn) và matcher env/hệ thống mà trước đây reqwest cũng dựng sẵn; mỗi
request chỉ so chuỗi, cấp phát tạm một `http::Uri` ở chế độ Auto khi host không đi thẳng. Nếu muốn giảm
nữa: bỏ cấp phát `Uri` bằng cách tự đọc env thay cho `Matcher` (không đáng, chưa có số đo cho thấy cần).

## Dependency mới (và lý do)

- `http 1.5.0` và `hyper-util 0.1.21` (feature `client-proxy`) thành dependency trực tiếp của core. Cả
  hai **đã có sẵn trong cây phụ thuộc qua reqwest với đúng phiên bản và feature** (Cargo.lock chỉ thêm 2
  dòng tên phụ thuộc, không thêm crate mới); binary +0.02 MB do code mới. Cần để dùng lại bộ đọc proxy
  env/registry của reqwest thay vì tự viết lại.

## Rủi ro / việc còn lại

- Hành vi đổi so với trước: mặc định (Tự phát hiện, và CLI) giờ **không** đưa localhost/IP nội bộ/tên
  không dấu chấm qua proxy dù `HTTP_PROXY` hay proxy hệ thống đặt. Ai cần soi localhost qua Burp/Fiddler
  thì bỏ tick (GUI). CLI chưa có cờ để tắt (khác curl một chút; người dùng đã đồng ý).
- Tên không dấu chấm luôn coi là nội bộ: host công khai kiểu `http://ai/` (TLD trần) sẽ đi thẳng.
- Chưa thử bằng tay trên app thật / mạng công ty có proxy; đã có test giao diện bấm thật qua egui.

## Output verify

```text
==> bench
binary rt     : 2.49 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.74 MB (ngân sách 12 MB, 16 mẫu)
5000 request, trung bình 0.087 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     11.10      90.90   50.90      84
big       7.20      85.30  110.20      80
sent     13.00      56.80   69.80      76
json     14.70      78.20   51.70      82


binary rest-tool: 7.16 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.50
clippy    True    7.10
test      True   43.30
bench     True   49.40
bench-gui True  115.30


VERIFY: PASS
```

Đo lại bench-gui (riêng, `scripts/bench-gui.ps1`):

```text
scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      9.90      84.80   64.10      78
big       9.10      88.10  110.30      76
sent      6.70      82.10  109.40      76
json      7.50      84.90  111.50      80
```

## Gợi ý mô tả PR

```markdown
## Yêu cầu

App tự quyết định có dùng proxy hay không cho mỗi request, dựa trên host của request.

## Đã làm

- Mỗi request (HTTP, WebSocket, Socket.IO) tự chọn: host nội bộ (localhost, 127.x, ::1, 10.x,
  172.16–31.x, 192.168.x, 169.254.x, fc00::/7, fe80::/10, tên không có dấu chấm) hoặc khớp "Bỏ qua"
  → đi thẳng; còn lại → proxy (Tuỳ chỉnh: proxy tự nhập; Tự phát hiện: proxy hệ thống/biến môi trường).
- "Bỏ qua" hỗ trợ `*.domain`, `.domain`, `domain`, CIDR v4/v6, IP, `*`, `<local>`, mẫu `*`, `host:port`.
- Cài đặt → Proxy: ô tick "Tự đi thẳng tới host nội bộ" (mặc định bật) và ô "Bỏ qua" ở cả Tự phát hiện
  lẫn Tuỳ chỉnh. CLI `rt` cũng áp quy tắc. Không thử lại khi lỗi.
- Hàm quyết định thuần (`ProxySettings::goes_direct`) + `reqwest::Proxy::custom`; không thêm crate mới.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp (nếu đổi giao diện)

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rest-tool | 7.14 MB | 7.16 MB | 8 MB |
| binary rt | 2.47 MB | 2.49 MB | 3 MB |
| RAM đỉnh rt | 7.72 MB | 7.74 MB | 12 MB |

## Rủi ro / còn lại

Mặc định localhost/IP nội bộ không còn qua HTTP_PROXY/proxy hệ thống (bỏ tick để soi qua Burp/Fiddler);
CLI chưa có cờ tắt. Tên không dấu chấm luôn coi là nội bộ.

## Cách tự thử

git fetch origin
git switch claude/20261215-proxy-tu-dong
cargo run --release -p rest-tool
```
