<#
.SYNOPSIS
  Đo heap do code app (và egui) cấp phát, tách khỏi RAM của driver OpenGL.
.DESCRIPTION
  Build rest-tool với feature `heap-stats` (bộ đếm cấp phát, bản phát hành không có) vào
  target\heap, chạy các tình huống như bench-gui và in heap lúc tự đóng (heap_mb) và heap đỉnh
  (peak_mb). Không nằm trong verify: dùng khi tìm chỗ tốn RAM (xem reports/017).
    idle : collection rỗng
    big  : collection 1.000 request
    json : nhận response JSON 2 MB
#>
param([int]$Ms = 4000)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$exe = if ($IsWindows) { '.exe' } else { '' }

$env:CARGO_TARGET_DIR = Join-Path $root 'target/heap'
cargo build --release -p rest-tool --features heap-stats --quiet
if ($LASTEXITCODE -ne 0) { throw 'build rest-tool (heap-stats) thất bại' }
cargo build --release -p testkit --bins --quiet
if ($LASTEXITCODE -ne 0) { throw 'build mock-server thất bại' }
$app = Join-Path $env:CARGO_TARGET_DIR "release/rest-tool$exe"
$mockPath = Join-Path $env:CARGO_TARGET_DIR "release/mock-server$exe"

$work = Join-Path $root 'target/bench/heap'
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

$items = foreach ($f in 0..49) {
    $reqs = foreach ($r in 0..19) {
        [ordered]@{ type = 'request'; id = 1000 + $f * 20 + $r; name = "Request $r"; method = 'GET'
            url = "https://api.example.com/v1/items/$f/$r"; headers = @(@{ name = 'Accept'; value = 'application/json' })
            body = $null; timeout_ms = $null }
    }
    [ordered]@{ type = 'folder'; id = $f + 1; name = "Folder $f"; items = @($reqs) }
}
$bigFile = Join-Path $work 'big.json'
[ordered]@{ version = 1; name = 'Lớn'; items = @($items) } | ConvertTo-Json -Depth 10 | Set-Content $bigFile -Encoding utf8

function Measure-Heap([string]$name, [string]$collection, [hashtable]$extraEnv) {
    $cfg = Join-Path $work "cfg-$name"
    New-Item -ItemType Directory -Force $cfg | Out-Null
    $out = Join-Path $work "$name.txt"
    $psi = [System.Diagnostics.ProcessStartInfo]::new($app)
    $psi.ArgumentList.Add($collection)
    $psi.UseShellExecute = $false
    $psi.Environment['RT_GUI_AUTOQUIT_MS'] = "$Ms"
    $psi.Environment['RT_HEAP_STATS'] = $out
    $psi.Environment['APPDATA'] = $cfg
    $psi.Environment['XDG_CONFIG_HOME'] = $cfg
    foreach ($k in $extraEnv.Keys) { $psi.Environment[$k] = $extraEnv[$k] }
    $p = [System.Diagnostics.Process]::Start($psi)
    if (-not $p.WaitForExit(20000)) { $p.Kill(); throw "${name}: app không tự đóng" }
    if (-not (Test-Path $out)) { throw "${name}: không có số đo heap" }
    $v = (Get-Content $out -TotalCount 1) -split ' '
    [pscustomobject]@{
        scenario = $name
        heap_mb  = [math]::Round([double]$v[0] / 1MB, 2)
        peak_mb  = [math]::Round([double]$v[1] / 1MB, 2)
        allocs   = [long]$v[2]
    }
}

$mockOut = Join-Path $work 'mock-addr.txt'
$mock = Start-Process $mockPath -PassThru -NoNewWindow -RedirectStandardOutput $mockOut
try {
    $addr = $null
    for ($i = 0; $i -lt 100 -and -not $addr; $i++) {
        Start-Sleep -Milliseconds 50
        if (Test-Path $mockOut) { $addr = Get-Content $mockOut -TotalCount 1 }
    }
    if (-not $addr) { throw 'mock server không khởi động' }
    $results = @(
        Measure-Heap 'idle' (Join-Path $work 'empty.json') @{}
        Measure-Heap 'big' $bigFile @{}
        Measure-Heap 'json' (Join-Path $work 'empty2.json') @{ RT_GUI_SEND_URL = "http://$addr/json/2048" }
    )
} finally {
    if ($mock -and -not $mock.HasExited) { Stop-Process -Id $mock.Id -Force }
}
$results | Format-Table -AutoSize | Out-String | Write-Host
