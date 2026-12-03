<#
.SYNOPSIS
  Đo RAM của app GUI (rest-tool) ở 3 tình huống và so với scripts/budgets.json.
.DESCRIPTION
  Mỗi tình huống chạy app thật trong vài giây (RT_GUI_AUTOQUIT_MS tự đóng), lấy mẫu RAM mỗi ~50 ms:
    idle    : collection rỗng, chưa gửi gì
    big     : mở collection 1.000 request (50 thư mục x 20)
    sent    : gửi 1 request tới mock server lúc khởi động (tính cả luồng mạng)
    json    : nhận response JSON 2 MB viết liền (định dạng đẹp, tô màu, hiển thị 512 KB đầu)
  Số đo:
    ws_mb      : Working Set lúc ổn định (mẫu cuối) — RAM vật lý đang dùng, Task Manager hiển thị số này
    ws_peak_mb : Working Set đỉnh trong lúc chạy
    priv_mb    : Private Bytes lúc ổn định — bộ nhớ riêng của tiến trình
  Cần màn hình, nên trên CI (biến CI) script in SKIPPED và thoát 0.
  App chạy với thư mục cấu hình tạm để không đổi "collection mở gần nhất" của người dùng.
#>
param([string]$Features)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

if ($env:CI) {
    Write-Host 'bench-gui: SKIPPED (CI không có màn hình để mở cửa sổ OpenGL)' -ForegroundColor Yellow
    exit 0
}

$cargoBin = Join-Path $HOME '.cargo/bin'
if ((Test-Path $cargoBin) -and -not ($env:PATH -split [IO.Path]::PathSeparator -contains $cargoBin)) {
    $env:PATH = $cargoBin + [IO.Path]::PathSeparator + $env:PATH
}

$budget = Get-Content "$PSScriptRoot/budgets.json" -Raw | ConvertFrom-Json
$exe = if ($IsWindows) { '.exe' } else { '' }

$featArgs = if ($Features) { @('--features', $Features) } else { @() }
cargo build --release -p rest-tool -p testkit --bins --quiet @featArgs
if ($LASTEXITCODE -ne 0) { throw 'build release thất bại' }
# CARGO_TARGET_DIR cho phép đo khi bản trong target/ đang chạy (file .exe bị khóa).
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$app = Join-Path $targetDir "release/rest-tool$exe"
$mockPath = Join-Path $targetDir "release/mock-server$exe"
$sizeMb = [math]::Round((Get-Item $app).Length / 1MB, 2)

$work = Join-Path $root 'target/bench/gui'
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

# Collection 1.000 request.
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

function Measure-Gui([string]$name, [string]$collection, [hashtable]$extraEnv, [int]$ms = 5000) {
    $cfg = Join-Path $work "cfg-$name"
    New-Item -ItemType Directory -Force $cfg | Out-Null
    $psi = [System.Diagnostics.ProcessStartInfo]::new($app)
    $psi.ArgumentList.Add($collection)
    $psi.UseShellExecute = $false
    $psi.Environment['RT_GUI_AUTOQUIT_MS'] = "$ms"
    $psi.Environment['APPDATA'] = $cfg
    $psi.Environment['XDG_CONFIG_HOME'] = $cfg
    foreach ($k in $extraEnv.Keys) { $psi.Environment[$k] = $extraEnv[$k] }
    $p = [System.Diagnostics.Process]::Start($psi)
    $peak = 0L; $ws = 0L; $priv = 0L; $n = 0
    while (-not $p.HasExited) {
        try {
            $p.Refresh()
            $ws = $p.WorkingSet64; $priv = $p.PrivateMemorySize64
            if ($ws -gt $peak) { $peak = $ws }
            $n++
        } catch { }
        Start-Sleep -Milliseconds 50
    }
    if (-not $p.WaitForExit(15000)) { $p.Kill(); throw "${name}: app không tự đóng" }
    if ($p.ExitCode -ne 0) { throw "${name}: app thoát với mã $($p.ExitCode)" }
    if ($n -lt 10) { throw "${name}: quá ít mẫu ($n)" }
    [ordered]@{
        scenario   = $name
        ws_mb      = [math]::Round($ws / 1MB, 1)
        ws_peak_mb = [math]::Round($peak / 1MB, 1)
        priv_mb    = [math]::Round($priv / 1MB, 1)
        samples    = $n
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
        Measure-Gui 'idle' (Join-Path $work 'empty.json') @{}
        Measure-Gui 'big' $bigFile @{}
        Measure-Gui 'sent' (Join-Path $work 'empty2.json') @{ RT_GUI_SEND_URL = "http://$addr/hello" }
        Measure-Gui 'json' (Join-Path $work 'empty3.json') @{ RT_GUI_SEND_URL = "http://$addr/json/2048" }
    )
} finally {
    if ($mock -and -not $mock.HasExited) { Stop-Process -Id $mock.Id -Force }
}

$results | ForEach-Object { [pscustomobject]$_ } | Format-Table -AutoSize | Out-String | Write-Host
Write-Host ("binary rest-tool: {0} MB (ngân sách {1} MB)" -f $sizeMb, $budget.gui_binary_max_mb)

[ordered]@{ gui_binary_mb = $sizeMb; scenarios = $results } | ConvertTo-Json -Depth 5 |
    Set-Content (Join-Path $root 'target/bench/gui-latest.json')

$over = @()
if ($sizeMb -gt $budget.gui_binary_max_mb) { $over += "binary $sizeMb MB" }
foreach ($r in $results) {
    if ($r.ws_mb -gt $budget.gui_ws_max_mb) { $over += "$($r.scenario): working set $($r.ws_mb) MB" }
    if ($r.priv_mb -gt $budget.gui_private_max_mb) { $over += "$($r.scenario): private $($r.priv_mb) MB" }
}
if ($over.Count -gt 0) {
    Write-Host "VƯỢT NGÂN SÁCH GUI: $($over -join '; ')" -ForegroundColor Red
    exit 1
}
Write-Host 'GUI trong ngân sách.' -ForegroundColor Green
