$disks = Get-Disk | ForEach-Object {
  $d = $_
  $parts = Get-Partition -DiskNumber $d.Number -ErrorAction SilentlyContinue | ForEach-Object {
    $p = $_
    $v = $null
    try { $v = $p | Get-Volume -ErrorAction Stop } catch {}
    [pscustomobject]@{
      Index=$p.PartitionNumber; Offset=$p.Offset; Size=$p.Size; Type=[string]$p.Type; GptType=$p.GptType
      IsBoot=$p.IsBoot; IsSystem=$p.IsSystem; DriveLetter= if($p.DriveLetter){[string]$p.DriveLetter}else{$null}
      FileSystem= if($v){$v.FileSystem}else{$null}; Label= if($v){$v.FileSystemLabel}else{$null}
    }
  }
  $pd = Get-PhysicalDisk -ErrorAction SilentlyContinue | Where-Object { $_.DeviceId -eq "$($d.Number)" }
  [pscustomobject]@{
    Number=$d.Number; FriendlyName=$d.FriendlyName; SerialNumber=$d.SerialNumber; Size=$d.Size
    BusType=[string]$d.BusType; PartitionStyle=[string]$d.PartitionStyle; IsBoot=$d.IsBoot; IsSystem=$d.IsSystem
    IsOffline=$d.IsOffline; IsReadOnly=$d.IsReadOnly
    MediaType= if($pd){[string]$pd.MediaType}else{$null}
    Partitions=@($parts)
  }
}
ConvertTo-Json -InputObject @($disks) -Depth 5 -Compress
