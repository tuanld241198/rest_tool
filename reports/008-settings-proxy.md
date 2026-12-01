# 008 — Cài đặt: proxy (Tắt / Tuỳ chỉnh / Tự phát hiện)

- Ngày: 2026-12-01
- Nhánh: `claude/20261201-cai-dat-proxy` (từ dev c796d0a)
- Task: [docs/tasks/008-settings-proxy.md](../docs/tasks/008-settings-proxy.md)
- Kết quả verify: **PASS** (151 test)
- Commit: xem nhánh

## Phân tích CodeGraph (trước khi code)

- `codegraph-sync.ps1`: **đã sync** vì code đổi 14 file, 2343 dòng so với lần sync trước (ngưỡng 200).
  13 file được index lại.
- Lệnh đã chạy:
  - `callers HttpClient` → 8 chỗ: `app/worker.rs`, `cli/main.rs` (`send_repeated`), `cli/col.rs`,
    `core/tests/http.rs` (`client`), `core/tests/curl.rs`, `core/lib.rs`.
  - `impact Worker` → 8 symbol: `Worker::{spawn, submit, try_recv}` và `App::{logic, dispatch, ui}` trong ui.rs.
  - `callers confirm` → 1 caller (`dialogs`).
- Quyết định rút ra:
  - Giữ nguyên chữ ký `HttpClient::new()` (= chế độ Auto, hành vi cũ), thêm `HttpClient::with_proxy`.
    CLI và mọi test cũ không phải sửa.
  - `Worker::spawn` chỉ có một chỗ gọi (`App::dispatch`) nên đổi chữ ký an toàn; đổi proxy đi qua
    cùng channel với request để đúng thứ tự.
  - Lưu cài đặt ra file nằm ở `ui::confirm`, không nằm trong `AppState`, để test state không ghi
    vào thư mục cấu hình thật.

## Đã làm

- **Core** (`crates/core`):
  - `src/proxy.rs` (mới): `ProxyMode { Off, Custom, Auto }`, `ProxySettings { mode, url, bypass }`
    (serde, mặc định Auto), `validate()` và `normalized_url()` (thiếu scheme thì thêm `http://`).
  - `HttpClient::with_proxy`:
    - Off → `no_proxy()`: bỏ qua cả biến môi trường.
    - Custom → `Proxy::all(url)` kèm `NoProxy::from_string(bypass)`.
    - Auto → mặc định của reqwest.
  - `Error::Proxy` cho cấu hình sai.
  - Feature `system-proxy` (tuỳ chọn) → `reqwest/system-proxy`: chế độ Auto đọc thêm proxy hệ thống
    (Windows registry Internet Settings, macOS System Configuration). **Chỉ GUI bật**; CLI giữ như
    curl: chỉ đọc biến môi trường, binary không đổi.
