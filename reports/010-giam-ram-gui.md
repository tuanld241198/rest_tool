# 010 — Đo và giảm RAM của app

- Ngày: 2026-12-01
- Kết quả verify: **PASS**
- Nhánh: `claude/20261201-toi-uu-ram`

## Phân tích CodeGraph (trước khi code)

- codegraph-sync.ps1: bỏ qua (index up to date).
- `explore "main eframe NativeOptions fonts worker tokio runtime"`: khởi động ở `crates/app/src/main.rs`,
  worker mạng tạo lười (`worker.rs`), font hệ thống nạp ở `fonts.rs`.
- `impact App` → 9 symbol trong `ui.rs` + `main.rs`; `affected crates/app/src/ui.rs` → test core/cli (không đổi).
- Quyết định: thêm module riêng `trim.rs`, chỉ gọi từ một chỗ (`App::logic`), không đụng `AppState`.

## Đo và phân tích

Máy đo: Windows 11, AMD Radeon iGPU (driver OpenGL `atio6axx.dll`) + NVIDIA RTX 3050 Ti; app chạy trên AMD.

| Thử nghiệm (cửa sổ 1100x720) | Private MB |
|---|---|
| App rest-tool, idle | 108.7 |
| Cửa sổ eframe/glow **rỗng** (không có code app) | 97.7 |
| Cửa sổ rỗng + vài label | 104.0 |
| Rỗng, cửa sổ 400x300 / tắt vsync | 97.7 / 97.7 |
| Rỗng, giới hạn font atlas 1024–8192 px | 104.0–104.9 (không đổi) |
| App, không nạp font hệ thống | 108.7 (không đổi) |
| Rỗng, `hardware_acceleration = Off` | không mở được (thiếu cấu hình GL) |
| Rỗng, wgpu DX12 / Vulkan / auto | 393 / 427 / 573 |

Kết luận: ~90% RAM của GUI là driver OpenGL, cố định, không phụ thuộc code app. wgpu tệ hơn 4–5 lần,
glow là lựa chọn đúng (ADR 0002). eframe cố định WGL nên không đổi được API GL.

Nhưng driver chỉ chạm bộ nhớ đó lúc khởi tạo. Sau `EmptyWorkingSet`: rảnh ~6 MB, dùng liên tục
(rê chuột 300 lần, cuộn 100 nấc trên collection 1.000 request) chỉ lên ~29 MB.

## Đã làm

- `crates/app/src/trim.rs`: `Trimmer` quyết định khi nào trim (1 lần sau 1 s khởi động; mỗi lần cửa sổ
  chuyển xuống nền: mất focus hoặc thu nhỏ); `trim_working_set()` gọi `K32EmptyWorkingSet` trên Windows,
  hệ khác chưa làm.
- `ui.rs` `App::logic`: gọi `Trimmer::poll` mỗi frame; trước lần trim đầu xin một frame sau 1 s.
- `crates/app/Cargo.toml`: thêm feature `Win32_System_ProcessStatus`, `Win32_System_Threading` cho `windows-sys` (đã có).

## Tiêu chí chấp nhận

| # | Tiêu chí | Trạng thái | Test / kiểm chứng |
|---|----------|-----------|-------------------|
| 1 | Số đo trước/sau | Đạt | bảng "Số đo" |
| 2 | Xác định nguồn RAM | Đạt | bảng "Đo và phân tích" (app tối giản dựng riêng để so) |
| 3 | WS rảnh giảm, app vẫn dùng được | Đạt | chạy thử app thật, bảng dưới |
| 4 | Unit test | Đạt | `trim::tests::{trims_once_after_startup_delay, trims_on_each_switch_to_background, unknown_focus_is_not_background, trim_working_set_succeeds_on_windows}` |
| 5 | Không crate mới, binary trong ngân sách | Đạt | 6.36 MB (không đổi) |

Chạy thử app thật (collection 1.000 request):

| Bước | Working set MB | Private MB |
|---|---|---|
| 0.5 s sau khi mở | 28.3 | 113.5 |
| 2 s (sau trim khởi động) | 7.2 | 113.6 |
| Rê chuột 300 lần | 29.0 | 110.6 |
| Cuộn 100 nấc | 29.1 | 110.6 |
| Thu nhỏ | 1.9 | 110.6 |
| Mở lại, dùng tiếp | 28.4 | 110.6 |

## Số đo (bench-gui, trước → sau)

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|
| idle ws_mb | 109.5 | 11.7 | 130 → 40 |
| big ws_mb | 112.8 | 7.2 | 130 → 40 |
| sent ws_mb | 110.9 | 6.9 | 130 → 40 |
| priv_mb (big/sent) | 110.3 / 109.6 | 110.3 / 109.7 | 125 |
| binary rest-tool | 6.36 MB | 6.36 MB | 8 MB |
| CLI rt đỉnh | 7.71 MB | 7.71 MB | 12 MB |

`ws_peak_mb` (84–88) là lúc khởi động, trước lần trim đầu. Số `priv_mb` của idle dao động 52–110 giữa các
lần đo (đo cả ở baseline), không phải do thay đổi này.

## Dependency mới (và lý do)

Không có. Chỉ bật thêm 2 feature của `windows-sys` đã dùng sẵn.

## Rủi ro / việc còn lại

- Private bytes (commit) không giảm: trang bị đẩy sang standby/pagefile. Task Manager (cột Memory =
  working set riêng) và RAM vật lý giảm thật; commit charge thì không.
- Lần trim đầu có thể ghi ~80 MB trang driver ra pagefile (một lần). Mở lại sau khi thu nhỏ có vài ms
  page fault mềm, không thấy giật khi thử.
- Người dùng đồng ý (2026-12-01): hạ `gui_ws_max_mb` trong `scripts/budgets.json` từ 130 xuống 40.
  Verify lại PASS: idle 6.5 / big 7.3 / sent 13.5 MB. `ws_mb` là mẫu cuối (sau trim), không phải đỉnh.
- Linux/macOS chưa trim.

## Gợi ý mô tả PR

**Giảm RAM vật lý của GUI từ ~110 MB xuống ~7 MB lúc rảnh (~29 MB khi đang dùng)**

- Đo: cửa sổ eframe/glow rỗng đã tốn ~98 MB (driver OpenGL AMD), code app chỉ thêm ~5–10 MB; wgpu tệ hơn (393–573 MB).
- Driver chỉ dùng bộ nhớ đó lúc khởi tạo → `trim.rs` gọi `K32EmptyWorkingSet` 1 s sau khi mở và mỗi khi app xuống nền.
- Không thêm crate; binary không đổi; verify PASS.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Output verify

```text
binary rt     : 2.16 MB (ngân sách 3 MB)
RAM đỉnh rt   : 7.71 MB (ngân sách 12 MB, 30 mẫu)
5000 request, trung bình 0.086 ms/request
Trong ngân sách.
==> bench-gui

scenario ws_mb ws_peak_mb priv_mb samples
-------- ----- ---------- ------- -------
idle     11.70      84.60   69.80      80
big       7.20      87.90  110.30      77
sent      6.90      55.60  109.70      78

binary rest-tool: 6.36 MB (ngân sách 8 MB)
GUI trong ngân sách.

step        ok seconds
----        -- -------
fmt       True    0.40
clippy    True    0.90
test      True   10.40
bench     True    1.20
bench-gui True   89.10

VERIFY: PASS
```
