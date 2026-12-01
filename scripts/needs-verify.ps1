<#
.SYNOPSIS
  Quyết định có cần chạy verify (test, bench) không, dựa trên các file đã thay đổi so với dev.
.DESCRIPTION
  Người dùng yêu cầu (2026-12-01): thay đổi không ảnh hưởng logic code thì không chạy lại test,
  trừ khi người dùng yêu cầu. Script này quyết định thay cho việc tự phán đoán, để lần nào cũng
  theo cùng một luật.

  Tính các file: đã commit trên nhánh so với điểm tách từ $Base, chưa commit, và file mới chưa track.
  KHÔNG cần verify khi MỌI file đổi đều thuộc nhóm tài liệu/nhật ký:
    *.md, docs/, reports/, work/, .claude/skills/, .github/pull_request_template.md
  Còn lại (crates/, Cargo.toml, Cargo.lock, scripts/, .github/workflows/, .claude/settings.json,
  .gitignore, ...) thì CẦN verify.

  In ra danh sách file và dòng cuối cùng là `VERIFY: CẦN` hoặc `VERIFY: KHÔNG CẦN`.
  Mã thoát luôn là 0 (đây là thông tin, không phải lỗi).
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

$noLogic = '(\.md$)|(^docs/)|(^reports/)|(^work/)|(^\.claude/skills/)|(^\.github/pull_request_template\.md$)'

if ($files.Count -eq 0) {
    Write-Output "Không có file nào thay đổi so với $Base."
    Write-Output 'VERIFY: KHÔNG CẦN'
    exit 0
}

$logic = @($files | Where-Object { $_ -notmatch $noLogic })
foreach ($f in $files) {
    $tag = if ($f -match $noLogic) { 'tài liệu' } else { 'LOGIC  ' }
    Write-Output ("  [{0}] {1}" -f $tag, $f)
}
if ($logic.Count -gt 0) {
    Write-Output ("{0} file ảnh hưởng logic/công cụ." -f $logic.Count)
    Write-Output 'VERIFY: CẦN'
} else {
    Write-Output 'Chỉ đổi tài liệu/nhật ký/report/skill.'
    Write-Output 'VERIFY: KHÔNG CẦN'
}
exit 0