- **GUI** (`crates/app`):
  - Nút bánh răng ở góc phải thanh trên cùng. Font mặc định của egui **không có glyph ⚙**
    (test phát hiện), nên nút được tự vẽ bằng vài đa giác thay vì nhúng thêm font.
  - Hộp thoại "Cài đặt", mục Proxy có 3 lựa chọn:
    - Tắt / Tự phát hiện: kèm một dòng giải thích.
    - Tuỳ chỉnh: ô Địa chỉ và ô Bỏ qua; địa chỉ sai thì hiện lỗi màu đỏ ngay khi gõ.
  - `config.rs`: `Settings { proxy }` lưu ở `<thư mục cấu hình>/settings.json`. File hỏng hoặc
    thiếu trường thì dùng mặc định.
  - `AppState::apply_settings`: kiểm tra và trim dữ liệu. Sai thì giữ hộp thoại mở và hiện lỗi
    ở thanh trạng thái.
  - `Worker`: thêm message `Proxy`. Client cũ bị bỏ và client mới được tạo lười ở request kế tiếp,
    nên chỉ có một client sống một lúc. `App` chỉ gửi proxy cho worker khi nó thay đổi.
  - Biến môi trường `RT_GUI_SETTINGS=off|custom|auto` mở sẵn hộp thoại, dùng để chụp màn hình.

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test |
|---|----------|-----------|------|
| 1 | Nút bánh răng ở góc phải thanh trên, bấm mở hộp thoại với cài đặt hiện tại | Đạt | `ui::tests::clicking_settings_icon_opens_dialog_with_current_settings` (+ ảnh chụp) |
| 2 | 3 lựa chọn, Tuỳ chỉnh có địa chỉ + bỏ qua, mọi chế độ vẽ được | Đạt | `clicking_settings_icon_opens_dialog_with_current_settings`, `every_screen_state_renders_without_panic` |
| 3 | Tắt: kết nối trực tiếp | Đạt | `core/tests/proxy.rs::off_mode_connects_directly` |
| 4 | Tuỳ chỉnh: đi qua proxy, thiếu scheme → http, bypass kết nối trực tiếp | Đạt | `custom_proxy_routes_request_through_proxy` (proxy nhận absolute-form URI), `custom_proxy_without_scheme_defaults_to_http`, `custom_proxy_bypass_list_connects_directly` |
| 5 | Tự phát hiện (mặc định) | Đạt một phần | `auto_mode_builds_and_sends`, `settings_roundtrip_json_and_default_is_auto`. Chưa test với proxy hệ thống thật (máy đo có ProxyEnable=0; đổi registry/biến môi trường trong test làm ảnh hưởng các test khác) |
| 6 | Địa chỉ sai bị từ chối, hộp thoại còn mở, cài đặt cũ giữ nguyên | Đạt | `invalid_custom_proxy_is_rejected`, `apply_settings_validates_trims_and_reports_change`, `confirm_invalid_custom_proxy_keeps_dialog_open` |
| 7 | Lưu `settings.json`, file hỏng thì dùng mặc định | Đạt | `settings_file_roundtrip_and_tolerates_bad_json` |
| 8 | Đổi proxy khi worker đang chạy → request kế tiếp dùng proxy mới | Đạt | `worker::tests::set_proxy_applies_to_next_request` |

Cách test proxy không cần internet: mock server `testkit` đóng vai proxy HTTP. Đích
`http://127.0.0.1:1` không kết nối được, nên request chỉ thành công khi đi qua proxy. Route
`/inspect` trả về `uri` dạng `http://127.0.0.1:1/inspect`, chứng minh request đã đi qua proxy.

## Số đo

So với lần verify cuối của dev (report 007b, nhánh `claude/20261201-to-mau-bien`):

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| `rt.exe` | 2.15 MB | 2.16 MB | 3 MB |
| `rt` RAM đỉnh | 7.69 MB | 7.69 MB | 12 MB |
| `rest-tool.exe` | 6.32 MB | 6.36 MB (+0.6%) | 8 MB |
| GUI WS đỉnh (rảnh / 1.000 req / gửi) | 124.5 / 119.5 / 116.4 MB | 119.7 / 118.6 / 123.5 MB | 130 MB |
| GUI Private (rảnh / 1.000 req / gửi) | 110.1 / 110.5 / 110.0 MB | 79.2 / 52.2 / 110.5 MB | 125 MB |

- WS đỉnh ở kịch bản "gửi" tăng 6%. Private bytes của cùng kịch bản gần như giữ nguyên
  (110.0 → 110.5 MB), còn hai kịch bản kia giảm.
  - Các report trước đã ghi nhận số WS dao động ±15 MB giữa các lần đo, phần lớn do driver OpenGL.
  - Code mới thêm mỗi request: một lần so sánh `ProxySettings`. Thêm một lần đọc registry khi tạo
    client, và chỉ chạy một lần.
  - Không có bản sao dữ liệu lớn nào. Nếu cần giảm: đo lại nhiều lần để tách nhiễu trước khi kết luận.
