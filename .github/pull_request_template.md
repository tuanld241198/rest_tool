## Yêu cầu

<!-- Người dùng yêu cầu gì (trích ngắn) -->

## Đã làm

-

## Kiểm tra

- [ ] `scripts/verify.ps1` PASS (fmt, clippy, test, bench)
- [ ] Đã thử trên app thật / ảnh chụp (nếu đổi giao diện)

```text
(phần cuối output verify)
```

## RAM / kích thước

| Chỉ số | Trước | Sau | Ngân sách |
|--------|-------|-----|-----------|

## Rủi ro / còn lại

## Cách tự thử

```powershell
git fetch origin
git switch <nhánh>
cargo run --release -p rest-tool
```
