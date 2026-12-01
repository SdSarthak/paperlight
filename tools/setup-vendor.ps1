# Recreate vendor\mupdf-rs: the pinned mupdf-rs commit + Paperlight's patch.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$dir = Join-Path $root "vendor\mupdf-rs"
if (-not (Test-Path $dir)) {
  git clone https://github.com/messense/mupdf-rs $dir
}
git -C $dir checkout 80e7792bc1b1b620fa03816fccf02ab4b7db7a1b
git -C $dir submodule update --init --recursive --depth 1
git -C $dir apply --whitespace=nowarn (Join-Path $root "vendor\patches\paperlight-mupdf-rs.patch")
# MuPDF 1.27.2 bug: Doc.getField / Doc.resetForm call pdf_dict_getl without its NULL terminator,
# so on MSVC x64 getField always returns null and every form script fails (fixed upstream later).
git -C (Join-Path $dir "mupdf-sys\mupdf") apply --whitespace=nowarn (Join-Path $root "vendor\patches\mupdf-1.27.2-js-getfield.patch")
"vendor ready: $dir"