- Binary rt tăng 0.01 MB do module `proxy.rs`. CLI không bật `system-proxy`.
- `rest-tool.exe` tăng 0.04 MB do `windows-registry` (feature `system-proxy`) và code hộp thoại.

## Dependency mới (và lý do)

- Feature `reqwest/system-proxy` (chỉ GUI) kéo theo `windows-registry`, `windows-result` và
  `windows-strings` trên Windows; trên macOS là `system-configuration(-sys)`. Cargo.lock thêm 5 crate.
  - Tác dụng: Auto đọc đúng Internet Settings (ProxyEnable/ProxyServer/ProxyOverride) giống trình duyệt.
  - Có thể tự đọc registry bằng `windows-sys`, nhưng phải tự viết parser ProxyServer/ProxyOverride
    và phần macOS. Ba crate trên đều nhỏ: binary chỉ tăng 0.04 MB.
- `testkit` là dev-dependency của `crates/app`, dùng cho test worker.
- Bật feature `derive` cho `serde` trong app. Feature này đã được bật sẵn qua core nên không thêm gì.

## Rủi ro / việc còn lại

- Chưa hỗ trợ proxy SOCKS (cần thêm feature `socks` của reqwest), PAC/WPAD và cờ `--proxy` cho CLI.
- Chế độ Auto chưa được thử với proxy hệ thống đang bật. Client đọc cấu hình khi được tạo, nên đổi
  proxy hệ thống trong lúc app đang chạy thì phải đổi chế độ hoặc mở lại app.
- `settings.json` lưu user:pass của proxy (nếu có) ở dạng chữ thường trong thư mục cấu hình của người dùng.

## Gợi ý mô tả PR

**Thêm Cài đặt: proxy Tắt / Tuỳ chỉnh / Tự phát hiện**

## Yêu cầu

Thêm tính năng setting: icon setting, hộp thoại setting, trước hết có proxy: off, custom, auto-detect.

## Đã làm

- Nút bánh răng ở góc phải thanh trên cùng (tự vẽ, không thêm font) → hộp thoại "Cài đặt".
- Proxy: Tắt (bỏ qua mọi proxy), Tuỳ chỉnh (địa chỉ, có thể kèm user:pass, và danh sách bỏ qua),
  Tự phát hiện (mặc định; đọc biến môi trường và proxy hệ thống Windows/macOS).
- Lưu ở `settings.json`; đổi proxy có hiệu lực từ request kế tiếp.
- Core: `ProxySettings`, `HttpClient::with_proxy`. CLI không đổi hành vi.

## Kiểm tra

- [x] `scripts/verify.ps1` PASS (151 test)
- [x] Ảnh chụp hộp thoại ở giao diện sáng và tối

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| rest-tool.exe | 6.32 MB | 6.36 MB | 8 MB |
| rt.exe | 2.15 MB | 2.16 MB | 3 MB |
| GUI Private (gửi) | 110.0 MB | 110.5 MB | 125 MB |

## Rủi ro / còn lại

- Chưa có SOCKS, PAC và `--proxy` cho CLI.

## Cách tự thử

```powershell
git fetch origin
git switch claude/20261201-cai-dat-proxy
cargo run --release -p rest-tool
```

## Output verify

```text
binary rt     : 2.16 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.69 MB (ngân sách 12 MB, 28 mẫu)
5000 request, trung bình 0.08 ms/request
Trong ngân sách.
==> bench-gui

scenario  ws_mb ws_peak_mb priv_mb samples
--------  ----- ---------- ------- -------
idle      96.70     119.70   79.20      76
big       68.40     118.60   52.20      80
sent     123.50     123.50  110.50      82


binary rest-tool: 6.36 MB (ngân sách 8 MB)
GUI trong ngân sách.


step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    7.20
test      True   37.00
bench     True   34.90
bench-gui True   99.80


VERIFY: PASS
```

Lần verify đầu tiên FAIL ở bước `fmt` (chưa chạy `cargo fmt`). Đã chạy `cargo fmt --all` rồi
verify lại và được PASS như output trên.
