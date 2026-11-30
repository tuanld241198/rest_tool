<#
.SYNOPSIS
  Đo kích thước binary và RAM đỉnh của `rt`, so với scripts/budgets.json.
.DESCRIPTION
  Build bản release, chạy mock server cục bộ, gửi N request bằng `rt send --repeat N`
  và lấy mẫu RAM đỉnh (PeakWorkingSet) trong lúc chạy. Kết quả ghi vào
  target/bench/latest.json. Thoát với mã 1 nếu vượt ngân sách.
  RAM đỉnh lấy theo mẫu mỗi ~5 ms nên là giá trị xấp xỉ (có thể thấp hơn thực tế một chút).
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$cargoBin = Join-Path $HOME '.cargo/bin'
if ((Test-Path $cargoBin) -and -not ($env:PATH -split [IO.Path]::PathSeparator -contains $cargoBin)) {
    $env:PATH = $cargoBin + [IO.Path]::PathSeparator + $env:PATH
}

$budget = Get-Content "$PSScriptRoot/budgets.json" -Raw | ConvertFrom-Json
$exe = if ($IsWindows) { '.exe' } else { '' }

cargo build --release -p rt -p testkit --bins --quiet
if ($LASTEXITCODE -ne 0) { throw 'build release thất bại' }

$rtPath = Join-Path $root "target/release/rt$exe"
$mockPath = Join-Path $root "target/release/mock-server$exe"
$sizeMb = [math]::Round((Get-Item $rtPath).Length / 1MB, 2)

$outDir = Join-Path $root 'target/bench'
New-Item -ItemType Directory -Force $outDir | Out-Null
$mockOut = Join-Path $outDir 'mock-addr.txt'
Remove-Item $mockOut -ErrorAction SilentlyContinue

$mock = Start-Process $mockPath -PassThru -NoNewWindow -RedirectStandardOutput $mockOut
try {
    $addr = $null
    for ($i = 0; $i -lt 100 -and -not $addr; $i++) {
        Start-Sleep -Milliseconds 50
        if (Test-Path $mockOut) { $addr = (Get-Content $mockOut -TotalCount 1) }
    }
    if (-not $addr) { throw 'mock server không khởi động' }

    $n = [int]$budget.bench_requests
    $psi = [System.Diagnostics.ProcessStartInfo]::new($rtPath)
    foreach ($a in @('send', "http://$addr/hello", '--repeat', "$n")) { $psi.ArgumentList.Add($a) }
    $psi.RedirectStandardOutput = $true
    $psi.UseShellExecute = $false
    $p = [System.Diagnostics.Process]::Start($psi)

    $peak = 0L; $samples = 0
    while (-not $p.HasExited) {
        try {
            $p.Refresh()
            $v = $p.PeakWorkingSet64
            if ($v -gt $peak) { $peak = $v }
            $samples++
        } catch { }
        Start-Sleep -Milliseconds 5
    }
    $stdout = $p.StandardOutput.ReadToEnd()
    $p.WaitForExit()
    if ($p.ExitCode -ne 0) { throw "rt thất bại: $stdout" }
    if ($samples -eq 0) { throw 'rt kết thúc quá nhanh, không đo được RAM; tăng bench_requests' }
}
finally {
    if ($mock -and -not $mock.HasExited) { Stop-Process -Id $mock.Id -Force }
}

$summary = $stdout | ConvertFrom-Json
$peakMb = [math]::Round($peak / 1MB, 2)
$result = [ordered]@{
    rt_binary_mb       = $sizeMb
    rt_binary_max_mb   = $budget.rt_binary_max_mb
    rt_peak_ram_mb     = $peakMb
    rt_peak_ram_max_mb = $budget.rt_peak_ram_max_mb
    requests           = $n
    avg_ms             = [math]::Round($summary.avg_ms, 3)
    ram_samples        = $samples
}
$result | ConvertTo-Json | Set-Content (Join-Path $outDir 'latest.json')

Write-Host ("binary rt     : {0} MB (ngân sách {1} MB)" -f $sizeMb, $budget.rt_binary_max_mb)
Write-Host ("RAM đỉnh rt   : {0} MB (ngân sách {1} MB, {2} mẫu)" -f $peakMb, $budget.rt_peak_ram_max_mb, $samples)
Write-Host ("{0} request, trung bình {1} ms/request" -f $n, $result.avg_ms)

$over = @()
if ($sizeMb -gt $budget.rt_binary_max_mb) { $over += 'kích thước binary' }
if ($peakMb -gt $budget.rt_peak_ram_max_mb) { $over += 'RAM đỉnh' }
if ($over.Count -gt 0) {
    Write-Host "VƯỢT NGÂN SÁCH: $($over -join ', ')" -ForegroundColor Red
    exit 1
}
Write-Host 'Trong ngân sách.' -ForegroundColor Green
