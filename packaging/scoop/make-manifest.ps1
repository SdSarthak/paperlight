# Writes bucket\paperlight.json for a published GitHub release into packaging\out\scoop\.
# Copy it into your bucket repo (e.g. SdSarthak/scoop-bucket, folder bucket\). Users then run:
#     scoop bucket add sdsarthak https://github.com/SdSarthak/scoop-bucket
#     scoop install paperlight
# Later versions can be picked up by the manifest's checkver/autoupdate (scoop's Excavator action).
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = "Stop"
$repo = "SdSarthak/paperlight"
$zip = "Paperlight_${Version}_x64-portable.zip"
# Release files come back as binary content (bytes in Windows PowerShell): save, then read as text.
$tmp = [IO.Path]::GetTempFileName()
Invoke-WebRequest "https://github.com/$repo/releases/download/v$Version/SHA256SUMS.txt" -UseBasicParsing -OutFile $tmp
$sums = Get-Content $tmp -Raw
Remove-Item $tmp
$line = ($sums -split "`n") | Where-Object { $_ -match [regex]::Escape($zip) }
if (-not $line) { throw "$zip is not listed in SHA256SUMS.txt of v$Version" }
$sha = ($line -split "\s+")[0].ToLower()
$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root "out\scoop\bucket"
New-Item -ItemType Directory -Force $out | Out-Null
$text = (Get-Content (Join-Path $PSScriptRoot "paperlight.json") -Raw).Replace("{VERSION}", $Version).Replace("{SHA256}", $sha)
[IO.File]::WriteAllText((Join-Path $out "paperlight.json"), $text, (New-Object Text.UTF8Encoding $false))
"written: $(Join-Path $out 'paperlight.json') (zip SHA-256 $sha)"
