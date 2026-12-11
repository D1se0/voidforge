# Read-only verification of a disk's layout after formatting. Usage: -Disk N
param([int]$Disk)
$d = Get-Disk -Number $Disk
$r = Get-Partition -DiskNumber $Disk | ForEach-Object {
  $p = $_; $v = $p | Get-Volume -ErrorAction SilentlyContinue
  $bs = $null; $chk = $null
  if ($p.DriveLetter) {
    $bs = (Get-CimInstance Win32_Volume -Filter "DriveLetter='$($p.DriveLetter):'").BlockSize
    $null = & chkdsk "$($p.DriveLetter):" 2>&1; $chk = $LASTEXITCODE
  }
  [pscustomobject]@{ Index=$p.PartitionNumber; Offset=$p.Offset; Size=$p.Size; Type=[string]$p.Type; IsActive=$p.IsActive; Letter=[string]$p.DriveLetter
    FileSystem=[string]$v.FileSystem; Label=[string]$v.FileSystemLabel; BlockSize=$bs; ChkdskExit=$chk }
}
ConvertTo-Json -Compress -InputObject @{ Style=[string]$d.PartitionStyle; IsSystem=$d.IsSystem; Parts=@($r) }
