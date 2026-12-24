# Nainstaluje vydání, vytvoří v aplikaci video ze zkušebních fotek a zase ho odinstaluje.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Okno {
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
}
'@
$ven = New-Item -ItemType Directory -Force zkouska
Set-DisplayResolution -Width 1920 -Height 1080 -Force -ErrorAction SilentlyContinue
function Snimek($jmeno) {
    $r = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $b = [Drawing.Bitmap]::new($r.Width, $r.Height)
    [Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size)
    $b.Save("$ven\$jmeno.png")
}
function Klik($x, $y) {
    [void][Okno]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 300
    [Okno]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 80; [Okno]::mouse_event(4, 0, 0, 0, 0)
}

gh release download $env:VYDANI --repo $env:GITHUB_REPOSITORY --dir stazeno --pattern '*Windows*'
$instalator = Get-Item stazeno\*instalace.exe
$p = Start-Process $instalator -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode) { throw "Instalace skončila kódem $($p.ExitCode)." }
$exe = "$env:LOCALAPPDATA\Programs\TimeLapse\TimeLapse.exe"
$klic = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\TimeLapse'
if (!(Test-Path $exe) -or !(Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\TimeLapse.lnk")) { throw 'Chybí program nebo zástupce.' }
"Nainstalováno $((Get-ItemProperty $klic).DisplayVersion)"

$fotky = New-Item -ItemType Directory -Force "$env:TEMP\Zkušební fotky"
foreach ($i in 0..29) {
    $b = [Drawing.Bitmap]::new(1500, 1000); $g = [Drawing.Graphics]::FromImage($b)
    $g.Clear([Drawing.Color]::FromArgb(70, 120, 170 + 2 * $i))
    $n = [Random]::new(1)
    foreach ($j in 0..400) {
        $s = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb($n.Next(256), $n.Next(256), $n.Next(256)))
        $g.FillRectangle($s, $n.Next(1500) + 4 * ($i % 3), $n.Next(1000) + 3 * ($i % 2), 20 + $n.Next(60), 20 + $n.Next(60))
    }
    $b.Save(("$fotky\foto-{0:000}.jpg" -f $i), [Drawing.Imaging.ImageFormat]::Jpeg)
}

$a = Start-Process $exe -ArgumentList "`"$fotky`"" -PassThru
Start-Sleep 12; $a.Refresh()
if ($a.HasExited) { throw "Aplikace skončila kódem $($a.ExitCode)." }
[void][Okno]::ShowWindow($a.MainWindowHandle, 3); [void][Okno]::SetForegroundWindow($a.MainWindowHandle)
Start-Sleep 3; Snimek '1-import'
[Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 12; Snimek '2-projekt'
[Windows.Forms.SendKeys]::SendWait('^e'); Start-Sleep 8; Snimek '3-export'
$o = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
Klik ($o.Right - 170) ($o.Bottom - 55)
$start = Get-Date
do {
    Start-Sleep 2
    $video = Get-ChildItem ([Environment]::GetFolderPath('MyVideos')) -Filter Zku*.mp4 -ErrorAction SilentlyContinue
} until ($video -or ((Get-Date) - $start).TotalSeconds -gt 180)
"Export trval {0:0} s, jader {1}." -f ((Get-Date) - $start).TotalSeconds, $env:NUMBER_OF_PROCESSORS
Start-Sleep 3; Snimek '4-hotovo'
$video | Copy-Item -Destination $ven
$a.Refresh(); $zije = !$a.HasExited
Stop-Process -Id $a.Id -ErrorAction SilentlyContinue; Start-Sleep 2

$p = Start-Process "$env:LOCALAPPDATA\Programs\TimeLapse\Odinstalovat.exe" -ArgumentList '/S' -Wait -PassThru
Start-Sleep 5
if ((Test-Path $exe) -or (Test-Path $klic)) { throw 'Odinstalace něco nechala.' }
if (!$zije) { throw 'Aplikace během zkoušky spadla.' }
if (!$video) { throw 'Export nevytvořil video.' }
"Video: $($video.Name), $($video.Length) B"
