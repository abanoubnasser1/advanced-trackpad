# Installs, updates, opens and removes the program on a real Windows, the way a person's PC would see it.
param([string]$setup, [string]$version)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$exe = "$env:LOCALAPPDATA\Programs\Advanced Trackpad\advanced-trackpad.exe"
$un = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Advanced Trackpad'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$start = "$([Environment]::GetFolderPath('Programs'))\Advanced Trackpad.lnk"
$desk = "$([Environment]::GetFolderPath('Desktop'))\Advanced Trackpad.lnk"
function Check($name, $ok) { if (-not $ok) { throw "FAILED: $name" }; "ok   $name" }
function Run($file, $a) { $p = Start-Process $file $a -PassThru; $null = $p.Handle; if (-not $p.WaitForExit(60000)) { throw "$a didn't finish" }; $p.ExitCode }
function App { Get-Process advanced-trackpad -ErrorAction SilentlyContinue | Where-Object Path -eq $exe | Select-Object -First 1 }
function Titled($t) { foreach ($i in 1..40) { $p = Get-Process | Where-Object MainWindowTitle -eq $t | Select-Object -First 1; if ($p) { return $p }; Start-Sleep -Milliseconds 500 } }
function Shot($name) {
  Start-Sleep 5
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  [System.Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $i.Save("$pwd\$name.png")
}

$clock = [Diagnostics.Stopwatch]::StartNew()
$w = Start-Process $setup -PassThru
# It only shows once its page has drawn itself, so this also proves the page works.
Check 'the setup window opens' (Titled 'Advanced Trackpad setup')
"     after $([int]$clock.Elapsed.TotalSeconds) seconds"
Shot 'setup'
$pic = [System.Drawing.Bitmap]::FromFile("$pwd\setup.png"); $lit = 0
for ($x = $pic.Width / 2 - 200; $x -lt $pic.Width / 2 + 200; $x += 4) { for ($y = $pic.Height / 2 - 200; $y -lt $pic.Height / 2 + 200; $y += 4) { $c = $pic.GetPixel($x, $y); if ($c.B -gt 90) { $lit++ } } }
$pic.Dispose()
Check "the setup window isn't blank ($lit)" ($lit -gt 500)
Stop-Process $w

Check 'silent install succeeds' ((Run $setup '--silent') -eq 0)
Start-Sleep 8
$one = App
Check 'it runs from the programs folder' $one
Check 'no window pops up by itself' ($one.MainWindowTitle -ne 'Advanced Trackpad')
$sh = New-Object -ComObject WScript.Shell
Check 'Start menu shortcut' ((Test-Path $start) -and $sh.CreateShortcut($start).TargetPath -eq $exe)
Check 'desktop shortcut' ((Test-Path $desk) -and $sh.CreateShortcut($desk).TargetPath -eq $exe)
Check 'starts with Windows' ((Get-ItemProperty $run).'Advanced Trackpad' -like "*$exe*--quiet*")
Check 'listed in Installed apps' ((Get-ItemProperty $un).DisplayVersion -eq $version)

Remove-Item $desk
Check 'silent update succeeds' ((Run $setup '--silent --update') -eq 0)
Start-Sleep 8
$two = App
Check 'the new copy took over' ($two -and $two.Id -ne $one.Id)
Check 'an icon the person deleted stays deleted' (-not (Test-Path $desk))

Stop-Process $two -Force
Start-Sleep 2
Start-Process $exe '--quiet'
Start-Sleep 8
Check 'starting with Windows opens no window' ((App) -and (App).MainWindowTitle -ne 'Advanced Trackpad')

Start-Process $exe
Check 'the settings window opens' (Titled 'Advanced Trackpad')
Shot 'settings'
Add-Type -Namespace U -Name W -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, int[] r);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, int[] p);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(IntPtr c, string t);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(int f, int x, int y, int d, IntPtr e);
'@
# Clicks inside the window, measured from its top right corner.
function Click($h, $right, $down, $after = 2) {
  $r = [int[]]::new(4); $p = [int[]]::new(2); $null = [U.W]::GetClientRect($h, $r); $null = [U.W]::ClientToScreen($h, $p)
  $null = [U.W]::SetCursorPos($p[0] + $r[2] - $right, $p[1] + $down); Start-Sleep -Milliseconds 300
  [U.W]::mouse_event(2, 0, 0, 0, 0); [U.W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep $after
}
$h = (Titled 'Advanced Trackpad').MainWindowHandle
# The overlay, twice: it once stayed on the screen for good, and could also fail to come back.
$o = [U.W]::FindWindow([IntPtr]::Zero, 'Advanced Trackpad overlay')
function Overlay($up) { foreach ($i in 1..50) { if ([U.W]::IsWindowVisible($o) -eq $up) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
Check 'the overlay starts hidden' ($o -ne [IntPtr]::Zero -and -not [U.W]::IsWindowVisible($o))
Click $h 475 253
foreach ($n in 1, 2) {
  # "Try it" acts after a moment, so watch for it from the click on.
  Click $h 203 342 0
  Check "the overlay shows ($n)" (Overlay $true)
  Check "and goes away by itself ($n)" (Overlay $false)
}
# Changing how it looks shows it straight away. Halfway along the transparency slider:
# (It sits at a fixed distance from the middle, and a small screen makes the window narrower. The tabs are pushed
# left by the "not supported" message this PC gets, so they're measured from the right.)
$r = [int[]]::new(4); $null = [U.W]::GetClientRect($h, $r); $mid = [int]($r[2] / 2)
Click $h 550 33
$json = "$env:APPDATA\com.abanoubnasser.advanced-trackpad\settings.json"
$bad = @()
foreach ($to in @(163, 0.4), @(203, 0.6), @(123, 0.2), @(163, 0.4)) {
  Click $h ($mid - $to[0]) 292 0
  $up = Overlay $true; $gone = Overlay $false; $clear = (Get-Content $json -Raw | ConvertFrom-Json).hud.transparency
  $line = "transparency $($to[1]): saved $clear, overlay shown $up, gone $gone"; "     $line"
  if (-not $up -or -not $gone -or [Math]::Abs($clear - $to[1]) -gt 0.08) { $bad += $line; Shot "overlay$($bad.Count)" }
}
Check "changing the transparency saves it and shows the overlay ($($bad -join '; '))" (-not $bad)
Click $h 73 32
Check 'its own minimize button works' ([U.W]::IsIconic($h))
Start-Process $exe; Start-Sleep 3
Check 'opening it again brings it back' (-not [U.W]::IsIconic($h))
Click $h 35 32
Check 'its own close button closes the window, not the program' ((App) -and (App).MainWindowTitle -ne 'Advanced Trackpad')
Check 'still one copy running' (@(Get-Process advanced-trackpad | Where-Object Path -eq $exe).Count -eq 1)

Check 'silent removal succeeds' ((Run $exe '--uninstall --silent') -eq 0)
Start-Sleep 10
Check 'nothing left running' (-not (App))
Check 'files and entries are gone' (-not ((Test-Path (Split-Path $exe)) -or (Test-Path $start) -or (Test-Path $un) -or (Get-ItemProperty $run).'Advanced Trackpad'))
Check 'settings are kept' (Test-Path "$env:APPDATA\com.abanoubnasser.advanced-trackpad\settings.json")

# Smart App Control's refusal, made with a rule of our own: Windows runs the setup file but not the copy it installs.
Check 'installs again' ((Run $setup '--silent') -eq 0)
Start-Sleep 5
$kept = App
$dir = Split-Path $exe
$id = powershell -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\block.ps1" "$dir\*.new" "$pwd" | Select-Object -Last 1
if (-not (Test-Path "$pwd\$id.cip")) { throw "The rule wasn't made: $id" }
CiTool --update-policy "$pwd\$id.cip" -json
Start-Sleep 5
try {
  Check 'a blocked update says so' ((Run $setup '--silent --update') -eq 4551)
  Check 'and leaves the running version alone' ((App).Id -eq $kept.Id -and -not (Test-Path "$dir\*.new"))
  $null = Run $exe '--uninstall --silent'
  Start-Sleep 10
  Check 'a blocked install says so' ((Run $setup '--silent') -eq 4551)
  Check 'and leaves nothing behind' (-not ((Test-Path $dir) -or (Test-Path $start) -or (Test-Path $desk) -or (Test-Path $un) -or (Get-ItemProperty $run).'Advanced Trackpad'))
} finally { CiTool --remove-policy $id -json | Out-Null }
