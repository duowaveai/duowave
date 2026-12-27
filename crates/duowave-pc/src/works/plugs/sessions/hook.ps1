# Tells DuoWave on this computer what the session does, and prints its answer. Without DuoWave it says nothing.
param([int]$Seconds = 5)
$utf8 = New-Object System.Text.UTF8Encoding $false
[Console]::InputEncoding = $utf8; [Console]::OutputEncoding = $utf8; $OutputEncoding = $utf8
$body = [Console]::In.ReadToEnd()
$body | curl.exe -sf -m $Seconds -K (Join-Path $PSScriptRoot 'hook.conf') --data-binary '@-' 2>$null
exit 0
