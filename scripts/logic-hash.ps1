<#
.SYNOPSIS
  In ra một mã hash của NỘI DUNG những file mà verify kiểm (code Rust, cấu hình build, cách đo).
.DESCRIPTION
  Người dùng yêu cầu (2026-12-02): không chạy lại test khi logic code không đổi.
  verify.ps1 lưu hash này khi PASS; lần sau hash giống hệt thì không cần chạy lại.
  Hash tính trên nội dung file trong cây làm việc (kể cả chưa commit), không dựa vào thời gian
  sửa file, nên `git switch` qua lại giữa các nhánh có cùng code không làm verify chạy lại.

  Danh sách $LogicPaths cũng là định nghĩa "logic" mà needs-verify.ps1 dùng.
#>
param([switch]$ListPaths)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

# File ảnh hưởng kết quả verify: code + build + chính các bước kiểm/ngưỡng đo.
$LogicPaths = @(
    'crates'
    'Cargo.toml'
    'Cargo.lock'
    '.cargo'
    'rust-toolchain'
    'rust-toolchain.toml'
    'clippy.toml'
    'rustfmt.toml'
    'scripts/verify.ps1'
    'scripts/bench-mem.ps1'
    'scripts/bench-gui.ps1'
    'scripts/budgets.json'
)
if ($ListPaths) { $LogicPaths; exit 0 }

$files = @(git ls-files -co --exclude-standard -- @LogicPaths) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Sort-Object -Unique
if ($files.Count -eq 0) { Write-Output 'empty'; exit 0 }
$hashes = @($files | git hash-object --stdin-paths)
$lines = for ($i = 0; $i -lt $files.Count; $i++) { "$($hashes[$i]) $($files[$i])" }
$bytes = [Text.Encoding]::UTF8.GetBytes(($lines -join "`n"))
[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
