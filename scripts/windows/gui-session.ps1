# Runs inside the interactive desktop session (via schtasks /IT): helper (dry-run, loopback TCP) + GUI, then screenshots the screen.
$ErrorActionPreference = "Continue"
$d = "C:\voidforge"
$tok = [guid]::NewGuid().ToString("N") + [guid]::NewGuid().ToString("N")
Set-Content -NoNewline -Path "$d\gtoken.txt" -Value $tok; Set-Content -Path "$d\gtoken.in" -Value $tok
Remove-Item "$d\gh.out","$d\gui.png","$d\gaudit.jsonl" -ErrorAction SilentlyContinue
Remove-Item Env:VOIDFORGE_ALLOW_DESTRUCTIVE -ErrorAction SilentlyContinue
$h = Start-Process "$d\voidforge-helper.exe" -ArgumentList @("serve","--audit-log","$d\gaudit.jsonl","--output-root","$d\ipc-out","--checkpoint-dir","$d\ckpt") -RedirectStandardInput "$d\gtoken.in" -RedirectStandardOutput "$d\gh.out" -WindowStyle Hidden -PassThru
$addr = $null
for ($i = 0; $i -lt 50 -and -not $addr; $i++) { Start-Sleep -Milliseconds 200; $l = Get-Content "$d\gh.out" -ErrorAction SilentlyContinue | Where-Object { $_ -like "LISTENING tcp:*" } | Select-Object -First 1; if ($l) { $addr = $l.Substring(14) } }
$env:VOIDFORGE_HELPER_ADDR = $addr; $env:VOIDFORGE_HELPER_TOKEN_FILE = "$d\gtoken.txt"
$g = Start-Process "$d\voidforge-gui.exe" -PassThru
Start-Sleep -Seconds 12
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public struct RECT { public int L, T, R, B; } public class W { [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r); }'
$g.Refresh(); $r = New-Object RECT
if ($g.MainWindowHandle -ne 0 -and [W]::GetWindowRect($g.MainWindowHandle, [ref]$r)) { $w = $r.R - $r.L - 20; $hh = $r.B - $r.T - 16; $x = $r.L + 10; $y = $r.T } else { "no-window" | Set-Content "$d\gui.err"; $w = 0 }
if ($w -gt 100) {
  # only the GUI window is captured (never the rest of the desktop)
  $bmp = New-Object System.Drawing.Bitmap $w, $hh
  $gr = [System.Drawing.Graphics]::FromImage($bmp); $gr.CopyFromScreen($x, $y, 0, 0, (New-Object System.Drawing.Size $w, $hh))
  $bmp.Save("$d\gui.png", [System.Drawing.Imaging.ImageFormat]::Png)
}
Stop-Process -Id $g.Id -Force -ErrorAction SilentlyContinue; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue
Remove-Item "$d\gtoken.txt","$d\gtoken.in" -ErrorAction SilentlyContinue
"done" | Set-Content "$d\gui.done"
