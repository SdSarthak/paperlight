# Recreate vendor\mupdf-rs: the pinned mupdf-rs commit + Paperlight's patches. Safe to run again:
# a complete, patched copy is left alone; anything else (e.g. an interrupted clone) is rebuilt.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$dir = Join-Path $root "vendor\mupdf-rs"
$pinned = "80e7792bc1b1b620fa03816fccf02ab4b7db7a1b"
$rsPatch = Join-Path $root "vendor\patches\paperlight-mupdf-rs.patch"
$muPatch = Join-Path $root "vendor\patches\mupdf-1.27.2-js-getfield.patch"

# Windows PowerShell 5.1 turns anything a native tool prints on stderr (git's progress, for one)
# into a terminating error under "Stop". Judge native tools by their exit code instead.
function Invoke-Git {
  $ErrorActionPreference = "Continue"
  & git @args 2>&1 | ForEach-Object { "$_" }
  if ($LASTEXITCODE -ne 0) { throw "git $($args -join ' ') failed (exit $LASTEXITCODE)" }
}
function Test-Applied([string]$repo, [string]$patch) {
  $ErrorActionPreference = "Continue"
  & git -C $repo apply --check -R $patch 2>&1 | Out-Null
  return $LASTEXITCODE -eq 0
}

$mupdf = Join-Path $dir "mupdf-sys\mupdf"
if ((Test-Path (Join-Path $mupdf "source")) -and (Test-Applied $dir $rsPatch) -and (Test-Applied $mupdf $muPatch)) {
  "vendor already set up: $dir"
  return
}
if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
Invoke-Git clone https://github.com/messense/mupdf-rs $dir
Invoke-Git -C $dir checkout $pinned
Invoke-Git -C $dir submodule update --init --recursive --depth 1
Invoke-Git -C $dir apply --whitespace=nowarn $rsPatch
# MuPDF 1.27.2 bug: Doc.getField / Doc.resetForm call pdf_dict_getl without its NULL terminator,
# so on MSVC x64 getField always returns null and every form script fails (fixed upstream later).
Invoke-Git -C $mupdf apply --whitespace=nowarn $muPatch
"vendor ready: $dir"
