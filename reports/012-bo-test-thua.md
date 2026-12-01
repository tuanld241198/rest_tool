# 012 — Không chạy lại test khi logic code không đổi

- Ngày: 2026-12-02
- Kết quả verify: **PASS** (chạy đủ một lần; lần sau tự bỏ qua vì code không đổi)
- Nhánh: `claude/20261202-bo-test-thua`

## Phân tích CodeGraph (trước khi code)

Không đụng code Rust (chỉ script PowerShell, hook, tài liệu, skill).

## Vì sao test bị chạy lại nhiều

1. Hook Stop so **thời gian sửa file** với dấu `target/.verify-pass`. `git switch` (pull dev, tạo nhánh,
   release) ghi lại file nên hook tưởng code đổi và chạy `verify -Quick` dù nội dung giống hệt.
2. `needs-verify.ps1` coi mọi file ngoài tài liệu là logic (`scripts/release.ps1`, `installer/*.iss`,
   `.gitignore`, ...) nên bắt chạy test Rust.
3. Claude tự chạy thừa: `verify -Quick` rồi `verify` đầy đủ trên cùng code; `release.ps1` verify lại
   đúng code đã verify trên dev.

## Đã làm

- `scripts/logic-hash.ps1` (mới): hash nội dung các file logic trong cây làm việc (kể cả chưa commit)
  bằng `git hash-object`. Danh sách file logic (`-ListPaths`): `crates/`, `Cargo.toml`, `Cargo.lock`,
  `.cargo`, `rust-toolchain*`, `clippy.toml`, `rustfmt.toml`, `verify.ps1`, `bench-*.ps1`, `budgets.json`.
- `scripts/verify.ps1`: PASS thì lưu `{hash, time, summary}` vào `target/.verify-pass-full|quick`. Lần sau
  hash giống → in lại kết quả cũ, `VERIFY: PASS`, thoát ngay. `-Quick` chấp nhận dấu của bản đủ.
  `-Force` để chạy lại. Code bị sửa trong lúc verify thì không lưu dấu.
- `scripts/needs-verify.ps1`: chỉ file trong danh sách trên là logic; thêm `KHÔNG CẦN` khi code giống hệt
  lần verify đầy đủ PASS.
- `scripts/hooks/stop-verify.ps1`: bỏ so thời gian; cho qua khi hash khớp dấu PASS hoặc không file logic
  nào khác origin/dev.
- `CLAUDE.md`, skill `/ket-thuc`: luật mới + Claude chỉ chạy verify đầy đủ **một lần** ở cuối.
- `release.ps1` không cần sửa: nó gọi `verify.ps1`, giờ tự bỏ qua khi master có đúng code đã verify.

## Kiểm chứng

| Kiểm tra | Kết quả |
|---|---|
| Verify đầy đủ lần 1 | PASS, ~155 s |
| Chạy lại ngay, code không đổi | bỏ qua, PASS, **0.6 s** |
| `verify -Quick` sau bản đủ | bỏ qua (dùng dấu bản đủ) |
| `git switch dev` rồi quay lại | hash giống hệt (CRLF/LF không ảnh hưởng: `hash-object` áp filter của git) |
| Hook Stop, không đổi gì | exit 0 sau 1.0 s, không chạy test |
| `needs-verify` trên nhánh này | 1 file logic (`verify.ps1`) nhưng đã PASS → KHÔNG CẦN |
| Thêm 1 dòng vào `crates/core/src/lib.rs` | hash đổi → `VERIFY: CẦN`; hoàn tác → hash cũ |

## Rủi ro / việc còn lại

- Dấu nằm trong `target/` (không commit): máy khác hoặc sau `cargo clean` sẽ chạy lại một lần.
- Kết quả bench lúc bỏ qua là của lần chạy trước; số chi tiết vẫn ở `target/bench/*.json`.
- Thay đổi ngoài danh sách logic mà vẫn ảnh hưởng test (ví dụ biến môi trường) sẽ không bị phát hiện;
  khi nghi ngờ dùng `-Force`.
- Không thêm dòng vào `docs/ROADMAP.md` (thay đổi quy trình, không phải task tính năng).

## Gợi ý mô tả PR

**Không chạy lại test khi logic code không đổi**

- `verify.ps1` lưu hash nội dung code khi PASS; code giống hệt → bỏ qua ngay (0.6 s thay vì ~155 s). `-Force` để chạy lại.
- `needs-verify.ps1`: chỉ code Rust/build/bước kiểm là logic; release script, installer, hook, tài liệu → không cần test.
- Hook Stop so nội dung thay vì thời gian sửa file (`git switch` không còn làm chạy lại verify).
- Luật: Claude chỉ chạy verify đầy đủ một lần ở cuối.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Output verify

```text
step        ok seconds
----        -- -------
fmt       True    0.80
clippy    True    3.40
test      True   22.70
bench     True   34.70
bench-gui True   93.80

VERIFY: PASS

(lần 2)
Code giống hệt lần verify full PASS lúc 2026-12-02 00:09: bỏ qua (chạy lại: -Force).
VERIFY: PASS
```
