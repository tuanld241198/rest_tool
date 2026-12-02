# 015 — Socket.IO trong GUI

- Ngày: 2026-12-02
- Nhánh: `claude/20261202-socketio` (từ dev @ 1439c2b)
- Kết quả verify: **PASS**
- Commit: (xem lịch sử nhánh)

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: **đã sync** (7 file, 1135 dòng thay đổi > ngưỡng 200; 282 node).
- `codegraph explore "websocket socket.io connect send http client tokio"`: chưa có code WS/Socket.IO.
  `HttpClient` có 9 caller (app/worker, cli/col, cli/main, test), `AppState::send` 13 caller,
  `Worker::spawn` dùng trong ui.rs + test worker.
- Symbol bị ảnh hưởng: `RequestSpec` (thêm trường) — khoảng 15 struct literal trong core/app/cli/test;
  phần lớn dùng `..Default::default()` nên chỉ phải sửa `curl.rs`, `state.rs::to_spec`, `tests/exchange.rs`.
  `Worker` (đổi kiểu kết quả) chỉ có `ui.rs::App` dùng.
- Quyết định rút ra:
  - Thêm `HttpClient::websocket` thay vì client riêng: dùng lại TLS + proxy + client lười tạo của worker.
  - Giữ một luồng mạng: worker chuyển thành vòng async trên runtime `current_thread`, HTTP và Socket.IO
    là task trên cùng luồng (không thêm luồng/runtime).
  - `socketio: Option<Box<SocketIoSpec>>` có mặc định + bỏ qua khi rỗng → file collection cũ đọc được,
    request HTTP chỉ tốn thêm một con trỏ.

## Đã làm

Người dùng chọn: **chỉ làm GUI** (không thêm lệnh CLI), transport **WebSocket tự viết**.

- `core/ws.rs`: client WebSocket RFC 6455 tự viết. Handshake qua `reqwest` (HTTP/1.1 + `Upgrade`,
  kiểm `Sec-WebSocket-Accept`), frame text/binary/ping/pong/close, ghép frame phân mảnh, mask phía
  client, giới hạn tin nhắn 16 MiB, bộ đệm đọc trả RAM khi rảnh. SHA-1 + base64 tự viết (~80 dòng).
  `recv` an toàn khi bị huỷ (dùng trong `select!`).
- `core/socketio.rs`: Engine.IO 4 / Socket.IO 5: OPEN, CONNECT namespace + auth, EVENT, ACK,
  CONNECT_ERROR, DISCONNECT, ping/pong, hết hạn ping. Namespace lấy từ ô Namespace hoặc path của URL
  (như socket.io-client); query của URL được giữ. Tham số giữ nguyên văn JSON (`RawValue`, không đổi
  thứ tự key). Packet binary (45/46) báo "chưa hỗ trợ".
- `core/model.rs`: `SOCKET_IO`, `SocketIoSpec`, `RequestSpec::socketio`, `is_socketio`.
  `env.rs`: biến `{{...}}` thay cả trong path/namespace/auth/event/message.
  `exchange`: XML lưu/đọc `<socketio>`; export Postman cảnh báo mất cấu hình Socket.IO.
- `app/worker.rs`: vòng async một luồng, `Output::{Http, Sio}`, một kết nối Socket.IO một lúc
  (kết nối mới thay kết nối cũ; lệnh của id cũ bị bỏ).
- `app/state.rs`: `Editor.sio`, `SioState` (log ≤ 200 dòng, mỗi dòng ≤ 16 KB), `sio_connect`,
  `sio_emit`, `sio_disconnect`, `receive_sio`; Ctrl+Enter = kết nối / emit; chọn request khác thì ngắt.
- `app/ui.rs`: method SOCKET.IO (badge `SIO`, màu riêng), nút Kết nối/Ngắt, tab Socket.IO (path,
  namespace, auth, event, chờ ack, Emit, tham số), khung log (giờ tương đối, nhận/gửi/lỗi, JSON tô màu).
- `testkit`: `ws_server()` (tungstenite) và `socketio_server()` (socketioxide) — bản cài đặt độc lập để
  kiểm client tự viết; example `sio-server` để thử GUI bằng tay.
