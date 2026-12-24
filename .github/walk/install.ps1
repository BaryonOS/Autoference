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
try { Set-DisplayResolution -Width 1600 -Height 1200 -Force } catch { "resolution unchanged: $_" }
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

# The window's browser part takes no debugging port, so the walk goes through Windows' own accessibility interface.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$auto = [System.Windows.Automation.AutomationElement]; $all = [System.Windows.Automation.TreeScope]::Descendants
$app = Start-Process $program.FullName -PassThru -WindowStyle Maximized
Start-Sleep 12
$window = $auto::FromHandle((Get-Process -Id $app.Id).MainWindowHandle)
function Elements { $window.FindAll($all, [System.Windows.Automation.Condition]::TrueCondition) }
function Look($name) {
  Start-Sleep 2; Shot $name
  $lines = foreach ($e in (Elements)) { $c = $e.Current; if ($c.Name -and $c.ControlType.ProgrammaticName -ne 'ControlType.Pane') {
    "$($c.ControlType.ProgrammaticName -replace 'ControlType.')$(if (-not $c.IsEnabled) { ' (off)' }): $($c.Name)" } }
  Add-Content (Join-Path $shots 'notes.md') "# $name`n$(($lines | Select-Object -Unique) -join "`n")`n"
  # The rest of a long screen, one window at a time.
  $last = ''
  foreach ($n in 2..7) {
    [System.Windows.Forms.SendKeys]::SendWait('{PGDN}'); Start-Sleep 1; Shot "$name-$n"
    $hash = (Get-FileHash (Join-Path $shots "$name-$n.png")).Hash
    if ($hash -eq $last) { Remove-Item (Join-Path $shots "$name-$n.png"); break }
    $last = $hash
  }
  [System.Windows.Forms.SendKeys]::SendWait('^{HOME}')
}
function Press($name) {
  $button = Elements | Where-Object { $_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq 'ControlType.Button' } | Select-Object -First 1
  if (-not $button) { "no button: $name"; return }
  $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
$null = Elements; Start-Sleep 3
Look 'app-1-now'
foreach ($view in 'Device', 'Your needs', 'Local AI', 'Local knowledge', 'Participation', 'Settings') { Press $view; Look "app-$($view -replace ' ', '-')" }
Stop-Process -Id $app.Id
