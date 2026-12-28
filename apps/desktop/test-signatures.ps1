# Installs the app and checks that the installer, the program and the uninstaller are signed and name the right product.
# -Signer: the signature must also be trusted by Windows and belong to this name.
param([Parameter(Mandatory)] $Setup, [Parameter(Mandatory)] $Version, $Signer)
$ErrorActionPreference = "Stop"

$setupFile = (Get-Item $Setup).FullName
$app = Join-Path $env:RUNNER_TEMP "signed-app"
$p = Start-Process $setupFile -ArgumentList "/S /D=$app" -Wait -PassThru
if ($p.ExitCode) { throw "installer ended with $($p.ExitCode)" }

foreach ($file in $setupFile, "$app\geosetter-desktop.exe", "$app\uninstall.exe") {
  $signature = Get-AuthenticodeSignature $file
  $subject = $signature.SignerCertificate.Subject
  $product = (Get-Item $file).VersionInfo
  "$file`n  $($signature.Status), $subject`n  $($product.ProductName) $($product.ProductVersion)"
  if (-not $subject -or $signature.Status -in "NotSigned", "HashMismatch") { throw "$file has no intact signature" }
  if ($Signer -and ($signature.Status -ne "Valid" -or $subject -notlike "*$Signer*")) { throw "$file is not signed by $Signer" }
  if ("$($product.ProductName)".Trim() -ne "geosetter-rs" -or "$($product.ProductVersion)".Trim() -ne $Version) {
    throw "$file does not name geosetter-rs $Version"
  }
}

Start-Process "$app\uninstall.exe" -ArgumentList "/S" -Wait
for ($i = 0; (Test-Path "$app\geosetter-desktop.exe") -and $i -lt 30; $i++) { Start-Sleep 1 }
if (Test-Path "$app\geosetter-desktop.exe") { throw "the signed uninstaller left the app behind" }
