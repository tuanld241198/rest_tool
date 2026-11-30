<#
  Hàm dùng chung cho các hook nhật ký công việc. Dot-source file này: . "$PSScriptRoot/worklog.ps1"
#>
$WorkRoot = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$CurrentFile = Join-Path $WorkRoot 'work/CURRENT.md'
$EditsLog = Join-Path $WorkRoot 'work/edits.log'

function Get-WorkStatus {
    if (-not (Test-Path $CurrentFile)) { return 'missing' }
    $m = Select-String -Path $CurrentFile -Pattern '^- Trạng thái:\s*(\S+)' | Select-Object -First 1
    if ($m) { return $m.Matches[0].Groups[1].Value } else { return 'unknown' }
}

# Những file Claude đã sửa SAU lần cập nhật CURRENT.md gần nhất. Nếu phiên bị ngắt,
# đây là phần việc có thể đang làm dở.
function Get-EditsSinceCheckpoint {
    if (-not (Test-Path $EditsLog) -or -not (Test-Path $CurrentFile)) { return @() }
    $since = (Get-Item $CurrentFile).LastWriteTime
    $result = [ordered]@{}
    foreach ($line in Get-Content $EditsLog) {
        $parts = $line -split "`t"
        if ($parts.Count -lt 3) { continue }
        $t = [datetime]::MinValue
        if ([datetime]::TryParseExact($parts[0], 'yyyy-MM-dd HH:mm:ss', $null, 'None', [ref]$t) -and $t -gt $since) {
            $result[$parts[2]] = $parts[0]
        }
    }
    return @($result.GetEnumerator() | ForEach-Object { "$($_.Value)  $($_.Key)" })
}