- **015b — giao diện kiểu Postman** (góp ý của người dùng):
  - Tab **Message**: hàng Event + Ack + Send ở trên; nhiều tham số **Arg 1..N**, mỗi Arg chọn kiểu
    Text (gửi chuỗi) hoặc JSON (phải hợp lệ, có nút Định dạng); thêm/xoá Arg.
  - Tab **Settings**: client v4, handshake path, namespace, timeout, auth payload. Tab **Events**:
    danh sách event lắng nghe (bật/tắt từng event; rỗng = hiện mọi event, event khác chỉ đếm).
  - Khung **Response**: trạng thái Connected/Đang kết nối/Disconnected, tìm tin nhắn, lọc Tất cả /
    Đã gửi / Đã nhận, nút Xoá; mỗi dòng có mũi tên vẽ tay (gửi xanh lên, nhận cam xuống), tên event,
    ghi chú (ack #n, namespace), preview rút gọn và giờ HH:MM:SS; bấm dòng để mở từng Arg + Copy.
  - core: `SocketIoSpec.args: Vec<SioArg>` thay `message`, `listen: Vec<SioListen>`,
    `SioCommand::Emit{args}`, `SioEvent` giữ danh sách tham số; XML `<arg type="json">`,
    `<listen enabled="false">`; testkit thêm event `echo3` (3 tham số).
- Chạy thật: GUI mở collection có request Socket.IO, kết nối namespace `/admin` với auth tới
  `sio-server`, log hiện "Đã kết nối namespace /admin" và event `hello` (ảnh chụp đã xem).

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | WS handshake, text/binary, phân mảnh, mask, đóng | Đạt | `tests/websocket.rs` (7), `ws::tests` (accept key RFC, SHA-1, base64, frame mọi độ dài) |
| 2 | Namespace mặc định + riêng có auth | Đạt | `connects_default_namespace_with_headers_bearer_and_query`, `custom_namespace_with_auth_from_field_or_url_path` |
| 3 | Emit và nhận event | Đạt | `emit_and_receive_events_keep_json_and_text` |
| 4 | Emit có ack | Đạt | `emit_with_ack_receives_ack_with_same_id` |
| 5 | connect_error; ngắt từ client/server | Đạt | `rejected_namespace_reports_connect_error`, `client_disconnect_reaches_server`, `server_disconnect_is_reported`, `dropping_command_sender_disconnects` |
| 6 | Ping/pong qua nhiều chu kỳ | Đạt | `connection_survives_several_ping_cycles` (ping 100 ms, sống 700 ms) |
| 7 | Lưu/đọc collection; file cũ | Đạt | `socketio_requests_round_trip_json_and_xml`, `request_without_socketio_field_loads_and_is_not_written`, `postman_export_warns_about_socketio`, `env::resolve_touches_every_text_field` |
| 8 | GUI: nút, tab, log, ngắt khi đổi request, giới hạn log | Đạt | `worker::socketio_and_http_share_the_one_network_thread`, `state::tests::socketio_*`, `selecting_another_request_disconnects_and_clears_log`, `sio_log_is_capped_in_lines_and_size`, `ui::socketio_request_shows_its_tab_connects_with_ctrl_enter_and_renders_log` |
| 10 | Giao diện kiểu Postman: nhiều Arg Text/JSON, Events lắng nghe, lọc/tìm/mở rộng log | Đạt | `emit_and_receive_events_keep_json_and_text` (echo3 ba tham số, Arg JSON sai không gửi), `socketio::tests::args_follow_their_kind`, `emit_needs_connection_event_name_and_valid_json_args`, `events_tab_list_hides_other_events_and_counts_them`, `response_filter_and_search`, `clock_is_hh_mm_ss`, test UI vẽ mọi tab |
| 9 | Không thêm crate vào binary; trong ngân sách | Đạt | verify bench + bench-gui (bảng dưới) |

## Số đo (từ `target/bench/latest.json`)

| Chỉ số | Trước (dev, report 014) | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rt | 2.41 MB | 2.43 MB (+0.8%) | 3 MB |
| RAM đỉnh rt (5000 request) | 7.74 MB | 7.72 MB | 12 MB |
| binary rest-tool (GUI) | 6.61 MB | 6.91 MB (+0.30, +4.5%); 015b: 7.01 MB (+0.10, +1.4%) | 8 MB |
| GUI ws idle / big / sent | 10.8 / 10.5 / 7.0 MB | 6.7 / 9.8 / 6.9 MB | 40 MB |
| GUI private idle / big / sent | 51.8 / 86.5 / 109.8 MB | 109.2 / 58.8 / 109.7 MB | 125 MB |

- **GUI private**: đo đối chứng bản dev (worktree riêng, cùng máy, cùng lúc) hai lần:
  dev 51.6/106.4/48.5 rồi 105.5/106.5/47.7; nhánh 109.2/52.7/109.6 rồi 109.2/109.5/109.2. Số private
  nhảy giữa hai mức ~50 và ~105–110 MB ở **cả bản dev**, kể cả tình huống idle không tạo luồng mạng →
  nhiễu của driver đồ hoạ, không phải tăng thật. Working Set (RAM vật lý) không tăng.
- **Binary GUI +0.30 MB** (< 5%): code WebSocket/Socket.IO, giao diện tab/log, `tokio::select!`. Không
  crate mới trong binary. Cách giảm nếu cần: gộp hàm vẽ log với hàm vẽ body response.
- **015b**: binary GUI +0.10 MB (tab Message/Settings/Events, khung Response). Ba lần bench-gui với
  cùng mã cho ws idle 7.3/10.9/7.2, big 7.1/12.4/9.4, sent 14.9/12.7/1.5 MB — dao động hai chiều, cùng
  kiểu nhiễu ở trên, không có xu hướng tăng; đều xa ngân sách 40 MB. RAM log không đổi: mỗi dòng giữ
  tham số (≤ 16 KB tổng) + preview ≤ 160 ký tự; lọc/tìm tính lúc vẽ, không giữ bản sao.
- RAM khi dùng: một kết nối một lúc; log tối đa 200 dòng × 16 KB; bộ đệm WS trả lại khi > 16 KB rảnh;
  tin nhắn > 16 MiB bị từ chối; `SocketIoSpec` nằm trong `Box`.

## Dependency mới (và lý do)

- Binary (`core`): **không có crate mới**. Bật thêm feature của crate đã có trong cây:
  `tokio` (`io-util`, `macros`, `sync`, `time` — đã được reqwest/hyper kéo vào), `serde_json/raw_value`
  (giữ nguyên văn tham số JSON). `app`: `tokio/sync` (channel cho worker async).
- Chỉ cho test (`testkit`, không vào binary): `socketioxide 0.18` (server Socket.IO độc lập, đảm bảo
  client tương thích bản cài đặt thật), `tungstenite 0.30` (server WS độc lập).

## Rủi ro / việc còn lại

- `wss://` chưa test tự động (testkit không có TLS); handshake đi qua cùng đường TLS của reqwest với
  `HTTP/1.1` ép cứng. Proxy HTTP cho `ws://` phụ thuộc proxy có cho Upgrade không.
- Không hỗ trợ: long-polling (server tắt websocket sẽ không kết nối được), packet binary, nhiều
  namespace một lúc, trả ack cho event server chờ ack (chỉ hiển thị "server chờ ack #n").
- Chưa có: tab Params riêng (query viết trong URL), tự kết nối lại, lưu tin nhắn mẫu, Arg kiểu Binary.
- Chưa có giao diện WebSocket thuần (task 005b) dù lớp WS trong core đã có.

## Output verify

015b (app release đang mở cho người dùng thử khoá `target\release\rest-tool.exe`, nên chạy
`verify.ps1 -Quick` + `bench-mem.ps1` + `bench-gui.ps1` với `CARGO_TARGET_DIR=target\preview`):

```text
step     ok seconds
----     -- -------
fmt    True    0.50
clippy True    6.00
test   True   44.10

VERIFY: PASS

binary rt     : 2.43 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.7 MB (ngân sách 12 MB, 37 mẫu)
5000 request, trung bình 0.123 ms/request
Trong ngân sách.

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      7.30      88.80  109.70      83
big       7.10      95.10  110.20      81
sent     14.90      63.70  110.00      74

binary rest-tool: 7.01 MB (ngân sách 8 MB)
GUI trong ngân sách.
```

Lần trước (015, commit 5b7b281):

```text
binary rt     : 2.43 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.72 MB (ngân sách 12 MB, 21 mẫu)
scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle      6.70      91.40  109.20      83
big       9.80      80.30   58.80      83
sent      6.90      72.00  109.70      78

binary rest-tool: 6.91 MB (ngân sách 8 MB)
GUI trong ngân sách.

step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    4.50
test      True   39.30
bench     True   62.90
bench-gui True  131.60

VERIFY: PASS
```

## Gợi ý mô tả PR

````markdown
## Yêu cầu

Phát triển tính năng kết nối và giao tiếp qua Socket.IO (chỉ GUI, WebSocket tự viết).

## Đã làm

- Client WebSocket tự viết trong core (qua `reqwest` upgrade: dùng lại TLS/proxy, không thêm crate).
- Client Socket.IO v4: namespace + auth, emit, ack, nhận event, ping/pong, connect_error.
- GUI kiểu Postman: method `SOCKET.IO`, nút Kết nối/Ngắt; tab Message (Event, Ack, Send, nhiều Arg Text/JSON), Headers, Auth, Settings, Events (lắng nghe); khung Response có trạng thái, tìm, lọc gửi/nhận, giờ, mở rộng từng Arg (log ≤ 200 dòng).
- Collection lưu cấu hình Socket.IO (JSON, XML); export Postman có cảnh báo.
- Worker vẫn một luồng mạng (vòng async current_thread).

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [x] Đã thử trên app thật: kết nối namespace `/admin` có auth tới server cục bộ, log hiện event `hello`; giao diện kiểu Postman xem qua ảnh chụp

```text
binary rt 2.43 MB · RAM đỉnh rt 7.7 MB · binary rest-tool 7.01 MB · VERIFY: PASS
```

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| binary rt | 2.41 MB | 2.43 MB | 3 MB |
| RAM đỉnh rt | 7.74 MB | 7.72 MB | 12 MB |
| binary rest-tool | 6.61 MB | 7.01 MB | 8 MB |
| GUI ws idle / big / sent | 10.8 / 10.5 / 7.0 MB | 7.3 / 7.1 / 14.9 MB (dao động giữa các lần đo, xem report) | 40 MB |

## Rủi ro / còn lại

- `wss://` chưa test tự động; không có long-polling, packet binary, nhiều namespace một lúc.

## Cách tự thử

```powershell
git fetch origin
git switch claude/20261202-socketio
cargo run -p testkit --example sio-server   # in địa chỉ server Socket.IO cục bộ
cargo run --release -p rest-tool
```
Trong app: tạo request, chọn method SOCKET.IO, dán địa chỉ, bấm Kết nối, vào tab Message nhập event `echo` (hoặc `echo3` với 3 Arg, `ack` có tick Ack), bấm Send.
````