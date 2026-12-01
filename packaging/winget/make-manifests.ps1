# Writes the winget manifests for a published GitHub release into packaging\out\winget\.
# The installer's SHA-256 is read from the release's SHA256SUMS.txt, so run this after the
# release is published. Then submit, either with wingetcreate (opens the pull request to
# microsoft/winget-pkgs for you):
#     wingetcreate submit --token <your GitHub token> packaging\out\winget\manifests\s\SdSarthak\Paperlight\<version>
# or by forking microsoft/winget-pkgs and copying the folder into manifests\s\SdSarthak\Paperlight.
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = "Stop"
$repo = "SdSarthak/paperlight"
$tag = "v$Version"
$setup = "Paperlight_${Version}_x64-setup.exe"
$url = "https://github.com/$repo/releases/download/$tag/$setup"

# Release files come back as binary content (bytes in Windows PowerShell): save, then read as text.
$tmp = [IO.Path]::GetTempFileName()
Invoke-WebRequest "https://github.com/$repo/releases/download/$tag/SHA256SUMS.txt" -UseBasicParsing -OutFile $tmp
$sums = Get-Content $tmp -Raw
Remove-Item $tmp
$line = ($sums -split "`n") | Where-Object { $_ -match [regex]::Escape($setup) }
if (-not $line) { throw "$setup is not listed in SHA256SUMS.txt of $tag" }
$sha = ($line -split "\s+")[0].ToUpper()

$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root "out\winget\manifests\s\SdSarthak\Paperlight\$Version"
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($t in Get-ChildItem (Join-Path $PSScriptRoot "templates") -Filter *.yaml) {
  $text = (Get-Content $t.FullName -Raw).Replace("{VERSION}", $Version).Replace("{URL}", $url).Replace("{SHA256}", $sha)
  # winget-pkgs wants UTF-8 without BOM
  [IO.File]::WriteAllText((Join-Path $out $t.Name), $text, (New-Object Text.UTF8Encoding $false))
}
"manifests written to $out (installer SHA-256 $sha)"
if (Get-Command winget -ErrorAction SilentlyContinue) { winget validate --manifest $out }
