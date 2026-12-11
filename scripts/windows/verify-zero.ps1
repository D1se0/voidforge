# Independent verification: SHA-256 of a whole physical disk vs SHA-256 of the same number of zero bytes.
# Usage: powershell -File verify-zero.ps1 -Disk 1 -Size 21474836480   (read-only access)
param([int]$Disk, [UInt64]$Size)
$chunk = 4MB
$buf = New-Object byte[] $chunk
$zero = New-Object byte[] $chunk
$sha = [System.Security.Cryptography.SHA256]::Create()
$shaZ = [System.Security.Cryptography.SHA256]::Create()
$fs = New-Object System.IO.FileStream("\\.\PHYSICALDRIVE$Disk", [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
$left = $Size
while ($left -gt 0) {
  $n = [int][Math]::Min([UInt64]$chunk, $left)
  $got = 0
  while ($got -lt $n) { $r = $fs.Read($buf, $got, $n - $got); if ($r -le 0) { throw "short read" }; $got += $r }
  [void]$sha.TransformBlock($buf, 0, $n, $null, 0)
  [void]$shaZ.TransformBlock($zero, 0, $n, $null, 0)
  $left -= $n
}
[void]$sha.TransformFinalBlock($buf, 0, 0); [void]$shaZ.TransformFinalBlock($zero, 0, 0)
$fs.Close()
$d = ([BitConverter]::ToString($sha.Hash) -replace '-', '').ToLower()
$z = ([BitConverter]::ToString($shaZ.Hash) -replace '-', '').ToLower()
ConvertTo-Json -Compress @{ disk_sha256 = $d; zeros_sha256 = $z; all_zero = ($d -eq $z) }
