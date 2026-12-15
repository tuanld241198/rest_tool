# 027 — Proxy tự quyết định theo host của request

Người dùng (2026-12-15): "app phải tự ra được quyết định dựa trên host của request".
Chốt thiết kế (2026-12-15, người dùng trả lời "oke" cho cả 3 đề xuất):

1. Chỉ quyết theo host, **không** thử kết nối thẳng rồi mới rơi về proxy (hay ngược lại).
2. Chế độ "Tuỳ chỉnh" cũng tự đi thẳng tới host nội bộ, giống "Tự phát hiện"; có ô tick
   "Tự đi thẳng tới host nội bộ" (mặc định bật) cho cả hai chế độ. Danh sách "Bỏ qua" dùng ở cả hai.
3. CLI `rt` (chế độ Tự phát hiện, chỉ đọc biến môi trường) cũng áp quy tắc này.

## Thiết kế

- `ProxySettings` thêm `direct_internal: bool` (mặc định `true`, file cài đặt cũ thiếu trường cũng
  `true`). Hàm thuần `ProxySettings::goes_direct(host)`:
  - `direct_internal` và host nội bộ (`proxy::is_internal_host`): `localhost`, `*.localhost`,
    loopback `127.0.0.0/8` `::1`, private `10/8` `172.16/12` `192.168/16`, link-local `169.254/16`
    `fe80::/10`, `fc00::/7`, `0.0.0.0`/`::`, IPv4-mapped IPv6 của các dải trên, tên không có dấu chấm
    (intranet, ví dụ `http://jenkins/`);
  - hoặc host khớp danh sách bypass (`proxy::bypass_matches`): phân cách `,` `;` hay khoảng trắng;
    `*` (mọi host), `<local>` (tên không dấu chấm, như Windows), `*.domain` / `.domain` / `domain`
    (domain và mọi subdomain), CIDR `10.0.0.0/8` `fd00::/8`, IP đúng, mẫu có `*` (`192.168.*`),
    `host:port` (bỏ port khi so).
- `HttpClient::with_proxy` dùng `reqwest::Proxy::custom` (closure gọi cho mỗi request, cả HTTP,
  WebSocket, Socket.IO vì dùng chung client): `goes_direct` → đi thẳng; không thì
  - `Custom`: proxy người dùng nhập;
  - `Auto`: hỏi `hyper_util` `Matcher::from_system()` (biến môi trường `HTTP(S)_PROXY`/`ALL_PROXY`/
    `NO_PROXY`, cộng proxy hệ thống khi bật feature `system-proxy`), đọc một lần lúc dựng client như
    trước. `hyper-util`/`http` đã có trong cây phụ thuộc qua reqwest: không thêm crate mới vào binary.
- Không cache, không thử lại; matcher chỉ là vài chuỗi so sánh.
- GUI: ô tick + ô "Bỏ qua" hiện ở cả Tuỳ chỉnh lẫn Tự phát hiện.

## Tiêu chí chấp nhận

1. Hàm quyết định đúng cho loopback/private/link-local/ULA/IPv4-mapped/`*.localhost`/tên không dấu
   chấm, và sai cho IP/tên công khai — `proxy::tests::internal_hosts`.
2. Bypass hỗ trợ `*.domain`, `.domain`, `domain`, CIDR v4/v6, IP, `*`, `<local>`, glob, `host:port`,
   không phân biệt hoa thường — `proxy::tests::bypass_list_syntax`.
3. Tắt ô tick thì chỉ còn danh sách bypass quyết định; file cài đặt cũ mặc định bật —
   `proxy::tests::direct_internal_flag_and_default`, `tests/proxy.rs::settings_roundtrip_json_and_default_is_auto`.
4. Tuỳ chỉnh: host công khai đi qua proxy, host nội bộ đi thẳng, bỏ tick thì host nội bộ cũng qua
   proxy, bypass `*.domain` đi thẳng — `tests/proxy.rs` (proxy là mock server `testkit`).
5. WebSocket theo cùng quyết định — `tests/proxy.rs::websocket_follows_host_decision`.
6. CLI (Tự phát hiện, `HTTP_PROXY`): host công khai qua proxy, `127.0.0.1` đi thẳng —
   `crates/cli/tests/cli.rs::auto_proxy_from_env_decides_by_host`.
7. GUI hiện ô tick và ô Bỏ qua ở chế độ Tự phát hiện — `ui::tests` (proxy settings).
8. Verify PASS, RAM trong ngân sách.
