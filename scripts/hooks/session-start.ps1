<#
  SessionStart hook (startup, resume, clear, compact): nạp sẵn trạng thái công việc
  vào context để Claude làm tiếp mà không phải tự đọc lại file.
  Không có task dở dang thì chỉ in một dòng để tiết kiệm token.
  Chạy tay được: pwsh -NoProfile -File scripts/hooks/session-start.ps1
#>
$ErrorActionPreference = 'SilentlyContinue'
. "$PSScriptRoot/worklog.ps1"
Set-Location $WorkRoot
$null = [Console]::In.ReadToEnd()

$status = Get-WorkStatus
if ($status -in 'idle', 'missing') {
    Write-Output '[worklog] Không có task dở dang (work/CURRENT.md: idle).'
    exit 0
}

Write-Output "[worklog] Có task đang dở (trạng thái: $status). Làm tiếp từ 'Bước tiếp theo' bên dưới."
Write-Output '[worklog] Đừng đọc lại report, JOURNAL hay toàn bộ code; chỉ mở file mà bước tiếp theo cần.'
Write-Output ''
Write-Output '--- work/CURRENT.md ---'
Get-Content $CurrentFile | Where-Object { $_.Trim() -ne '' }

$pending = Get-EditsSinceCheckpoint
if ($pending.Count -gt 0) {
    Write-Output ''
    Write-Output '--- File đã sửa SAU lần cập nhật CURRENT.md cuối (có thể đang dở, kiểm tra bằng git diff <file>) ---'
    $pending | Select-Object -Last 20
}

Write-Output ''
Write-Output '--- git status --short ---'
git status --short 2>$null | Select-Object -First 30
Write-Output '--- git log -3 ---'
git log --oneline -3 2>$null
exit 0
