# Nhật ký công việc

Append-only, mới nhất ở cuối. Mỗi bước xong là một dòng:
`thời gian | task | bước | đã làm gì (file chính) | verify | commit`

2026-11-30 10:30 | 001 | khung dự án | workspace core/cli/testkit, verify.ps1, hook Stop, CI | full PASS | 9bdf04d
2026-11-30 10:40 | - | hook Stop | bật hook trong .claude/settings.json | - | e79005c
2026-11-30 10:50 | - | CodeGraph | cài CLI, index dự án, skill /codegraph-update | - | f38f262
2026-11-30 10:55 | - | CodeGraph | bỏ MCP + prompt hook, thêm scripts/codegraph-sync.ps1 (ngưỡng 200 dòng / 5 file) | - | (chưa commit)
2026-11-30 11:00 | - | nhật ký | work/CURRENT.md + JOURNAL.md, hook SessionStart/PostToolUse/Stop, skill /resume-work | giả lập sự cố OK | 744b103
2026-11-30 11:15 | 002 | tài liệu | ADR 0002 egui, ADR 0003 collection 1 file, task 002-004, ROADMAP | - | -
2026-11-30 11:25 | 002 | curl core | core/src/curl.rs to_curl + parse_curl (bash, cmd), testkit /inspect, 18 test gồm curl thật | test PASS | -
2026-11-30 11:35 | 002 | curl cli | rt to-curl, rt from-curl + 4 test | full PASS (1.8 MB, 7.98 MB RAM) | fccdd5b
2026-11-30 11:50 | - | RAM-first | CLAUDE.md: mục "Ưu tiên số 1: RAM" theo yêu cầu người dùng | - | -
2026-11-30 12:05 | 003 | collection core | core/src/collection.rs + 11 test (1000 req = 384 KB, 65 ms) | test PASS | -
2026-11-30 12:15 | 003 | rt col | cli/src/col.rs 9 lệnh + 2 test e2e; siết ngân sách 3 MB / 12 MB | full PASS (1.98 MB, ~8 MB RAM) | 27838b8
2026-11-30 12:45 | 004 | app core | crates/app: state.rs (11 test), worker.rs lười, ui.rs, config.rs | test PASS | -
2026-11-30 12:55 | 004 | font | phát hiện font egui thiếu chữ Việt → fonts.rs nạp font hệ thống (verdana trước), 3 test | test PASS | -
2026-11-30 13:10 | 004 | RAM GUI | bench-gui.ps1; glow ~105 MB (driver AMD 60 MB); wgpu thử 316-339 MB → gỡ; ngân sách GUI 8/130/125 | - | -
2026-11-30 13:20 | 004 | nhìn UI | chụp cửa sổ thật; sửa thanh trên (nút bị đẩy ra ngoài) + panel response quá thấp | full PASS, 70 test | c3d3b59
2026-11-30 22:20 | 004b | giao diện sáng | theme.rs (sáng mặc định, nút sáng/tối), hàng request tự vẽ, nút Gửi màu nhấn, pill status, status bar; sửa ô header bị co (Grid) và vạch đen (clear_color) | quick PASS 73 test, bench OK | 726b19e
2026-11-30 22:55 | 004c | Ctrl+F | tìm trong response body: tô sáng, n/m, Enter/Shift+Enter, Aa, Esc, tự cuộn; find_matches không nhân đôi body; 5 test | quick PASS 78 test, bench OK | 8c911be
2026-11-30 23:40 | - | git | Claude chỉ làm trên nhánh: hook reference-transaction + pre-push chặn main/master khi có CLAUDECODE; chuyển sang dev; thử đủ ca trong bản clone tạm | - | 31528ed
2026-12-01 00:10 | - | quy trình PR | mỗi yêu cầu một nhánh claude/... từ origin/dev, xong thì PR vào dev; hook chặn thêm dev; skill /bat-dau, /tao-pr; mẫu PR | thử hook trong clone tạm OK | PR #1 (merged 878feb0)
2026-12-01 01:00 | 004d | JSON | nhánh claude/20261201-json-dep-mau-key: json.rs (tokenize/pretty giữ thứ tự key), tự định dạng body (dán/rời ô/curl/mở request/nút), tô màu JSON response + body; sửa lỗi Value sắp key ABC; 13 test | full PASS 91 test | c3f39b0 (PR #2 đóng, không merge)
2026-12-01 01:45 | - | pull dev trước | nhánh claude/20261201-pull-dev-truoc: /bat-dau pull --ff-only dev rồi tách nhánh; hook cho phép dev tiến lên đúng origin/dev, còn lại vẫn chặn; /tao-pr ưu tiên gh | thử hook clone tạm OK | be8f1c8
2026-12-01 02:00 | - | CodeGraph + bỏ tạo PR | cùng nhánh: /bat-dau bắt buộc CodeGraph (ghi CURRENT.md); /tao-pr → /ket-thuc (verify, report, commit, push; KHÔNG tạo PR, người dùng tự tạo); CLAUDE.md | - | PR #3 (merged 475d84f)
2026-12-01 02:10 | 004d | CodeGraph bổ sung | report 004d: phân tích impact/callers cho các symbol đã sửa; ghi hạn chế của affected/impact | - | 94da8e3
2026-12-01 02:30 | 004d | gỡ xung đột | merge origin/dev (475d84f) vào nhánh JSON; xung đột chỉ ở work/CURRENT.md, work/JOURNAL.md; lần đầu lỡ commit còn dấu xung đột trong CURRENT.md, sửa ở 367b68b | full PASS 91 test, merge-tree vào dev sạch | a6aeac5 (PR #4 merged aa7ca6d)
2026-12-01 03:00 | - | hiện nhánh + bỏ test | nhánh claude/20261201-hien-nhanh-bo-test: scripts/needs-verify.ps1 (chỉ tài liệu → KHÔNG CẦN verify), /bat-dau và /ket-thuc hiện tên nhánh, CLAUDE.md | full PASS 91 test; needs-verify 9/9 ca đúng | 8c0fd8e (PR #5 merged f0a942d)
2026-12-01 10:30 | 005 | auth + kiểu body | nhánh claude/20261201-auth-body-type: core prepare.rs (Content-Type/Authorization tự động, payload), Auth Bearer, BodyKind, FormField, multipart; curl Bearer→auth, -F; app tab Auth, chọn kiểu body, bảng form, header tự động; sửa multipart tên có dấu (RFC 2231) | full PASS 109 test | (push nhánh)
2026-12-01 11:30 | 005c | hộp thoại chọn file | nhánh claude/20261201-hop-thoai-chon-file: file_dialog.rs (GetOpenFileNameW/zenity/kdialog/osascript, luồng riêng), PickTarget/apply_pick, nút Chọn… ở dòng file multipart + Mở collection; 7 test mới gồm hộp thoại thật | full PASS 116 test | a5e969b
2026-12-01 14:00 | 007 | biến môi trường | nhánh claude/20261201-bien-moi-truong: core env.rs + Collection.environments/active_env; CLI col env, col run --env --var; GUI chọn môi trường + hộp thoại Biến; curl không thêm http:// trước {{ | full PASS 128 test | (push nhánh)
2026-12-01 15:00 | 005c | gỡ xung đột | merge origin/dev (4a479a7, biến môi trường) vào nhánh hộp thoại chọn file; xung đột state.rs (khối chọn file / curl), ui.rs (import), CURRENT.md, JOURNAL.md | xem report 005c | (push nhánh)
2026-12-01 22:45 | 007b | tô màu biến + Ctrl-hover | env::for_each_ref; app/vars.rs: tô màu + gạch chân {{biến}} ở URL/header/form/token/body, Ctrl + rê chuột → popup xem/sửa/thêm biến | full PASS 132 test; màu kiểm bằng mắt, Ctrl-hover chỉ kiểm bằng test egui | (push nhánh)
2026-12-01 23:00 | 007b | chuyển nhánh | PR #7 đã merge trước khi bắt đầu 007b nhưng chưa kiểm tra → sửa nhầm trên dev local; stash, pull dev (27869b0, có PR #8), nhánh mới claude/20261201-to-mau-bien, stash pop, gỡ xung đột ui.rs với nút Chọn… của 005c | (đang verify) | -
2026-12-01 23:30 | 007b | xong | nhánh claude/20261201-to-mau-bien: tô màu + Ctrl-hover biến, gộp với nút Chọn… (PR #8); người dùng đã thử app OK; Private Bytes GUI +1..4% so với dev 27869b0 | full PASS 139 test | (push nhánh)
2026-12-01 23:59 | 008 | xong | nhánh claude/20261201-cai-dat-proxy: ProxySettings (core), HttpClient::with_proxy, feature system-proxy chỉ cho GUI; nút bánh răng tự vẽ + hộp thoại Cài đặt, settings.json, worker đổi proxy | full PASS 151 test | (push nhánh)
- 2026-12-01 009 quy trình release: scripts/release.ps1 + installer/rest_tool.iss + skill /release; verify PASS; ISCC chưa chạy thật (chưa cài Inno Setup).
- 2026-12-01 010 giảm RAM GUI: driver GL AMD = ~98 MB cố định; trim.rs gọi K32EmptyWorkingSet sau 1 s và khi xuống nền → ws 110 → 7 MB (dùng ~29 MB); priv không đổi; verify PASS.
- 2026-12-01 010: hạ gui_ws_max_mb 130 → 40 (người dùng đồng ý); verify PASS.
- 2026-12-02 011 version lấy từ RT_VERSION lúc release; release.ps1 kiểm version tăng; xoá nhánh version-0-2-0; verify PASS.
- 2026-12-02 012 không chạy lại test khi logic không đổi: logic-hash.ps1, verify bỏ qua theo hash, needs-verify thu hẹp, hook Stop so nội dung; verify PASS 1 lần.
- 2026-12-02 013 export/import JSON/XML/Postman (core exchange, CLI col export/import, GUI Import…/Export…): verify PASS, nhánh claude/20261202-export-import
- 2026-12-02 task 014 import Yaak: exchange/yaak.rs, Format::Yaak (chỉ nhập), CLI/GUI, 7 test mới; file thật 80 request OK; verify PASS; nhánh claude/20261202-import-yaak
- 2026-12-02 015: core ws.rs + socketio.rs + testkit (tungstenite, socketioxide) + test pass; XML lưu socketio.
- 2026-12-02 015: GUI Socket.IO (worker async 1 luồng, state SioState, tab + log); test pass; chạy thật OK.
- 2026-12-02 015 XONG: Socket.IO GUI, verify PASS, report 015, push claude/20261202-socketio.
- 2026-12-02 015b: giao diện Socket.IO kiểu Postman (Arg Text/JSON, Settings, Events, Response lọc/tìm/mở rộng); test pass.
- 2026-12-02 015b: verify -Quick PASS + bench-mem/bench-gui trong ngân sách (target\preview, exe release đang mở); report 015 cập nhật.
- 2026-12-03 016 XONG: tab Params (query URL) trong GUI, verify PASS, report 016, push claude/20261203-query-params.
- 2026-12-03 016b XONG: checkbox bật/tắt param (Editor.off_params, không lưu collection như header tắt), verify PASS, push.
- 2026-12-03 016c XONG: header/param bỏ tích lưu vào collection (RequestSpec.disabled), không mất khi chuyển request; verify PASS, push.
- 2026-12-03 017 XONG: body response chỉ dựng dòng đang thấy (heap JSON 2 MB 114.66 → 7.01 MB, đỉnh 166 → 9), bench-heap.ps1, verify PASS, push claude/20261203-toi-uu-ram.
- 2026-12-03 017: merge dev (PR #25: 016b/016c) vào claude/20261203-toi-uu-ram, chỉ xung đột file nhật ký.
- 2026-12-04 018 XONG: số dòng + thu gọn khối JSON trong body response, verify PASS, push claude/20261204-json-so-dong-thu-gon.
- 2026-12-04 018b XONG: dòng body sát nhau (interact_size 28 + spacing 7 → 16 px/dòng), verify PASS, push.
- 2026-12-06 019 XONG: huỷ request HTTP đang gửi (nút Huỷ, Esc, abort trên worker; chọn request khác cũng huỷ), heap không đổi, verify PASS, push claude/20261206-huy-request.
- 2026-12-07 019: người dùng thử tay trên app thật, ổn; ghi vào report.
- 2026-12-07 020 XONG: request chạy song song khi chuyển request, giữ kết quả chờ xem (người dùng chọn, chấp nhận RAM), dấu trong cây, verify PASS, push claude/20261207-request-song-song.
- 2026-12-07 020: người dùng thử tay trên app thật, ổn; ghi vào report.
- 2026-12-07 021 XONG: thanh trên cùng chỉ còn môi trường/Biến, Mở, Lưu, ⚙; Giao diện + Import/Export/cURL vào Cài đặt; verify PASS, push claude/20261207-thanh-cong-cu.
- 2026-12-07 021: người dùng thử tay trên app thật, ổn; ghi vào report.
- 2026-12-07 022 XONG: bỏ dải tên app/collection/file và nhãn chưa lưu trên thanh trên cùng; tên collection lên đầu cột trái; verify PASS, push claude/20261207-bo-ten-thanh-tren.
- 2026-12-07 022: người dùng thử tay trên app thật, ổn; ghi vào report.
- 2026-12-09 023: state.rs giữ kết quả theo tab (parked+unseen, tabs, close_tab, MAX_TABS=10, find_requests), 6 test mới pass.
- 2026-12-09 023 XONG: giữ kết quả theo tab, thanh tab (×, tối đa 10), ô tìm theo URL; verify PASS, heap không đổi, push claude/20261209-tab-ket-qua-tim-kiem.
- 2026-12-09 023 góp ý 1: bỏ thanh trượt thanh tab, nút mũi tên (danh sách tab, đóng tất cả/khác), menu chuột phải tab; verify PASS, heap không đổi, push lại.
- 2026-12-09 024 XONG: body response xuống dòng theo khung (chỉ cuộn dọc), bôi đen tự quản lý theo byte (cuộn/kéo thanh trượt không mất, kéo ra ngoài tự cuộn, nháy đúp, Ctrl+C); verify PASS, heap json 7.69→5.24 MB, push claude/20261209-response-xuong-dong-boi-den.
- 2026-12-09 024: merge dev (có 023) vào nhánh, sửa xung đột ROADMAP/JOURNAL/CURRENT (giữ cả hai); verify PASS trên code đã gộp, push lại.
- 2026-12-09 025 XONG: dòng xuống dòng giữa chuỗi JSON giữ màu chuỗi (str_cont trong wrap_rows, json::tokenize_from); verify PASS, push claude/20261209-mau-chuoi-xuong-dong.
- 2026-12-15 task 026: Ctrl+/ comment dòng body JSON (core jsonc::strip khi gửi), nút + thanh tab; verify PASS; nhánh claude/20261215-comment-json-nut-them
- 2026-12-15 027: nhánh claude/20261215-proxy-tu-dong; người dùng chốt 3 điểm; code goes_direct + Proxy::custom, test core/cli/app qua, chuẩn bị verify.
- 2026-12-15 027 xong: VERIFY PASS, report reports/027-proxy-tu-dong.md, push nhánh claude/20261215-proxy-tu-dong.
- 2026-12-15 task 028: gợi ý biến realtime khi gõ {{ (suggest.rs, vars::show, body); verify PASS; nhánh claude/20261215-goi-y-bien
- 2026-12-21 task 030: hiển thị ảnh trong response (core giữ bytes ảnh, nhận octet-stream theo chữ ký; GUI image_view + texture); verify PASS; nhánh claude/20261221-hien-thi-anh
- 2026-12-21 task 030: người dùng chọn bật GIF/WebP (binary 7.75/8 MB); verify PASS; push lại nhánh claude/20261221-hien-thi-anh
- 2026-12-21 task 031: ô body request giãn hết chiều cao trống; verify PASS (target\preview); nhánh claude/20261221-o-body-cao
- 2026-12-23 quy trình: rút gọn CLAUDE.md (12963 → 6809 byte), chi tiết sang /bat-dau, /ket-thuc; không đổi code Rust, không cần verify; nhánh claude/20261223-gon-claude-md
