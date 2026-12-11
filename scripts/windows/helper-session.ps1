# Starts voidforge-helper (TCP loopback + token via stdin file), runs a scripted IPC session, prints results, stops ONLY the helper it started.
# Usage: -Mode dry|real -Disk N     (real mode whitelists DISK-N only)
param([string]$Mode = "dry", [int]$Disk = 1)
$ErrorActionPreference = "Stop"
$d = "C:\voidforge"; $id = "DISK-$Disk"
$tok = [guid]::NewGuid().ToString("N") + [guid]::NewGuid().ToString("N")
Set-Content -NoNewline -Path "$d\token.txt" -Value $tok
Set-Content -Path "$d\token.in" -Value $tok
Remove-Item "$d\h.out","$d\h.err","$d\audit-ipc.jsonl" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$d\ipc-out" | Out-Null
if ($Mode -eq "real") { $env:VOIDFORGE_ALLOW_DESTRUCTIVE = "1"; $env:VOIDFORGE_TEST_DEVICES = $id } else { Remove-Item Env:VOIDFORGE_ALLOW_DESTRUCTIVE -ErrorAction SilentlyContinue; Remove-Item Env:VOIDFORGE_TEST_DEVICES -ErrorAction SilentlyContinue }
$p = Start-Process -FilePath "$d\voidforge-helper.exe" -ArgumentList @("serve","--audit-log","$d\audit-ipc.jsonl","--output-root","$d\ipc-out","--checkpoint-dir","$d\ckpt","--delay","1") -RedirectStandardInput "$d\token.in" -RedirectStandardOutput "$d\h.out" -RedirectStandardError "$d\h.err" -WindowStyle Hidden -PassThru
try {
  $addr = $null
  for ($i = 0; $i -lt 50 -and -not $addr; $i++) { Start-Sleep -Milliseconds 200; if (Test-Path "$d\h.out") { $l = Get-Content "$d\h.out" -ErrorAction SilentlyContinue | Where-Object { $_ -like "LISTENING tcp:*" } | Select-Object -First 1; if ($l) { $addr = $l.Substring(14) } } }
  if (-not $addr) { "NOSTART"; Get-Content "$d\h.err"; return }
  "ADDR $addr"
  function C { param([string[]]$lines) Set-Content -Path "$d\req.txt" -Value $lines -Encoding ASCII; & "$d\voidforge-helper.exe" call --addr $addr --token-file "$d\token.txt" --script "$d\req.txt" }
  $w = '{"op":"prepare","action":{"kind":"wipe","device_id":"%ID%","method":"zero","verify":"last","release":true}}'
  "== list"; C @('{"op":"list_devices"}') | ForEach-Object { $_.Substring(0, [Math]::Min(400, $_.Length)) }
  "== system-disk"; C @($w.Replace("%ID%","DISK-0"))
  "== override"; C @('{"op":"prepare","override_system":true,"action":{"kind":"wipe","device_id":"DISK-0","method":"zero","verify":"none"}}')
  Set-Content -NoNewline -Path "$d\bad.txt" -Value ("z" * 64)
  "== badtoken"; Set-Content -Path "$d\req.txt" -Value '{"op":"ping"}' -Encoding ASCII; & "$d\voidforge-helper.exe" call --addr $addr --token-file "$d\bad.txt" --script "$d\req.txt"
  "== execute"
  C @($w.Replace("%ID%",$id), '{"sleep_secs":2}', ('{"op":"execute","confirm_id":"@CID@","acknowledged":true,"typed":"' + $id + '"}')) | ForEach-Object { if ($_ -like '*"event":"progress"*') { } elseif ($_ -like '*"event":"job_done"*') { 'JOB_STATUS ' + ($_ | ConvertFrom-Json).status } else { $_.Substring(0, [Math]::Min(500, $_.Length)) } }
} finally {
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
  Remove-Item "$d\token.txt","$d\token.in","$d\bad.txt","$d\req.txt" -ErrorAction SilentlyContinue
}
"== audit"; & "$d\voidforge-helper.exe" audit-verify "$d\audit-ipc.jsonl"
