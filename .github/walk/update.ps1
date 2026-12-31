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
# An older package, the next version over it, back, forward again, and away.
function Run-Msi($file, $verb) {
  $done = Start-Process msiexec.exe -Wait -PassThru -ArgumentList $verb, "`"$file`"", '/qn', '/norestart'
  $listed = @(Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { "$($_.PSObject.Properties['DisplayName'].Value)" -like 'Autoference*' })
  "MSI $verb $(Split-Path $file -Leaf) exit=$($done.ExitCode) listed=$($listed.Count) versions=$(($listed | ForEach-Object DisplayVersion) -join ',')"
}
function One($folder) { $m = @(Get-ChildItem "$env:RUNNER_TEMP/$folder" -Recurse -Filter *.msi); if ($m.Count -ne 1) { throw "msi in ${folder}: $($m.Count)" }; $m[0].FullName }
$old = One 'package-old'; $new = One 'package'
# Every file of the app outside its own program folder, without the browser part's cache.
function Kept($when) {
  $files = @(Get-ChildItem $env:LOCALAPPDATA, $env:APPDATA -Recurse -File -Force -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match 'utoference' -and $_.FullName -notmatch 'EBWebView|autoference-essential\.exe|\\Temp\\' })
  "KEPT $when files=$($files.Count)"
  $files | ForEach-Object { "KEPT   $($_.FullName.Replace($env:USERPROFILE, '~')) $($_.Length) $((Get-FileHash $_.FullName).Hash.Substring(0, 8))" }
}
Run-Msi $old '/i'
$program = Get-ChildItem $env:ProgramFiles, $env:LOCALAPPDATA -Recurse -Depth 3 -Filter autoference-essential.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $program) { throw 'Not installed' }
"program=$($program.FullName)"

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
function Close-App { Stop-Process -Id $app.Id -ErrorAction SilentlyContinue; Start-Sleep 3 }
try {
  Open-App; Press 'Local AI'; Look '0-old'; Press 'Run reference measurement'; Look '0-nothing-chosen'; Press 'Copy and review a runtime'; Choose $server
  foreach ($n in 1..60) { if (Has 'Trust this copy') { break }; Start-Sleep 1 }
  Look '0-review'; Press 'Trust this copy'; Start-Sleep 6; Look '0-trusted'
  Press 'Choose GGUF file'; Choose $model; Confirm; Start-Sleep 5; Look '1-old-chosen'; Close-App; Kept 'old'
  Run-Msi $new '/i'; Open-App; Press 'Local AI'; Look '2-new'
  # The trial model takes no more than the smallest size.
  $size = Elements | Where-Object { $_.Current.Name -eq 'Context size in tokens' -and $_.Current.ControlType.ProgrammaticName -eq 'ControlType.ComboBox' } | Select-Object -First 1
  $size.SetFocus(); [System.Windows.Forms.SendKeys]::SendWait('{HOME}'); Start-Sleep 2
  Press 'Run reference measurement'; Until-Stopped 200; Look '3-new-measured'; Close-App; Kept 'new'
  Run-Msi $old '/i'; "PROGRAM present=$(Test-Path $program.FullName)"; Open-App; Press 'Local AI'; Look '4-back-to-old'; Close-App; Kept 'back'
  Run-Msi $new '/i'; Open-App; Press 'Local AI'; Look '5-new-again'
  # Installing over a program that is still open.
  Run-Msi $old '/i'; "PROGRAM present=$(Test-Path $program.FullName) running=$(-not $app.HasExited)"; Close-App
  Run-Msi $new '/i'; Run-Msi $new '/x'; "PROGRAM present=$(Test-Path $program.FullName)"; Kept 'removed'
  Run-Msi $new '/i'; Open-App; Press 'Local AI'; Look '6-installed-again'
} catch { "STOPPED: $_"; Shot 'stopped' }
Close-App
$seen = @{}; foreach ($line in Get-Content (Join-Path $shots 'notes.md')) { if ($line.StartsWith('# ') -or -not $seen[$line]) { $line; $seen[$line] = 1 } }
