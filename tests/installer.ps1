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
Check 'still one copy running' (@(Get-Process advanced-trackpad | Where-Object Path -eq $exe).Count -eq 1)

Check 'silent removal succeeds' ((Run $exe '--uninstall --silent') -eq 0)
Start-Sleep 10
Check 'nothing left running' (-not (App))
Check 'files and entries are gone' (-not ((Test-Path (Split-Path $exe)) -or (Test-Path $start) -or (Test-Path $un) -or (Get-ItemProperty $run).'Advanced Trackpad'))
Check 'settings are kept' (Test-Path "$env:APPDATA\com.abanoubnasser.advanced-trackpad\settings.json")
