# Waits for your words to this session sent through DuoWave: they wake it when its turn is over. It ends with the
# session, and asks nobody while DuoWave is not running.
$utf8 = New-Object System.Text.UTF8Encoding $false
[Console]::InputEncoding = $utf8; [Console]::OutputEncoding = $utf8; $OutputEncoding = $utf8
$body = [Console]::In.ReadToEnd()
$parent = (Get-CimInstance Win32_Process -Filter "ProcessId=$PID").ParentProcessId
while (Get-Process -Id $parent -ErrorAction SilentlyContinue) {
  $words = ($body | curl.exe -sf -m 600 -K (Join-Path $PSScriptRoot 'wait.conf') --data-binary '@-' 2>$null) -join "`n"
  if ($LASTEXITCODE -eq 0) {
    if ($words -eq 'again') { continue }
    if (-not $words) { exit 0 }
    [Console]::Error.WriteLine($words)
    exit 2
  }
  if ($LASTEXITCODE -eq 22) { exit 0 }
  Start-Sleep -Seconds 15
}
exit 0
