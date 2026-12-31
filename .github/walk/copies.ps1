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
$model = Join-Path $env:RUNNER_TEMP 'tiny.gguf'
try {
  Open-App; Press 'Local AI'
  Press 'Choose GGUF file'; Choose $model
  Answer 'Confirm model inspection' 'Keep a copy…' '1-check'
  Answer 'Confirm local copy' 'Save copy' '2-copy'
  Answer 'Check model storage' 'Close' '3-no-budget'
  Look '4-after-no-budget'; Library 'without a budget'
  Press 'Your needs'; Start-Sleep 2
  $boxes = Elements | Where-Object { $_.Current.ControlType.ProgrammaticName -eq 'ControlType.ComboBox' -and $_.Current.Name -ne 'App language' }
  "boxes=$(@($boxes).Count)"
  foreach ($box in $boxes) { $box.SetFocus(); Start-Sleep -Milliseconds 300; [System.Windows.Forms.SendKeys]::SendWait('{DOWN}'); Start-Sleep -Milliseconds 300 }
  Press 'Save preferences'; Look '5-needs'
  Press 'Local AI'; Press 'Choose GGUF file'; Choose $model
  Answer 'Confirm model inspection' 'Keep a copy…' '6-check'
  Answer 'Confirm local copy' 'Save copy' '7-copy'
  Answer 'Local copy saved' 'Close' '8-saved'
  Look '9-after-saved'; Library 'saved'
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Continue' '10-list'
  Answer 'Confirm model inspection' 'Inspect' '11-check-saved'
  Start-Sleep 4; Look '12-saved-chosen'
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Choose a local GGUF file' '13-list-other'; Choose $model
  Answer 'Confirm model inspection' 'Keep a copy…' '14-check'
  Answer 'Confirm local copy' 'Save copy' '15-copy'
  Answer 'Local copy verified' 'Close' '16-reused'
  # The saved copy is fine, but there is no storage budget.
  $needs = Get-ChildItem $env:APPDATA, $env:LOCALAPPDATA -Recurse -Filter 'preferences-v1.sqlite3' -ErrorAction SilentlyContinue | Select-Object -First 1
  "preferences found: $([bool]$needs)"
  Rename-Item $needs.FullName 'preferences-away'
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Continue' '30-list-no-budget'
  Answer 'Confirm model inspection' 'Inspect' '31-check-no-budget'
  Answer 'Check model storage' 'Close' '32-no-budget-saved'
  Look '33-after-no-budget-saved'
  Remove-Item $needs.FullName -ErrorAction SilentlyContinue
  Rename-Item (Join-Path $needs.DirectoryName 'preferences-away') 'preferences-v1.sqlite3'
  # An unexpected file makes the list unreadable: a notice, then the file window.
  $extra = Join-Path (Get-ChildItem "$env:LOCALAPPDATA/org.baryonos.autoference.models" -Recurse -Filter 'model.gguf' | Select-Object -First 1).DirectoryName 'extra.txt'
  Set-Content $extra 'x'
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Close' '34-unreadable'; Choose $model
  Answer 'Confirm model inspection' 'Cancel' '35-check-after-notice'
  Remove-Item $extra
  # One changed byte of the same length: refused.
  $part = Get-ChildItem "$env:LOCALAPPDATA/org.baryonos.autoference.models" -Recurse -Filter *.gguf | Select-Object -First 1
  $bytes = [IO.File]::ReadAllBytes($part.FullName); $bytes[-1] = $bytes[-1] -bxor 1; [IO.File]::WriteAllBytes($part.FullName, $bytes)
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Continue' '17-list-changed'
  Answer 'Confirm model inspection' 'Inspect' '18-check-changed'
  Start-Sleep 4; Look '19-changed'
  # Saving the good original again repairs the damaged copy, after one more yes.
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Choose a local GGUF file' '40-list'; Choose $model
  Answer 'Confirm model inspection' 'Keep a copy…' '41-check'
  Answer 'Confirm local copy' 'Save copy' '42-copy'
  Answer 'Repair interrupted copy' 'Repair' '43-repair'
  Answer 'Local copy saved' 'Close' '44-repaired'
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Continue' '45-list-repaired'
  Answer 'Confirm model inspection' 'Inspect' '46-check-repaired'
  Start-Sleep 4; Look '47-repaired-chosen'; Library 'repaired'
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Cancel' '20-cancel'; Look '21-cancelled'
  # An older version over a newer one: databases with a higher number and tables that SQLite cannot read.
  Stop-Process -Id $app.Id; Start-Sleep 3
  $config = "$env:APPDATA/org.baryonos.autoference"; $data = "$env:LOCALAPPDATA/org.baryonos.autoference"
  $make = @'
import sqlite3, sys
for path in sys.argv[1:]:
    db = sqlite3.connect(path, isolation_level=None)
    db.executescript("DROP TABLE IF EXISTS later; CREATE TABLE later(a); PRAGMA application_id=0x41555243; PRAGMA user_version=2; PRAGMA writable_schema=ON; UPDATE sqlite_schema SET sql='CREATE TABLE later(';")
    db.close()
'@
  Set-Content make.py $make
  $newer = "$config/research-choices-v1.sqlite3", "$data/research-records-v1.sqlite3"
  Remove-Item $newer -ErrorAction SilentlyContinue
  python make.py @newer
  $before = $newer | ForEach-Object { (Get-FileHash $_).Hash }
  Open-App; Look '60-newer-now'; Press 'Participation'; Look '61-newer-participation'
  $offered = @(Elements | Where-Object { $_.Current.Name -in 'Store everything as off', 'Delete all records' -and -not $_.Current.IsOffscreen }).Count
  $line = @(Elements | Where-Object { $_.Current.Name -like 'A newer version of Autoference saved data here*' }).Count
  Press 'Settings'; Look '62-newer-settings'
  $after = $newer | ForEach-Object { (Get-FileHash $_).Hash }
  "NEWER line=$line deletion-offered=$offered unchanged=$("$before" -eq "$after")"
  # Without them the line goes and the app works as before.
  Stop-Process -Id $app.Id; Start-Sleep 3; Remove-Item $newer
  Open-App; Look '63-without-newer'
  "WITHOUT line=$(@(Elements | Where-Object { $_.Current.Name -like 'A newer version of Autoference saved data here*' }).Count)"
} catch { "STOPPED: $_"; Look 'stopped' }
Stop-Process -Id $app.Id -ErrorAction SilentlyContinue
$seen = @{}; foreach ($line in Get-Content (Join-Path $shots 'notes.md')) { if ($line.StartsWith('# ') -or -not $seen[$line]) { $line; $seen[$line] = 1 } }
