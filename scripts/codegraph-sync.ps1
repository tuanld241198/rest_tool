<#
.SYNOPSIS
  Chỉ cập nhật index CodeGraph khi code đã khác lần sync trước đủ nhiều.
.DESCRIPTION
  Mỗi lần sync, script chụp lại trạng thái các file code (theo "paths" trong
  scripts/codegraph.json) thành một git tree, kể cả file chưa commit và chưa track.
  Thao tác này dùng index git tạm, không đụng tới staging area hay commit của bạn.
  Lần sau, script so tree hiện tại với tree đã lưu. Nó chỉ chạy `codegraph sync` khi
  số dòng thay đổi >= min_changed_lines hoặc số file thay đổi >= min_changed_files,
  hoặc khi chưa có mốc nào.
.PARAMETER Force
  Bỏ qua ngưỡng, luôn sync (dùng khi người dùng yêu cầu).
.PARAMETER Rebuild
  Dựng lại toàn bộ index (`codegraph index`) thay vì sync tăng dần. Ngầm hiểu là -Force.
.PARAMETER DryRun
  Chỉ báo mức thay đổi và quyết định, không chạy codegraph.
#>
param([switch]$Force, [switch]$Rebuild, [switch]$DryRun)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$cfg = Get-Content "$PSScriptRoot/codegraph.json" -Raw | ConvertFrom-Json
$stateFile = Join-Path $root '.codegraph/rest_tool-sync.json'

$cg = (Get-Command codegraph -ErrorAction SilentlyContinue).Source
if (-not $cg) {
    $fallback = Join-Path $env:LOCALAPPDATA 'codegraph/current/bin/codegraph.cmd'
    if (Test-Path $fallback) { $cg = $fallback } else { throw 'Không tìm thấy codegraph. Cài lại CodeGraph trước.' }
}
if (-not (Test-Path (Join-Path $root '.codegraph'))) {
    throw 'Dự án chưa được index. Chạy "codegraph init --yes --local-only" trước.'
}

function Get-SnapshotTree {
    # Ghi các file code hiện tại vào một index git tạm rồi lấy hash tree.
    $tmpIndex = [IO.Path]::GetTempFileName()
    $oldIndex = $env:GIT_INDEX_FILE
    try {
        $env:GIT_INDEX_FILE = $tmpIndex
        Remove-Item $tmpIndex
        git add -A -- @($cfg.paths) 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'git add vào index tạm thất bại' }
        $tree = git write-tree
        if ($LASTEXITCODE -ne 0) { throw 'git write-tree thất bại' }
        return $tree.Trim()
    } finally {
        if ($null -eq $oldIndex) { Remove-Item Env:GIT_INDEX_FILE -ErrorAction SilentlyContinue } else { $env:GIT_INDEX_FILE = $oldIndex }
        Remove-Item $tmpIndex -ErrorAction SilentlyContinue
    }
}

$current = Get-SnapshotTree
$state = if (Test-Path $stateFile) { Get-Content $stateFile -Raw | ConvertFrom-Json } else { $null }

$lines = 0; $files = 0; $reason = $null
if (-not $state) {
    $reason = 'chưa có mốc sync nào'
} elseif ($state.tree -eq $current) {
    $reason = $null
} else {
    $numstat = git diff --numstat $state.tree $current 2>$null
    if ($LASTEXITCODE -ne 0) {
        $reason = 'mốc cũ không còn trong git (đã bị dọn), sync lại'
    } else {
        foreach ($row in @($numstat)) {
            if (-not $row) { continue }
            $parts = $row -split "`t"
            $files++
            # File nhị phân hiện "-"; tính là 1 dòng cho đơn giản.
            foreach ($n in $parts[0], $parts[1]) { $lines += if ($n -eq '-') { 1 } else { [int]$n } }
        }
        if ($lines -ge $cfg.min_changed_lines) { $reason = "$lines dòng thay đổi (ngưỡng $($cfg.min_changed_lines))" }
        elseif ($files -ge $cfg.min_changed_files) { $reason = "$files file thay đổi (ngưỡng $($cfg.min_changed_files))" }
    }
}

if ($Rebuild) { $Force = $true }
if ($Force -and -not $reason) { $reason = 'được yêu cầu (-Force)' }

$since = if ($state) { $state.at } else { 'chưa bao giờ' }
Write-Host "Thay đổi kể từ lần sync trước ($since): $files file, $lines dòng."

if (-not $reason) {
    Write-Host "Dưới ngưỡng ($($cfg.min_changed_files) file / $($cfg.min_changed_lines) dòng): bỏ qua, index hiện tại vẫn dùng được."
    exit 0
}

$cmd = if ($Rebuild) { 'index' } else { 'sync' }
if ($DryRun) {
    Write-Host "Sẽ chạy 'codegraph $cmd' vì: $reason (DryRun, không chạy)."
    exit 0
}

Write-Host "Chạy 'codegraph $cmd' vì: $reason"
& $cg $cmd
if ($LASTEXITCODE -ne 0) { throw "codegraph $cmd thất bại (exit $LASTEXITCODE)" }

[ordered]@{ tree = $current; at = (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'); command = $cmd } |
    ConvertTo-Json | Set-Content $stateFile
& $cg status
