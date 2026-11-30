<#
.SYNOPSIS
  Lệnh kiểm tra duy nhất của dự án. Một task chỉ được coi là xong khi lệnh này pass.
.PARAMETER Quick
  Bỏ qua bước đo hiệu năng (dùng cho hook sau mỗi lượt làm việc).
#>
param([switch]$Quick)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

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
$results | Format-Table -AutoSize | Out-String | Write-Host
if ($failed) {
    Write-Host 'VERIFY: FAIL' -ForegroundColor Red
    exit 1
}
Write-Host 'VERIFY: PASS' -ForegroundColor Green
New-Item -ItemType Directory -Force (Join-Path $root 'target') | Out-Null
Set-Content (Join-Path $root 'target/.verify-pass') (Get-Date -Format o)
