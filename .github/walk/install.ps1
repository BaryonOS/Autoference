$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$shots = Join-Path $env:RUNNER_TEMP 'shots'; New-Item -ItemType Directory -Force $shots | Out-Null
function Shot($name) {
  $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = New-Object System.Drawing.Bitmap $area.Width, $area.Height
  $graphics = [System.Drawing.Graphics]::FromImage($image)
  $graphics.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
  $image.Save((Join-Path $shots "$name.png")); $graphics.Dispose(); $image.Dispose()
}
$msi = @(Get-ChildItem "$env:RUNNER_TEMP/package" -Recurse -Filter *.msi)
if ($msi.Count -ne 1) { throw "Expected one MSI, found $($msi.Count)" }
$setup = Start-Process msiexec.exe -PassThru -ArgumentList '/i', "`"$($msi[0].FullName)`""
$shell = New-Object -ComObject WScript.Shell
Start-Sleep 12
foreach ($step in 1..8) {
  Shot "install-$step"
  if ($setup.HasExited) { break }
  [void]$shell.AppActivate('Autoference Essential Setup')
  Start-Sleep 1; [System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 7
}
if (-not $setup.HasExited) {
  Write-Output 'The setup window did not end; installing without it.'
  Stop-Process -Id $setup.Id; Start-Sleep 5
  Start-Process msiexec.exe -Wait -ArgumentList '/i', "`"$($msi[0].FullName)`"", '/qn'
}
Get-Process autoference-essential -ErrorAction SilentlyContinue | Stop-Process
$program = Get-ChildItem "$env:ProgramFiles", "$env:LOCALAPPDATA" -Recurse -Depth 3 -Filter autoference-essential.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $program) { throw 'Not installed' }
"program=$($program.FullName)"; "PROGRAM=$($program.FullName)" >> $env:GITHUB_ENV
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu\Programs", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter '*utoference*' -ErrorAction SilentlyContinue | Select-Object Name
