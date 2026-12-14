# Starts voidforge-helper (dry-run, TCP loopback) and exercises the v1.2 read-only operations + output-path confinement.
# Prints marker lines the calling bash script greps. Stops ONLY the helper it started.
param([int]$Disk = 1, [string]$Exe = "voidforge-helper.exe")
$ErrorActionPreference = "Stop"
$d = "C:\voidforge"; $out = "$d\ipc-out"
$tok = [guid]::NewGuid().ToString("N") + [guid]::NewGuid().ToString("N")
Set-Content -NoNewline -Path "$d\token.txt" -Value $tok; Set-Content -Path "$d\token.in" -Value $tok
Remove-Item "$d\h.out","$d\h.err","$d\audit-ipc.jsonl" -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force "$out" -ErrorAction SilentlyContinue; New-Item -ItemType Directory -Force "$out" | Out-Null
Remove-Item Env:VOIDFORGE_ALLOW_DESTRUCTIVE -ErrorAction SilentlyContinue
$p = Start-Process -FilePath "$d\$Exe" -ArgumentList @("serve","--audit-log","$d\audit-ipc.jsonl","--output-root",$out,"--checkpoint-dir","$d\ckpt") -RedirectStandardInput "$d\token.in" -RedirectStandardOutput "$d\h.out" -RedirectStandardError "$d\h.err" -WindowStyle Hidden -PassThru
try {
  $addr = $null
  for ($i = 0; $i -lt 50 -and -not $addr; $i++) { Start-Sleep -Milliseconds 200; if (Test-Path "$d\h.out") { $l = Get-Content "$d\h.out" -ErrorAction SilentlyContinue | Where-Object { $_ -like "LISTENING tcp:*" } | Select-Object -First 1; if ($l) { $addr = $l.Substring(14) } } }
  if (-not $addr) { "NOSTART"; Get-Content "$d\h.err"; return }
  function C { param([string[]]$lines) Set-Content -Path "$d\req.txt" -Value $lines -Encoding ASCII; & "$d\$Exe" call --addr $addr --token-file "$d\token.txt" --script "$d\req.txt" }
  $id = "DISK-$Disk"
  function J { param($lines) C $lines | ForEach-Object { try { $o = $_ | ConvertFrom-Json } catch { return }; if ($o.id -eq 2) { if ($o.ok) { $o.result } else { [pscustomobject]@{ error_code = $o.error.code; error = $o.error.message } } } } }
  "== list"; (J @('{"op":"list_devices"}')).devices | ForEach-Object { "DEV {0} kind={1} tags={2} protected={3}" -f $_.id, $_.profile.kind, ($_.profile.tags -join ","), $_.protected }
  "== health"; $h = (J @(('{"op":"health","device_id":"' + $id + '"}'))).health; "HEALTH available={0} overall={1} source={2}" -f $h.available, $h.overall, $h.source
  "== health-system"; $h = (J @('{"op":"health","device_id":"DISK-0"}')).health; "HEALTH available={0} overall={1} source={2}" -f $h.available, $h.overall, $h.source
  # the GUI builds paths as "<root>\sub/file" (backslash root, forward slash below it)
  $mixed = ($out -replace '\\','/') ; $gui = "$out/reports"
  "== report-gui-path"; $r = J @(('{"op":"hw_report","device_id":"' + $id + '","out_dir":"' + ($gui -replace '\\','\\') + '"}')); if ($r.saved) { "SAVED " + $r.saved.json } else { "ERR " + $r.error_code + " " + $r.error }
  "== report-lowercase"; $r = J @(('{"op":"hw_report","device_id":"' + $id + '","out_dir":"' + (($out.ToLower() + '\reports2') -replace '\\','\\') + '"}')); if ($r.saved) { "SAVED " + $r.saved.json } else { "ERR " + $r.error_code + " " + $r.error }
  "== report-outside"; $r = J @(('{"op":"hw_report","device_id":"' + $id + '","out_dir":"C:\\Windows\\Temp\\vf-evil"}')); if ($r.saved) { "SAVED " + $r.saved.json } else { "ERR " + $r.error_code + " " + $r.error }
  "== report-dotdot"; $r = J @(('{"op":"hw_report","device_id":"' + $id + '","out_dir":"' + ($out -replace '\\','\\') + '\\..\\evil"}')); if ($r.saved) { "SAVED " + $r.saved.json } else { "ERR " + $r.error_code + " " + $r.error }
  "== session-nested"; $r = J @(('{"op":"recover_list","session":"' + ($out -replace '\\','\\') + '/sessions/never.json"}')); if ($r.saved) { "SAVED " + $r.saved.json } else { "ERR " + $r.error_code + " " + $r.error }
  "== files"; Get-ChildItem "$out\reports" -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }
  "== evil-exists"; Test-Path "C:\Windows\Temp\vf-evil"
} finally {
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
  Remove-Item "$d\token.txt","$d\token.in","$d\req.txt" -ErrorAction SilentlyContinue
}
