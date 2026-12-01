<#
.SYNOPSIS
  Lệnh kiểm tra duy nhất của dự án. Một task chỉ được coi là xong khi lệnh này pass.
.PARAMETER Quick
  Bỏ qua bước đo hiệu năng (dùng cho hook sau mỗi lượt làm việc).
.PARAMETER Force
  Chạy lại kể cả khi code giống hệt lần PASS trước.
.DESCRIPTION
  Người dùng yêu cầu (2026-12-02): không chạy lại test khi logic code không đổi. Khi PASS, script
  lưu hash nội dung code (scripts/logic-hash.ps1) vào target/.verify-pass-full|quick. Lần sau hash
  giống hệt thì in lại kết quả lần trước và thoát PASS ngay. Bản -Quick chấp nhận cả dấu của bản đủ.
#>
param([switch]$Quick, [switch]$Force)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$mode = if ($Quick) { 'quick' } else { 'full' }
$hash = & "$PSScriptRoot/logic-hash.ps1"
$accept = if ($Quick) { @('quick', 'full') } else { @('full') }
if (-not $Force) {
    foreach ($m in $accept) {
        $stampFile = Join-Path $root "target/.verify-pass-$m"
        if (-not (Test-Path $stampFile)) { continue }
        $stamp = Get-Content $stampFile -Raw | ConvertFrom-Json
        if ($stamp.hash -eq $hash) {
            Write-Host "Code giống hệt lần verify $m PASS lúc $($stamp.time): bỏ qua (chạy lại: -Force)."
            Write-Host $stamp.summary
            Write-Host 'VERIFY: PASS' -ForegroundColor Green
            exit 0
        }
    }
}

$cargoBin = Join-Path $HOME '.cargo/bin'
if ((Test-Path $cargoBin) -and -not ($env:PATH -split [IO.Path]::PathSeparator -contains $cargoBin)) {
    $env:PATH = $cargoBin + [IO.Path]::PathSeparator + $env:PATH
}

$steps = @(
    @{ name = 'fmt';    run = { cargo fmt --all -- --check } }
    @{ name = 'clippy'; run = { cargo clippy --workspace --all-targets --quiet -- -D warnings } }
    @{ name = 'test';   run = { cargo test --workspace --quiet } }
)
if (-not $Quick) {
    $steps += @{ name = 'bench'; run = { & "$PSScriptRoot/bench-mem.ps1" } }
    # Mở cửa sổ app vài giây để đo RAM GUI; trên CI tự in SKIPPED.
    $steps += @{ name = 'bench-gui'; run = { & "$PSScriptRoot/bench-gui.ps1" } }
}

$results = @()
$failed = $false
foreach ($s in $steps) {
    Write-Host "==> $($s.name)" -ForegroundColor Cyan
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $ok = $true
    try {
        & $s.run
        if ($LASTEXITCODE -ne 0) { $ok = $false }
    } catch {
        Write-Host $_ -ForegroundColor Red
        $ok = $false
    }
    $results += [pscustomobject]@{ step = $s.name; ok = $ok; seconds = [math]::Round($sw.Elapsed.TotalSeconds, 1) }
    if (-not $ok) { $failed = $true; break }
}

Write-Host ''
$summary = $results | Format-Table -AutoSize | Out-String
Write-Host $summary
if ($failed) {
    Write-Host 'VERIFY: FAIL' -ForegroundColor Red
    exit 1
}
Write-Host 'VERIFY: PASS' -ForegroundColor Green
New-Item -ItemType Directory -Force (Join-Path $root 'target') | Out-Null
# Hash tính lại sau khi chạy: nếu code bị sửa trong lúc verify thì dấu không khớp, lần sau chạy lại.
$after = & "$PSScriptRoot/logic-hash.ps1"
if ($after -eq $hash) {
    [ordered]@{ hash = $hash; time = (Get-Date -Format 'yyyy-MM-dd HH:mm'); summary = $summary.Trim() } |
        ConvertTo-Json | Set-Content (Join-Path $root "target/.verify-pass-$mode")
}
