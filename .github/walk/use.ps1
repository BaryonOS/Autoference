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
Start-Process msiexec.exe -Wait -ArgumentList '/i', "`"$($msi[0].FullName)`"", '/qn'
$program = Get-ChildItem "$env:ProgramFiles", "$env:LOCALAPPDATA" -Recurse -Depth 3 -Filter autoference-essential.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $program) { throw 'Not installed' }
"program=$($program.FullName)"; "PROGRAM=$($program.FullName)" >> $env:GITHUB_ENV
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu\Programs", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter '*utoference*' -ErrorAction SilentlyContinue | Select-Object Name

# The window's browser part takes no debugging port, so the walk goes through Windows' own accessibility interface.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$auto = [System.Windows.Automation.AutomationElement]; $all = [System.Windows.Automation.TreeScope]::Descendants
function Open-App {
  $script:app = Start-Process $program.FullName -PassThru -WindowStyle Maximized
  Start-Sleep 12
  $script:window = $auto::FromHandle((Get-Process -Id $app.Id).MainWindowHandle)
  $null = Elements; Start-Sleep 3
}
function Elements { $window.FindAll($all, [System.Windows.Automation.Condition]::TrueCondition) }
function Look($name) {
  Start-Sleep 2; Shot $name
  $lines = foreach ($e in (Elements)) { $c = $e.Current; if ($c.Name -and $c.ControlType.ProgrammaticName -ne 'ControlType.Pane') {
    "$($c.ControlType.ProgrammaticName -replace 'ControlType.')$(if (-not $c.IsEnabled) { ' (off)' }): $($c.Name)" } }
  Add-Content (Join-Path $shots 'notes.md') "# $name`n$(($lines | Select-Object -Unique) -join "`n")`n"
}
function Press($name) {
  $button = Elements | Where-Object { $_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq 'ControlType.Button' } | Select-Object -First 1
  if (-not $button) { "no button: $name"; return }
  $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

# A system window of the app: the file picker or the question after it.
function Dialog($what) {
  $own = New-Object System.Windows.Automation.AndCondition(
    (New-Object System.Windows.Automation.PropertyCondition($auto::ProcessIdProperty, $app.Id)),
    (New-Object System.Windows.Automation.PropertyCondition($auto::ClassNameProperty, '#32770')))
  foreach ($n in 1..40) {
    $found = $auto::RootElement.FindFirst($all, $own)
    if ($found) { "window: $what = $($found.Current.Name)"; $script:dialog = $found; return }
    Start-Sleep 1
  }
  Shot "no-$what"; throw "no window: $what"
}
function Choose($path) {
  Dialog 'picker'; Start-Sleep 1; Shot "picker-$(Split-Path $path -Leaf)"
  [System.Windows.Forms.SendKeys]::SendWait($path); Start-Sleep 1; [System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 2
}
function Confirm {
  Dialog 'question'; Shot 'question'
  $dialog.FindAll($all, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { "  $($_.Current.Name)" }
  # Cancel is the default button; OK is beside it.
  [System.Windows.Forms.SendKeys]::SendWait('{TAB}'); Start-Sleep 1; Shot 'question-ok'; [System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 2
}
function Has($name) { [bool](Elements | Where-Object { $_.Current.Name -eq $name -and -not $_.Current.IsOffscreen }) }
function Until-Stopped($seconds) {
  $begin = Get-Date; Start-Sleep 3
  while ((Has 'Stop measuring') -and ((Get-Date) - $begin).TotalSeconds -lt $seconds) { Start-Sleep 3 }
  "took $([int]((Get-Date) - $begin).TotalSeconds) s"
}
$server = (Get-ChildItem "$env:RUNNER_TEMP/official" -Recurse -Filter llama-server.exe | Select-Object -First 1).FullName
$model = Join-Path $env:RUNNER_TEMP 'tiny.gguf'
try {
  Open-App; Press 'Local AI'; Look '1-local-ai'
  Press 'Run reference measurement'; Look '2-nothing-chosen'
  Press 'Copy and review a runtime'; Choose $server
  foreach ($n in 1..60) { if (Has 'Trust this copy') { break }; Start-Sleep 1 }
  Look '3-review'; Press 'Trust this copy'; Start-Sleep 4; Look '4-trusted'
  Press 'Choose GGUF file'; Choose $model; Confirm; Start-Sleep 5; Look '5-model'
  function Memory($when) { $os = Get-CimInstance Win32_OperatingSystem; "MEMORY $when total=$([math]::Round($os.TotalVisibleMemorySize/1MB,2)) free=$([math]::Round($os.FreePhysicalMemory/1MB,2)) GiB" }
  Memory 'before'
  # What the AI software itself needs with the settings of a measurement.
  $trial = Start-Process $server -PassThru -WindowStyle Hidden -ArgumentList '-m', $model, '-c', '4096', '-b', '256', '-ub', '64', '-ctk', 'q8_0', '-ctv', 'q8_0', '-fa', 'on', '--port', '18099', '--host', '127.0.0.1'
  Start-Sleep 8; $trial.Refresh()
  "PEAK exited=$($trial.HasExited) working=$([math]::Round($trial.PeakWorkingSet64/1MB)) MiB commit=$([math]::Round($trial.PeakPagedMemorySize64/1MB)) MiB"
  Stop-Process -Id $trial.Id -ErrorAction SilentlyContinue
  Press 'Run reference measurement'; Until-Stopped 200; Look '6-measured'
  Memory 'after measuring'; Start-Sleep 150  # the rest the app asks for
  Press 'Compare settings'; Start-Sleep 20; Look '7-comparing'; Until-Stopped 700; Look '8-compared'
  Stop-Process -Id $app.Id; Start-Sleep 3
  Open-App; Press 'Local AI'; Look '9-restarted'
  # Another program takes the memory while a measurement runs.
  $hog = Join-Path $env:RUNNER_TEMP 'hog.ps1'
  '$keep = @(); while ((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory -gt 3.5MB) { $b = [byte[]]::new(512MB); [Array]::Fill($b, [byte]1); $keep += ,$b }; Start-Sleep 90' | Set-Content $hog
  Start-Sleep 150; Press 'Run reference measurement'; Start-Sleep 2
  $other = Start-Process pwsh -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-File', $hog
  Until-Stopped 200; Memory 'taken'; Look '10-memory-taken'; Stop-Process -Id $other.Id -ErrorAction SilentlyContinue
} catch { "STOPPED: $_"; Shot 'stopped' }
Stop-Process -Id $app.Id -ErrorAction SilentlyContinue
# Only what changed since the screen before.
$seen = @{}; foreach ($line in Get-Content (Join-Path $shots 'notes.md')) { if ($line.StartsWith('# ') -or -not $seen[$line]) { $line; $seen[$line] = 1 } }
