# Checks Authenticode signatures the way a user would. Imports the project certificate into the machine stores for the
# duration of the test and ALWAYS removes it again. Output: one "SIG <label> <status>" line per file.
param([string]$Cer = "C:\voidforge\sig\voidforge-codesign.cer", [string]$FileList)
$Files = $FileList -split ","
$ErrorActionPreference = "Continue"
$thumb = (New-Object System.Security.Cryptography.X509Certificates.X509Certificate2 $Cer).Thumbprint
"THUMBPRINT $thumb"
foreach ($f in $Files) { "SIG-BEFORE-TRUST $(Split-Path $f -Leaf) $((Get-AuthenticodeSignature $f).Status)" }
try {
  certutil -addstore -f Root $Cer | Out-Null
  certutil -addstore -f TrustedPublisher $Cer | Out-Null
  foreach ($f in $Files) { $s = Get-AuthenticodeSignature $f; "SIG-AFTER-TRUST $(Split-Path $f -Leaf) $($s.Status) timestamp=$([bool]$s.TimeStamperCertificate) signer=$($s.SignerCertificate.Subject)" }
} finally {
  certutil -delstore Root $thumb | Out-Null
  certutil -delstore TrustedPublisher $thumb | Out-Null
  "CLEANED " + [bool](-not (Test-Path "Cert:\LocalMachine\Root\$thumb"))
}
