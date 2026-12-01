<#
.SYNOPSIS
  Tạo bản release: nhánh release_<version> từ master mới nhất, build và đóng gói bản cài Windows.
.DESCRIPTION
  Quy trình (người dùng yêu cầu 2026-12-01):
    1. Kiểm tra trước (không thay đổi gì): version hợp lệ, cây làm việc sạch, có Inno Setup,
       nhánh release_<version> chưa có (local lẫn origin), version lớn hơn mọi nhánh release_* đã có.
       Version KHÔNG lấy từ Cargo.toml: script đặt biến RT_VERSION lúc build (rest_tool_core::VERSION),
       nên release không cần commit nâng version.
    2. Pull master: `git fetch origin`; nếu là người dùng chạy thì cập nhật luôn master local
       (`git pull --ff-only`). Claude không được đổi master (hook chặn) nên chỉ dùng origin/master.
    3. `git switch -c release_<version> origin/master`.
    4. verify.ps1 đầy đủ (bỏ được bằng -SkipVerify), rồi `cargo build --release --locked`.
    5. Inno Setup đóng gói dist/rest-tool-<version>-setup.exe (+ .sha256).
    6. -Push: đẩy nhánh release_<version> lên origin.
  Dòng cuối: `RELEASE: OK` hoặc `RELEASE: FAIL`.
.PARAMETER Version
  Dạng X.Y.Z, lớn hơn bản release gần nhất. Thành tên nhánh, tên bản cài và version trong app.
.EXAMPLE
  pwsh -NoProfile -File scripts/release.ps1 -Version 0.1.0 -Push
#>
param(
    [Parameter(Mandatory)][string]$Version,
    [switch]$SkipVerify,
    [switch]$Push
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$OutputEncoding = [Console]::OutputEncoding
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

function Stop-Release([string]$msg) {
    Write-Output "LỖI: $msg"
    Write-Output 'RELEASE: FAIL'
    exit 1
}
function Invoke-Git {
    git @args
    if ($LASTEXITCODE -ne 0) { Stop-Release "git $($args -join ' ') thất bại (mã $LASTEXITCODE)" }
}
function Find-Iscc {
    $cmd = Get-Command iscc -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    )
    $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
}

# ---- 1. Kiểm tra trước: chưa thay đổi gì ----
if ($Version -notmatch '^\d+\.\d+\.\d+$') { Stop-Release "Version '$Version' phải có dạng X.Y.Z (ví dụ 0.1.0)." }
$branch = "release_$Version"

$dirty = git status --porcelain
if ($dirty) { Stop-Release "Cây làm việc còn thay đổi chưa commit, commit hoặc stash trước:`n$($dirty -join "`n")" }

$iscc = Find-Iscc
if (-not $iscc) {
    Stop-Release "Không tìm thấy Inno Setup 6 (ISCC.exe). Cài một lần: winget install JRSoftware.InnoSetup"
}

# Đọc kịch bản Inno ngay bây giờ: master có thể chưa có file này (quy trình release mới thêm vào dev).
$issPath = Join-Path $root 'installer\rest_tool.iss'
if (-not (Test-Path $issPath)) { Stop-Release "Thiếu $issPath" }
$issText = Get-Content $issPath -Raw -Encoding utf8

Write-Output '== Lấy code mới nhất từ origin =='
Invoke-Git fetch origin --prune

if (git rev-parse --verify -q "refs/heads/$branch") { Stop-Release "Nhánh $branch đã có ở local." }
if (git ls-remote --heads origin $branch) { Stop-Release "Nhánh $branch đã có trên origin." }

# Version mới phải lớn hơn mọi bản đã release (nhánh release_* ở local lẫn origin).
$existing = @(
    git for-each-ref --format='%(refname:short)' 'refs/heads/release_*'
    git ls-remote --heads origin 'release_*' | ForEach-Object { ($_ -split 'refs/heads/')[1] }
) | Where-Object { $_ -match '^release_(\d+\.\d+\.\d+)$' } | ForEach-Object { [version]($_ -replace '^release_', '') }
$latest = $existing | Sort-Object -Descending | Select-Object -First 1
if ($latest -and [version]$Version -le $latest) {
    Stop-Release "Version $Version không lớn hơn bản đã release gần nhất ($latest)."
}

# ---- 2–3. Pull master, tạo nhánh release ----
if (-not $env:CLAUDECODE) {
    Write-Output '== Pull master =='
    Invoke-Git switch master
    Invoke-Git pull --ff-only origin master
}
Write-Output "== Tạo nhánh $branch từ origin/master =="
Invoke-Git switch -c $branch origin/master
$commit = (git rev-parse --short HEAD)

# Version của bản build lấy từ đây (rest_tool_core::VERSION đọc lúc biên dịch), không từ Cargo.toml.
$env:RT_VERSION = $Version

# ---- 4. Verify + build ----
if ($SkipVerify) {
    Write-Output '== Bỏ qua verify (-SkipVerify) =='
} else {
    Write-Output '== verify.ps1 =='
    pwsh -NoProfile -File scripts/verify.ps1
    if ($LASTEXITCODE -ne 0) { Stop-Release "verify.ps1 FAIL trên $branch @ $commit (đang ở nhánh $branch)." }
}

Write-Output '== cargo build --release =='
cargo build --release --locked -p rest-tool -p rt
if ($LASTEXITCODE -ne 0) {
    Stop-Release "cargo build thất bại (nếu rest-tool.exe đang mở thì đóng app rồi chạy lại). Đang ở nhánh $branch."
}

# ---- 5. Đóng gói ----
$dist = Join-Path $root 'dist'
$stage = Join-Path $dist "stage-$Version"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null
foreach ($exe in 'rest-tool.exe', 'rt.exe') {
    Copy-Item (Join-Path $root "target\release\$exe") $stage
}
# Inno Setup đọc UTF-8 đúng khi file có BOM.
$issCopy = Join-Path $stage 'rest_tool.iss'
[IO.File]::WriteAllText($issCopy, $issText, [Text.UTF8Encoding]::new($true))

Write-Output '== Inno Setup =='
& $iscc /Q "/DAppVersion=$Version" "/DSourceDir=$stage" "/DOutputDir=$dist" $issCopy
if ($LASTEXITCODE -ne 0) { Stop-Release "ISCC thất bại (mã $LASTEXITCODE)." }

$setup = Join-Path $dist "rest-tool-$Version-setup.exe"
if (-not (Test-Path $setup)) { Stop-Release "Không thấy $setup sau khi đóng gói." }
$hash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -Path "$setup.sha256" -Value "$hash  rest-tool-$Version-setup.exe" -Encoding ascii
Remove-Item $stage -Recurse -Force

# ---- 6. Push ----
if ($Push) {
    Write-Output "== Push $branch =="
    Invoke-Git push -u origin $branch
}

$sizeKb = [math]::Round((Get-Item $setup).Length / 1KB)
Write-Output ''
Write-Output "Nhánh:   $branch @ $commit"
Write-Output "Bản cài: $setup ($sizeKb KB)"
Write-Output "SHA256:  $hash"
Write-Output ("Verify:  {0}" -f ($(if ($SkipVerify) { 'bỏ qua' } else { 'PASS' })))
Write-Output ("Push:    {0}" -f ($(if ($Push) { "origin/$branch" } else { 'chưa (thêm -Push)' })))
Write-Output 'RELEASE: OK'
exit 0
