# Launch Paperlight, wait, capture its window to a PNG, then close it (dev helper).
# usage: tools/shot.ps1 -Exe <paperlight.exe> -Out <png> [-File <pdf>] [-Wait 3] [-Keep]
param(
  [string]$Exe = "$PSScriptRoot\..\target\release\paperlight.exe",
  [string]$Out = "$env:TEMP\paperlight\shot.png",
  [string[]]$File = @(),
  [double]$Wait = 3,
  [switch]$Keep
)
# The machine-wide LIB points at a missing SDK folder, which breaks Add-Type compilation.
$env:LIB = $null
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
}
"@
[void][W]::SetProcessDPIAware()
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
$env:PAPERLIGHT_PERF = "1"
$p = Start-Process -FilePath $Exe -ArgumentList $File -PassThru
$deadline = (Get-Date).AddSeconds(15)
while ($p.MainWindowHandle -eq 0 -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 100; $p.Refresh() }
Start-Sleep -Milliseconds ([int]($Wait * 1000))
$h = $p.MainWindowHandle
[void][W]::SetForegroundWindow($h)
Start-Sleep -Milliseconds 300
$r = New-Object W+RECT
[void][W]::GetWindowRect($h, [ref]$r)
$w = $r.R - $r.L; $hh = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $hh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
# PW_RENDERFULLCONTENT = 2 captures WebView2 content even when partly covered
[void][W]::PrintWindow($h, $hdc, 2)
$g.ReleaseHdc($hdc)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
"saved $Out ($w x $hh), pid $($p.Id)"
if (-not $Keep) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
