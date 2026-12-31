# Puts the two Visual C++ runtime files for the Windows package in place, from Visual Studio 2026 on this computer.
$ErrorActionPreference = 'Stop'
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -version '[18.0,19.0)' -latest -products * -property installationPath
if (-not $vs) { throw 'Visual Studio 2026 is needed: the licence texts and the list of redistributable files belong to that version' }
$from = @(Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory | Sort-Object { [version]$_.Parent.Parent.Name })[-1]
$to = New-Item -ItemType Directory -Force (Join-Path $PSScriptRoot 'src-tauri/gen/vcruntime')
foreach ($name in 'vcruntime140.dll', 'vcruntime140_1.dll') {
  $signature = Get-AuthenticodeSignature (Join-Path $from $name)
  if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '(^|, )O=Microsoft Corporation(,|$)') { throw "$name is not signed by Microsoft" }
  $file = Copy-Item (Join-Path $from $name) $to -PassThru
  "$name $($file.VersionInfo.FileVersion) $($file.Length) bytes SHA-256 $((Get-FileHash $file).Hash.ToLower())"
}
