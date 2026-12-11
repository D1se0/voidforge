# Runs every cross-compiled test executable in C:\voidforge\wt and prints one summary line each (plus any failure lines).
$ErrorActionPreference = "Continue"
Set-Location C:\voidforge\wt
foreach ($f in Get-ChildItem -Filter *.exe) {
  $out = & $f.FullName 2>&1 | Out-String
  $res = ($out -split "`n" | Where-Object { $_ -match "^test result" }) -join " | "
  Write-Output ("{0}: {1}" -f $f.Name, $res)
  ($out -split "`n" | Where-Object { $_ -match "FAILED|panicked|assertion|left:|right:" }) | ForEach-Object { Write-Output ("    " + $_.Trim()) }
}
