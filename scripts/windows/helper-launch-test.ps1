# Starts the INSTALLED helper the way the GUI's UAC launch does (token file + announce file), reports, stops it.
$d = "C:\voidforge"
$t = [guid]::NewGuid().ToString("N") + [guid]::NewGuid().ToString("N")
Set-Content -NoNewline -Path "$d\p9.token" -Value $t; Remove-Item "$d\p9.addr" -ErrorAction SilentlyContinue
$p = Start-Process "C:\vf-install\voidforge-helper.exe" -ArgumentList @("serve","--token-file","$d\p9.token","--announce-file","$d\p9.addr","--audit-log","$d\p9-audit.jsonl","--output-root","$d\ipc-out","--checkpoint-dir","$d\p9ck") -WindowStyle Hidden -PassThru -RedirectStandardError "$d\p9.err"
Start-Sleep 3
if (Test-Path "$d\p9.addr") { Get-Content "$d\p9.addr" }
if (Test-Path "$d\p9.token") { "TOKEN-LEFT" } else { "TOKEN-CONSUMED" }
if (Test-Path "$d\p9.err") { Get-Content "$d\p9.err" }
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
