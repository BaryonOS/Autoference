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
$server = (Get-ChildItem "$env:RUNNER_TEMP/official" -Recurse -Filter llama-server.exe | Select-Object -First 1).FullName
$model = Join-Path $env:RUNNER_TEMP 'model.gguf'
"MODEL $((Get-Item $model).Length) bytes"
try {
  Open-App; Press 'Your needs'; Start-Sleep 2
  $boxes = Elements | Where-Object { $_.Current.ControlType.ProgrammaticName -eq 'ControlType.ComboBox' -and $_.Current.Name -ne 'App language' }
  foreach ($box in $boxes) { $box.SetFocus(); Start-Sleep -Milliseconds 300; [System.Windows.Forms.SendKeys]::SendWait('{DOWN}'); Start-Sleep -Milliseconds 300 }
  Press 'Save preferences'; Press 'Local AI'
  Press 'Copy and review a runtime'; Choose $server
  foreach ($n in 1..60) { if (Has 'Trust this copy') { break }; Start-Sleep 1 }
  Press 'Trust this copy'; Start-Sleep 4; Look '1-trusted'
  # Keep a private copy, then use only that copy: the chosen file goes away.
  # First stop halfway through writing the copy, then go on with the same file.
  Press 'Choose GGUF file'; Choose $model
  Answer 'Confirm model inspection' 'Keep a copy…' '2-check'
  Answer 'Confirm local copy' 'Save copy' '2-copy'
  Dialog 'work'; $title = $dialog.Current.Name
  $cancel = Everything | Where-Object { $_.Current.Name -eq 'Cancel' -and $_.Current.ClassName -eq 'Button' } | Select-Object -First 1
  $handle = [IntPtr]$cancel.Current.NativeWindowHandle; $written = 0; $begin = Get-Date
  while ($written -lt 100MB -and ((Get-Date) - $begin).TotalSeconds -lt 60) {
    $stage = Get-ChildItem "$env:LOCALAPPDATA/org.baryonos.autoference.models" -Recurse -Filter *.stage -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($stage) { $stage.Refresh(); $written = $stage.Length }
    Start-Sleep -Milliseconds 20
  }
  [void][Walk.Native]::PostMessageW($handle, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)
  "CANCEL in '$title' after $written bytes"; Start-Sleep 3
  Dialog 'after cancel'; $after = $dialog.Current.Name; Shot '2-cancelled'
  Everything | ForEach-Object { "  $($_.Current.Name)" }
  Answer $after 'Close' '2-cancelled-close'; Library 'cancelled'
  Press 'Choose GGUF file'; Choose $model
  Answer 'Confirm model inspection' 'Keep a copy…' '2-check'
  Answer 'Confirm local copy' 'Save copy' '3-copy'
  # The unverified end of the interrupted copy goes only after a question.
  foreach ($n in 1..40) { Dialog 'next'; if ($dialog.Current.Name -in 'Repair interrupted copy', 'Local copy saved') { break }; Start-Sleep 1 }
  if ($dialog.Current.Name -eq 'Repair interrupted copy') { Answer 'Repair interrupted copy' 'Repair' '3-repair' }
  Answer 'Local copy saved' 'Close' '4-saved'; Library 'saved'
  Remove-Item $model
  Press 'Choose GGUF file'; Answer 'Saved copies' 'Continue' '5-list'
  Answer 'Confirm model inspection' 'Inspect' '6-check-saved'
  Start-Sleep 5; Look '7-chosen'
  $copy = (Get-ChildItem "$env:LOCALAPPDATA/org.baryonos.autoference.models" -Recurse -Filter *.gguf | Select-Object -First 1).FullName
  $before = (Get-FileHash $copy).Hash
  # Watch from another process, because a small model is ready within a second.
  $watch = Start-Job -ArgumentList $copy -ScriptBlock { param($copy)
    $seen = 0; $refused = 0; $allowed = 0; $begin = [DateTime]::UtcNow
    'ready'
    while (([DateTime]::UtcNow - $begin).TotalSeconds -lt 60) {
      if ([Diagnostics.Process]::GetProcessesByName('llama-server').Count) {
        $seen++
        try { [IO.File]::Open($copy, 'Open', 'ReadWrite', 'ReadWrite').Dispose(); $allowed++ } catch { $refused++ }
      }
      [Threading.Thread]::Sleep(20)
    }
    "RUNNING seen=$seen write-refused=$refused write-allowed=$allowed"
  }
  while (-not (Receive-Job $watch -Keep)) { Start-Sleep -Milliseconds 200 }
  Press 'Run reference measurement'; Start-Sleep 3; Look '8-running'
  Until-Stopped 240; Look '9-measured'
  Receive-Job $watch -Wait | Where-Object { $_ -ne 'ready' }
  "UNCHANGED $((Get-FileHash $copy).Hash -eq $before)"
  "LEFT-RUNNING $(@(Get-CimInstance Win32_Process -Filter "Name='llama-server.exe'").Count)"
  Start-Sleep 150  # the rest the app asks for
  Press 'Compare settings'; Start-Sleep 20; Look '10-comparing'; Until-Stopped 1500; Look '11-compared'
  if (Has 'Use the estimated time limit') {
    Press 'Use the estimated time limit'; Look '11-longer'; Start-Sleep 240
    Press 'Compare settings'; Until-Stopped 1800; Look '11-compared-longer'
  }
  if (Has 'Measured times') { Press 'Measured times'; Start-Sleep 2; Look '11-times' }
  "UNCHANGED after comparing $((Get-FileHash $copy).Hash -eq $before)"
  "LEFT-RUNNING after comparing $(@(Get-CimInstance Win32_Process -Filter "Name='llama-server.exe'").Count)"
  Stop-Process -Id $app.Id; Start-Sleep 3
  Open-App; Press 'Local AI'; Look '12-restarted'
} catch { "STOPPED: $_"; Look 'stopped' }
Stop-Process -Id $app.Id -ErrorAction SilentlyContinue
$seen = @{}; foreach ($line in Get-Content (Join-Path $shots 'notes.md')) { if ($line.StartsWith('# ') -or -not $seen[$line]) { $line; $seen[$line] = 1 } }
