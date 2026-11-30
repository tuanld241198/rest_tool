<#
  Stop hook: khi đang có task (CURRENT.md không phải idle) mà Claude đã sửa file sau lần
  cập nhật CURRENT.md cuối, chặn kết thúc lượt một lần để Claude ghi lại tiến độ.
  Nhờ vậy nếu phiên sau bị ngắt, CURRENT.md vẫn phản ánh đúng việc đã làm.
#>
$ErrorActionPreference = 'SilentlyContinue'
. "$PSScriptRoot/worklog.ps1"

$payload = $null
try { $payload = [Console]::In.ReadToEnd() | ConvertFrom-Json } catch { }
if ($payload -and $payload.stop_hook_active) { exit 0 }

if ((Get-WorkStatus) -in 'idle', 'missing') { exit 0 }
$pending = Get-EditsSinceCheckpoint
if ($pending.Count -eq 0) { exit 0 }

[Console]::Error.WriteLine(
    "Bạn đã sửa $($pending.Count) file sau lần cập nhật work/CURRENT.md cuối. " +
    "Cập nhật CURRENT.md (đánh dấu bước xong, ghi 'Bước tiếp theo', file đã đụng, verify) " +
    "và thêm một dòng vào work/JOURNAL.md cho mỗi bước đã xong, rồi mới kết thúc.")
exit 2
