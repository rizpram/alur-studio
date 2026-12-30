# Install the finished .exe on a machine without FFmpeg, open the app the way
# a user does, run the native self-test in the installed copy, uninstall.
param([Parameter(Mandatory)] [string] $Installer, [Parameter(Mandatory)] [string] $Media, [string] $Out = "work\installed")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$Media = (Resolve-Path $Media).Path
$dir = "$env:LOCALAPPDATA\Alur Studio"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Alur Studio.lnk"

function Save-Screen($name) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  [System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save("$Out\$name.png")
  $small = New-Object System.Drawing.Bitmap $bmp, 960, ([int]($b.Height * 960 / $b.Width))
  $ms = New-Object System.IO.MemoryStream
  $small.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
  # artifacts are not reachable from every reviewer's network
  Write-Host "$name-BASE64-BEGIN"; Write-Host ([Convert]::ToBase64String($ms.ToArray())); Write-Host "$name-BASE64-END"
}

# only Windows itself on PATH, so nothing on this machine can help the app
$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot;$env:SystemRoot\System32\WindowsPowerShell\v1.0"
$env:FFMPEG_DIR = $null
if (Get-Command ffmpeg, ffprobe -ErrorAction SilentlyContinue) { throw "ffmpeg is still on PATH" }

$t = Get-Date
$p = Start-Process -FilePath (Resolve-Path $Installer).Path -ArgumentList "/S" -PassThru -Wait
if ($p.ExitCode -ne 0) { throw "installer exit code $($p.ExitCode)" }
Write-Host "installed in $([int]((Get-Date) - $t).TotalSeconds) s"
$files = Get-ChildItem $dir -Recurse -File
$files | ForEach-Object { "{0,12:N0}  {1}" -f $_.Length, $_.FullName.Substring($dir.Length + 1) } | Write-Host
Write-Host ("total {0:N0} MB" -f (($files | Measure-Object Length -Sum).Sum / 1MB))
foreach ($f in "alur-app.exe", "ffmpeg.exe", "ffprobe.exe", "lisensi\GPL-3.0.txt", "lisensi\SUMBER-KODE.txt", "lisensi\PUSTAKA-RUST.txt") {
  if (-not (Test-Path "$dir\$f")) { throw "$f is not installed" }
}
if (-not (Test-Path $link)) { throw "no Start menu entry" }

# 1. open it from the Start menu entry and close it again
Start-Process $link
$p = $null
for ($i = 0; $i -lt 60 -and -not $p; $i++) { Start-Sleep 1; $p = Get-Process alur-app -ErrorAction SilentlyContinue | Where-Object MainWindowTitle }
if (-not $p) { throw "no window after 60 s" }
Start-Sleep 5
Save-Screen "START"
if ($p.Path -ne "$dir\alur-app.exe") { throw "wrong program: $($p.Path)" }
Write-Host "window: $($p.MainWindowTitle)"
$null = $p.CloseMainWindow()
if (-not $p.WaitForExit(15000)) { throw "the app does not close" }

# 2. import, proxy, playback, export in three codecs, all six screens
$env:ALUR_VIEWER_SELFTEST = "$Out\report.json"
$env:ALUR_SELFTEST_MEDIA = $Media
$p = Start-Process -FilePath "$dir\alur-app.exe" -PassThru
$null = $p.Handle  # keeps ExitCode readable after exit
for ($i = 0; $i -lt 300; $i++) { if ((Test-Path "$Out\report.hold") -or $p.HasExited) { break }; Start-Sleep 1 }
if (-not $p.HasExited) {
  Start-Sleep 2
  Save-Screen "SELFTEST"
  $p.Refresh()
  $loaded = $p.Modules.FileName | Sort-Object -Unique
}
if (-not $p.WaitForExit(120000)) { throw "self-test does not end" }
Get-Content "$Out\report.json" | Write-Host
if ($p.ExitCode -ne 0) { throw "self-test failed" }
$r = Get-Content "$Out\report.json" -Raw | ConvertFrom-Json
foreach ($f in $r.ffmpeg) { if (-not $f.StartsWith($dir, "OrdinalIgnoreCase")) { throw "uses $f" } }
$own = $loaded | Where-Object { $_.StartsWith($dir, "OrdinalIgnoreCase") }
$other = $loaded | Where-Object { -not $_.StartsWith($dir, "OrdinalIgnoreCase") -and -not $_.StartsWith($env:SystemRoot, "OrdinalIgnoreCase") }
Write-Host "loaded from the package:"; $own | Write-Host
Write-Host "loaded from elsewhere (WebView2 expected):"; $other | Write-Host
if (-not ($own -match "avcodec")) { throw "avcodec did not come from the package" }
if ($other | Where-Object { $_ -notmatch "\\Microsoft\\EdgeWebView\\" }) { throw "loads something that the package does not carry" }

# 3. uninstall: the app goes, the project stays
Remove-Item Env:ALUR_VIEWER_SELFTEST, Env:ALUR_SELFTEST_MEDIA
Start-Process "$dir\uninstall.exe" -ArgumentList "/S" -Wait
for ($i = 0; $i -lt 30 -and (Test-Path "$dir\alur-app.exe"); $i++) { Start-Sleep 1 }
if (Test-Path "$dir\alur-app.exe") { throw "uninstall left the app" }
if (Test-Path $link) { throw "uninstall left the Start menu entry" }
if (-not (Get-ChildItem $Out -Recurse -Filter "*selftest-h264.mp4")) { throw "uninstall touched the project folder" }
Write-Host "OK: install, open, edit, export and uninstall work without FFmpeg on this machine"
