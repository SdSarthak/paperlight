# Builds the Microsoft Store package (unsigned .msix: the Store signs it on submission).
#   1. Partner Center (free individual account): reserve the app name "Paperlight".
#   2. Product identity page: copy Package/Identity/Name, Package/Identity/Publisher and
#      Package/Properties/PublisherDisplayName.
#   3. packaging\msix\make-msix.ps1 -Version 1.0.0 -IdentityName "<Name>" -Publisher "CN=<...>" -PublisherDisplayName "<...>"
#   4. Upload packaging\out\msix\Paperlight_<version>_x64.msix in a new Partner Center submission.
# -Exe defaults to target\release\paperlight.exe; pass the exe from the release's portable zip to
# package exactly the published build.
param(
  [Parameter(Mandatory)][string]$Version,
  [Parameter(Mandatory)][string]$IdentityName,
  [Parameter(Mandatory)][string]$Publisher,
  [Parameter(Mandatory)][string]$PublisherDisplayName,
  [string]$Exe
)
$ErrorActionPreference = "Stop"
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
if (-not $Exe) { $Exe = Join-Path $root "target\release\paperlight.exe" }
if (-not (Test-Path $Exe)) { throw "paperlight.exe not found: $Exe" }

$out = Join-Path $root "packaging\out\msix"
$stage = Join-Path $out "stage"
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $stage "Assets") | Out-Null
Copy-Item $Exe (Join-Path $stage "paperlight.exe")
Copy-Item (Join-Path $root "LICENSE"), (Join-Path $root "THIRD-PARTY-NOTICES.md") $stage

# Logos from the 1024 px app icon (tiles get transparent padding, as Windows expects).
Add-Type -AssemblyName System.Drawing
$src = [System.Drawing.Image]::FromFile((Join-Path $root "src-tauri\icons\app-icon.png"))
function Write-Logo([string]$name, [int]$w, [int]$h, [double]$fill) {
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.Clear([System.Drawing.Color]::Transparent)
  $s = [int]([Math]::Min($w, $h) * $fill)
  $g.DrawImage($src, [int](($w - $s) / 2), [int](($h - $s) / 2), $s, $s)
  $g.Dispose()
  $bmp.Save((Join-Path $stage "Assets\$name"), [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
}
Write-Logo "StoreLogo.png" 50 50 1.0
Write-Logo "Square44x44Logo.png" 44 44 1.0
Write-Logo "Square150x150Logo.png" 150 150 0.66
Write-Logo "Wide310x150Logo.png" 310 150 0.66
$src.Dispose()

$parts = $Version.Split(".")
while ($parts.Count -lt 4) { $parts += "0" }
$manifest = (Get-Content (Join-Path $PSScriptRoot "AppxManifest.template.xml") -Raw).
  Replace("{IDENTITY_NAME}", $IdentityName).
  Replace("{PUBLISHER}", [Security.SecurityElement]::Escape($Publisher)).
  Replace("{PUBLISHER_DISPLAY_NAME}", [Security.SecurityElement]::Escape($PublisherDisplayName)).
  Replace("{VERSION4}", ($parts[0..3] -join "."))
[IO.File]::WriteAllText((Join-Path $stage "AppxManifest.xml"), $manifest, (New-Object Text.UTF8Encoding $false))

$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $makeappx) { throw "makeappx.exe not found: install a Windows 10/11 SDK" }
$msix = Join-Path $out "Paperlight_${Version}_x64.msix"
& $makeappx.FullName pack /d $stage /p $msix /o
if ($LASTEXITCODE -ne 0) { throw "makeappx failed ($LASTEXITCODE)" }
"package: $msix (unsigned; upload it to Partner Center, which signs it)"
