<#
.SYNOPSIS
  Quyết định có cần chạy verify (test, bench) không, dựa trên các file đã thay đổi so với dev.
.DESCRIPTION
  Người dùng yêu cầu (2026-12-01, siết lại 2026-12-02): không chạy lại test khi logic code không đổi,
  trừ khi người dùng yêu cầu. Script này quyết định thay cho việc tự phán đoán.

  "Logic" = danh sách trong scripts/logic-hash.ps1 (-ListPaths): crates/, Cargo.toml, Cargo.lock,
  cấu hình rustc/clippy/fmt, và chính các bước kiểm (verify.ps1, bench-*.ps1, budgets.json).
  Mọi file khác (tài liệu, report, skill, release.ps1, installer/, hook, .gitignore, ...) không
  cần chạy test Rust; script/hook đổi thì kiểm riêng bằng cách hợp lý (xem skill /ket-thuc).

  KHÔNG CẦN khi: không file logic nào đổi so với $Base, HOẶC nội dung code giống hệt lần verify
  đầy đủ PASS gần nhất (target/.verify-pass-full).
  Dòng cuối là `VERIFY: CẦN` hoặc `VERIFY: KHÔNG CẦN`. Mã thoát luôn là 0.
.PARAMETER Base
  Nhánh gốc để so (mặc định origin/dev).
#>
param([string]$Base = 'origin/dev')

$ErrorActionPreference = 'Stop'
# In tiếng Việt đúng dù được gọi từ shell khác (bash, CI).
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$OutputEncoding = [Console]::OutputEncoding
Set-Location (Split-Path $PSScriptRoot -Parent)

$files = @(
    git diff --name-only "$Base...HEAD"
    git diff --name-only HEAD
    git ls-files --others --exclude-standard
) | Where-Object { $_ } | Sort-Object -Unique

if ($files.Count -eq 0) {
    Write-Output "Không có file nào thay đổi so với $Base."
    Write-Output 'VERIFY: KHÔNG CẦN'
    exit 0
}

$logicPaths = @(& "$PSScriptRoot/logic-hash.ps1" -ListPaths)
function Test-Logic([string]$f) {
    foreach ($p in $logicPaths) { if ($f -eq $p -or $f.StartsWith("$p/")) { return $true } }
    return $false
}

$logic = @($files | Where-Object { Test-Logic $_ })
foreach ($f in $files) {
    $tag = if (Test-Logic $f) { 'LOGIC  ' } else { 'không   ' }
    Write-Output ("  [{0}] {1}" -f $tag, $f)
}
if ($logic.Count -eq 0) {
    Write-Output 'Không đổi code Rust, cấu hình build hay bước kiểm.'
    Write-Output 'VERIFY: KHÔNG CẦN'
    exit 0
}

$stampFile = 'target/.verify-pass-full'
if (Test-Path $stampFile) {
    $stamp = Get-Content $stampFile -Raw | ConvertFrom-Json
    if ($stamp.hash -eq (& "$PSScriptRoot/logic-hash.ps1")) {
        Write-Output ("{0} file logic đổi, nhưng code giống hệt lần verify đầy đủ PASS lúc {1}." -f $logic.Count, $stamp.time)
        Write-Output 'VERIFY: KHÔNG CẦN'
        exit 0
    }
}
Write-Output ("{0} file logic đổi, chưa verify với code này." -f $logic.Count)
Write-Output 'VERIFY: CẦN'
exit 0
