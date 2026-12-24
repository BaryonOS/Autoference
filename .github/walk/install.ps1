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
  Start-Sleep 1
  # The licence step: its box has the focus, and Next follows it.
  if ($step -eq 2) { [System.Windows.Forms.SendKeys]::SendWait(' '); Start-Sleep 1; Shot 'install-2-accepted'; [System.Windows.Forms.SendKeys]::SendWait('%n') }
  else { [System.Windows.Forms.SendKeys]::SendWait('{ENTER}') }
  Start-Sleep 7
}
if (-not $setup.HasExited) {
  Write-Output 'The setup window did not end; installing without it.'
  Stop-Process -Id $setup.Id; Start-Sleep 5
  Start-Process msiexec.exe -Wait -ArgumentList '/i', "`"$($msi[0].FullName)`"", '/qn'
}
Start-Sleep 5; Shot 'install-end'
Get-Process autoference-essential -ErrorAction SilentlyContinue | Stop-Process
$program = Get-ChildItem "$env:ProgramFiles", "$env:LOCALAPPDATA" -Recurse -Depth 3 -Filter autoference-essential.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $program) { throw 'Not installed' }
"program=$($program.FullName)"; "PROGRAM=$($program.FullName)" >> $env:GITHUB_ENV
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu\Programs", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter '*utoference*' -ErrorAction SilentlyContinue | Select-Object Name

# Does the window open at all, and how was its browser part started?
$app = Start-Process $program.FullName -PassThru
Start-Sleep 15; Shot 'window'
"alive=$(-not $app.HasExited)"
Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Select-Object -First 1 | ForEach-Object { $_.CommandLine.Substring(0, [Math]::Min(900, $_.CommandLine.Length)) }
Get-NetTCPConnection -State Listen -LocalPort 9222 -ErrorAction SilentlyContinue | Select-Object LocalAddress, LocalPort
Stop-Process -Id $app.Id -ErrorAction SilentlyContinue; Start-Sleep 3
