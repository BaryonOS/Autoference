# Puts the two Visual C++ runtime files for the Windows package in place, from Visual Studio 2026 on this computer.
$ErrorActionPreference = 'Stop'
# Version 14.52.37029.0. Another file is refused; a newer version is a reviewed change of these two lines.
$fixed = [ordered]@{
  'vcruntime140.dll'   = 'eb1ee979bf02324712346e5bdbfc59c785388bc50d18cc2688aae4b0734915a0'
  'vcruntime140_1.dll' = 'a14b4a42a2c6df04d6d53a8340816023d953406f7f3d94996c7cab30c414ff63'
}
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -version '[18.0,19.0)' -latest -products * -property installationPath
if (-not $vs) { throw 'Visual Studio 2026 is needed: the licence texts and the list of redistributable files belong to that version' }
$sources = [ordered]@{}
foreach ($name in $fixed.Keys) {
  $found = @(Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\$name" | ForEach-Object {
    [pscustomobject]@{ Path = $_.FullName; Version = $_.VersionInfo.FileVersion; Hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLower() } })
  $found | ForEach-Object { "$name $($_.Version) SHA-256 $($_.Hash)" }
  $file = @($found | Where-Object Hash -eq $fixed[$name])[0]
  if (-not $file) { throw "$name is not the fixed version: see the versions found above and the two lines in this script" }
  $signature = Get-AuthenticodeSignature -LiteralPath $file.Path
  if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '(^|, )O=Microsoft Corporation(,|$)') { throw "$name is not signed by Microsoft" }
  $sources[$name] = $file.Path
}

# Publish a complete directory only after both copies pass their checks.
$root = New-Item -ItemType Directory -Force (Join-Path $PSScriptRoot 'src-tauri/gen')
$to = Join-Path $root.FullName 'vcruntime'
$stage = Join-Path $root.FullName ("vcruntime-" + [guid]::NewGuid())
$backup = "$stage-previous"
[IO.Directory]::CreateDirectory($stage) | Out-Null
try {
  foreach ($name in $fixed.Keys) {
    $target = Join-Path $stage $name
    Copy-Item -LiteralPath $sources[$name] -Destination $target
    if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ne $fixed[$name]) {
      throw "$name changed during staging"
    }
  }

  $replace = Test-Path -LiteralPath $to
  if ($replace) {
    if ((Get-Item -LiteralPath $to).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unexpected runtime link' }
    foreach ($item in (Get-ChildItem -LiteralPath $to -Force)) {
      if ($item.PSIsContainer -or $item.Name -cnotin $fixed.Keys) { throw 'Unexpected runtime folder contents' }
    }
    [IO.Directory]::Move($to, $backup)
  }
  try {
    [IO.Directory]::Move($stage, $to)
  } catch {
    if ($replace) { [IO.Directory]::Move($backup, $to) }
    throw
  }
  if ($replace) {
    foreach ($name in $fixed.Keys) { [IO.File]::Delete((Join-Path $backup $name)) }
    [IO.Directory]::Delete($backup)
  }
} finally {
  if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
}
