<#
  Stop hook của Claude Code: chặn Claude kết thúc lượt khi code Rust đã đổi
  mà `verify.ps1 -Quick` (fmt + clippy + test) chưa pass.

  - Không có thay đổi Rust nào kể từ lần verify pass gần nhất → cho qua ngay.
  - Verify fail → in lỗi ra stderr, thoát mã 2 để Claude phải sửa tiếp.
  - Đã chặn một lần trong lượt này (stop_hook_active) → cho qua để tránh lặp vô hạn;
    khi đó CLAUDE.md bắt buộc Claude báo rõ là verify đang FAIL.
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
Set-Location $root

$payload = $null
try { $payload = [Console]::In.ReadToEnd() | ConvertFrom-Json } catch { }
if ($payload -and $payload.stop_hook_active) { exit 0 }

$stamp = Join-Path $root 'target/.verify-pass'
$sources = @(Get-ChildItem -Path (Join-Path $root 'crates') -Recurse -File -Include *.rs, Cargo.toml -ErrorAction SilentlyContinue)
$sources += @(Get-Item (Join-Path $root 'Cargo.toml'), (Join-Path $root 'Cargo.lock') -ErrorAction SilentlyContinue)
if ($sources.Count -eq 0) { exit 0 }
$newest = ($sources | Measure-Object -Property LastWriteTimeUtc -Maximum).Maximum

if ((Test-Path $stamp) -and (Get-Item $stamp).LastWriteTimeUtc -ge $newest) { exit 0 }

$out = & pwsh -NoProfile -File (Join-Path $root 'scripts/verify.ps1') -Quick *>&1 | Out-String
if ($LASTEXITCODE -eq 0) { exit 0 }

$tail = ($out -split "`r?`n" | Select-Object -Last 60) -join "`n"
[Console]::Error.WriteLine("Code Rust đã thay đổi nhưng scripts/verify.ps1 -Quick FAIL. Sửa cho pass rồi mới kết thúc.`n$tail")
exit 2
