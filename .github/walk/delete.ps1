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
  Start-Sleep 2
  foreach ($n in 1..30) {
    $button = Elements | Where-Object { $_.Current.Name -eq $name -and $_.Current.IsEnabled -and $_.Current.ControlType.ProgrammaticName -eq 'ControlType.Button' } | Select-Object -First 1
    if ($button) { "press: $name"; $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); return }
    Start-Sleep 1
  }
  Look "no-button-$($name -replace '\W')"; throw "no button: $name"
}

# A system window of the app: the file picker or the question after it.
function Dialog($what) {
  $own = New-Object System.Windows.Automation.AndCondition(
    (New-Object System.Windows.Automation.PropertyCondition($auto::ProcessIdProperty, $app.Id)),
    (New-Object System.Windows.Automation.PropertyCondition($auto::ClassNameProperty, '#32770')),
    # A window behind its own question is disabled.
    (New-Object System.Windows.Automation.PropertyCondition($auto::IsEnabledProperty, $true)))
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

Add-Type -Namespace Walk -Name Native -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);'
function Everything { $dialog.FindAll($all, [System.Windows.Automation.Condition]::TrueCondition) }
# Wait for the window with this title, note what it shows and press one button.
function Answer($title, $button, $shot) {
  foreach ($n in 1..40) { Dialog $title | Out-Null; if ($dialog.Current.Name -eq $title) { break }; Start-Sleep 1 }
  Shot $shot; "[$($dialog.Current.Name)]"
  Everything | ForEach-Object { "  $($_.Current.ControlType.ProgrammaticName -replace 'ControlType.')$(if ($_.Current.HasKeyboardFocus) { ' (focus)' }): $($_.Current.Name)" }
  $b = Everything | Where-Object { $_.Current.Name -eq $button -and $_.Current.ClassName -eq 'Button' } | Select-Object -First 1
  if (-not $b) { throw "no button $button in $title" }
  # BM_CLICK, the same as a press with the mouse.
  [void][Walk.Native]::PostMessageW([IntPtr]$b.Current.NativeWindowHandle, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 2
}
function Library($when) { "LIBRARY $when"; Get-ChildItem "$env:LOCALAPPDATA/org.baryonos.autoference.models" -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { "  $($_.Length) $($_.Name)" } }
function Has($name) { [bool](Elements | Where-Object { $_.Current.Name -eq $name -and -not $_.Current.IsOffscreen }) }
function Until-Stopped($seconds) {
  $begin = Get-Date; Start-Sleep 3
  while ((Has 'Stop measuring') -and ((Get-Date) - $begin).TotalSeconds -lt $seconds) { Start-Sleep 3 }
  "took $([int]((Get-Date) - $begin).TotalSeconds) s"
}
$model = Join-Path $env:RUNNER_TEMP 'model.gguf'
$source = (Get-FileHash $model).Hash
function Keep($n, $file) {
  Press 'Choose GGUF file'
  # With a saved copy the app first offers that one.
  Dialog 'first'; if ($dialog.Current.Name -eq 'Saved copies') { Answer 'Saved copies' 'Choose a local GGUF file' "$n-list" }
  Choose $file
  Answer 'Confirm model inspection' 'Keep a copy…' "$n-check"
  Answer 'Confirm local copy' 'Save copy' "$n-copy"
  foreach ($i in 1..40) { Dialog 'next'; if ($dialog.Current.Name -in 'Local copy saved', 'Local copy verified') { break }; Start-Sleep 1 }
  Answer $dialog.Current.Name 'Close' "$n-saved"; Library "$n saved"; Start-Sleep 3
}
function Delete($n, $button) {
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Continue' "$n-list"
  Answer 'Confirm model inspection' 'Delete this copy…' "$n-check"
  Answer 'Delete saved copy' $button "$n-question"; Start-Sleep 2
}
try {
  Open-App; Press 'Your needs'; Start-Sleep 2
  $boxes = Elements | Where-Object { $_.Current.ControlType.ProgrammaticName -eq 'ControlType.ComboBox' -and $_.Current.Name -ne 'App language' }
  foreach ($box in $boxes) { $box.SetFocus(); Start-Sleep -Milliseconds 300; [System.Windows.Forms.SendKeys]::SendWait('{DOWN}'); Start-Sleep -Milliseconds 300 }
  Press 'Save preferences'; Press 'Local AI'
  Keep '1' $model
  Delete '2' 'Cancel'; Library '2 declined'
  # Another program that reads the copy keeps it from being deleted.
  $part = (Get-ChildItem "$env:LOCALAPPDATA/org.baryonos.autoference.models" -Recurse -Filter *.gguf)[0].FullName
  $hold = [IO.File]::Open($part, 'Open', 'Read', 'ReadWrite')
  Delete '3' 'Delete copy'; Answer 'Delete saved copy' 'Close' '3-result'; Library '3 held by another program'
  $hold.Dispose()
  Delete '4' 'Delete copy'; Answer 'Delete saved copy' 'Close' '4-result'; Library '4 deleted'; Look '4-page'
  "SOURCE unchanged $((Get-FileHash $model).Hash -eq $source)"
  Keep '5' $model
  Delete '6' 'Delete copy'; Answer 'Delete saved copy' 'Close' '6-result'; Library '6 deleted again'
} catch { "STOPPED: $_"; Look 'stopped'; $failed = $true }
Stop-Process -Id $app.Id -ErrorAction SilentlyContinue
Get-Content (Join-Path $shots 'notes.md') -ErrorAction SilentlyContinue | Select-Object -First 60
if ($failed) { exit 1 }
