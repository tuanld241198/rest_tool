<#
  PostToolUse hook (Write|Edit): ghi mỗi lần Claude sửa file vào work/edits.log.
  Hook tự ghi nên không tốn token. Không bao giờ chặn tool (luôn exit 0).
  Định dạng mỗi dòng: thời gian<TAB>tool<TAB>đường dẫn tương đối
#>
$ErrorActionPreference = 'SilentlyContinue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
try {
    $p = [Console]::In.ReadToEnd() | ConvertFrom-Json
    $file = $p.tool_input.file_path
    if (-not $file) { exit 0 }
    $full = [IO.Path]::GetFullPath($file)
    $rel = if ($full.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) {
        $full.Substring($root.Length).TrimStart('\', '/') -replace '\\', '/'
    } else { $full }
    # Sửa chính các file nhật ký thì không cần ghi lại.
    if ($rel -like 'work/*') { exit 0 }

    $log = Join-Path $root 'work/edits.log'
    Add-Content -Path $log -Value ("{0}`t{1}`t{2}" -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $p.tool_name, $rel)

    # Giữ file nhỏ: quá 2000 dòng thì chỉ giữ 1000 dòng cuối.
    $lines = Get-Content $log
    if ($lines.Count -gt 2000) { $lines | Select-Object -Last 1000 | Set-Content $log }
} catch { }
exit 0
