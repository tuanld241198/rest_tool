<#
  Stop hook của Claude Code: chặn Claude kết thúc lượt khi code Rust đã đổi
  mà `verify.ps1 -Quick` (fmt + clippy + test) chưa pass.

  - Nội dung code giống hệt lần verify pass gần nhất, hoặc không khác origin/dev → cho qua ngay.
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

# So theo NỘI DUNG (không theo thời gian sửa file: `git switch` đổi thời gian dù code giống hệt).
# 1. Code giống hệt lần verify PASS gần nhất → cho qua.
$hash = & pwsh -NoProfile -File (Join-Path $root 'scripts/logic-hash.ps1')
foreach ($m in 'quick', 'full') {
    $f = Join-Path $root "target/.verify-pass-$m"
    if ((Test-Path $f) -and ((Get-Content $f -Raw | ConvertFrom-Json).hash -eq $hash)) { exit 0 }
}
# 2. Không có file logic nào khác origin/dev (đã commit, chưa commit, file mới) → không có gì để kiểm.
$paths = @(& pwsh -NoProfile -File (Join-Path $root 'scripts/logic-hash.ps1') -ListPaths)
$changed = @(
    git diff --name-only origin/dev...HEAD -- @paths 2>$null
    git diff --name-only HEAD -- @paths 2>$null
    git ls-files --others --exclude-standard -- @paths 2>$null
) | Where-Object { $_ }
if ($changed.Count -eq 0) { exit 0 }

$out = & pwsh -NoProfile -File (Join-Path $root 'scripts/verify.ps1') -Quick *>&1 | Out-String
if ($LASTEXITCODE -eq 0) { exit 0 }

$tail = ($out -split "`r?`n" | Select-Object -Last 60) -join "`n"
[Console]::Error.WriteLine("Code Rust đã thay đổi nhưng scripts/verify.ps1 -Quick FAIL. Sửa cho pass rồi mới kết thúc.`n$tail")
exit 2
