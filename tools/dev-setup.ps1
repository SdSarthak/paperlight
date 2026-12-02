# Gets a checkout ready to build (and, with -Tests, to run the test suites). Run it after cloning,
# after clean-up, or whenever a build complains that something is missing. Safe to run again.
#   tools\dev-setup.ps1             # build: checks tools, MuPDF bindings, npm packages
#   tools\dev-setup.ps1 -Tests      # + Python test packages, tauri-driver, Edge WebDriver, test files
#   tools\dev-setup.ps1 -CheckOnly  # only report what is present or missing; download nothing
param([switch]$Tests, [switch]$CheckOnly, [string]$LibclangPath)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$problems = @()

function Have($cmd) { [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }
if (-not (Have cargo)) { $problems += "Rust is missing: install it from https://rustup.rs (MSVC toolchain)." }
if (-not (Have node)) { $problems += "Node.js is missing: install Node.js 22 from https://nodejs.org." }
if (-not (Have git)) { $problems += "Git is missing: https://git-scm.com." }
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = if (Test-Path $vswhere) { & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath } else { $null }
if (-not $vs) { $problems += "Visual Studio 2022 (or Build Tools) with 'Desktop development with C++' is missing." }

# libclang (for the MuPDF bindings): an explicit path, LIBCLANG_PATH, the local cargo config, or a standard LLVM install
$localCfg = Join-Path $root "src-tauri\.cargo\config.toml"
$libclang = $LibclangPath
if (-not $libclang -and $env:LIBCLANG_PATH) { $libclang = $env:LIBCLANG_PATH }
if (-not $libclang -and (Test-Path $localCfg) -and ((Get-Content $localCfg -Raw) -match 'LIBCLANG_PATH\s*=\s*"([^"]+)"')) { $libclang = $Matches[1] -replace '\\\\', '\' }
if (-not $libclang -and (Test-Path "$env:ProgramFiles\LLVM\bin\libclang.dll")) { $libclang = "$env:ProgramFiles\LLVM\bin" }
if (-not $libclang -or -not (Test-Path (Join-Path $libclang "libclang.dll"))) {
  $problems += "libclang.dll not found: install LLVM (https://github.com/llvm/llvm-project/releases, or 'winget install LLVM.LLVM'), or pass -LibclangPath <folder with libclang.dll>."
} elseif (-not (Test-Path $localCfg) -and $libclang -ne "$env:ProgramFiles\LLVM\bin") {
  New-Item -ItemType Directory -Force (Split-Path $localCfg) | Out-Null
  # UTF-8 without BOM: Cargo's TOML parser does not accept a byte-order mark
  [IO.File]::WriteAllText($localCfg, "[env]`nLIBCLANG_PATH = `"$($libclang -replace '\\', '\\')`"`n", (New-Object Text.UTF8Encoding $false))
  "wrote $localCfg (this PC only, git-ignored)"
}
if ($problems) { $problems | ForEach-Object { "MISSING: $_" }; throw "Install the missing tools above, then run this again." }
if ($CheckOnly) {
  "tools: Rust $((cargo --version) -replace '^cargo ',''), Node $(node --version), Visual Studio at $vs, libclang in $libclang"
  "MuPDF bindings (vendor\mupdf-rs): " + $(if (Test-Path (Join-Path $root "vendor\mupdf-rs\mupdf-sys\mupdf\source")) { "present" } else { "not fetched yet (dev-setup.ps1 fetches them)" })
  "npm packages (node_modules): " + $(if (Test-Path (Join-Path $root "node_modules\@tauri-apps")) { "present" } else { "not installed yet (dev-setup.ps1 installs them)" })
  return
}

# Windows PowerShell 5.1 treats any stderr output of a native tool (npm warnings, pip notices) as a
# terminating error under "Stop": run native tools through this and judge them by exit code.
function Invoke-Native {
  $ErrorActionPreference = "Continue"
  $exe = $args[0]
  $rest = @($args | Select-Object -Skip 1)   # always an array: a lone string would splat per character
  & $exe @rest 2>&1 | ForEach-Object { "$_" }
  if ($LASTEXITCODE -ne 0) { throw "$exe $($rest -join ' ') failed (exit $LASTEXITCODE)" }
}

& (Join-Path $PSScriptRoot "setup-vendor.ps1")   # leaves a complete copy alone
Invoke-Native npm ci
"build ready: npx tauri build   (installer in target\release\bundle\nsis\)"

if ($Tests) {
  Invoke-Native python -m pip install --quiet pymupdf pypdf python-docx openpyxl python-pptx pillow selenium
  if (-not (Have tauri-driver)) { Invoke-Native cargo install tauri-driver --locked }
  # Edge WebDriver must match the installed WebView2 runtime exactly.
  $wv = (Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application" -Directory |
         Where-Object { $_.Name -match '^\d+\.' } | Sort-Object { [version]$_.Name } | Select-Object -Last 1).Name
  $drv = Join-Path $env:TEMP "paperlight\driver"
  $have = if (Test-Path "$drv\msedgedriver.exe") { (Get-Item "$drv\msedgedriver.exe").VersionInfo.ProductVersion } else { "" }
  if ($have -ne $wv) {
    New-Item -ItemType Directory -Force $drv | Out-Null
    $zip = Join-Path $drv "edgedriver.zip"
    Invoke-WebRequest "https://msedgedriver.microsoft.com/$wv/edgedriver_win64.zip" -OutFile $zip -UseBasicParsing
    Expand-Archive $zip -DestinationPath $drv -Force
    Remove-Item $zip
    $sig = Get-AuthenticodeSignature "$drv\msedgedriver.exe"
    if ($sig.Status -ne "Valid") { Remove-Item "$drv\msedgedriver.exe"; throw "msedgedriver.exe signature is $($sig.Status); removed it" }
  }
  "Edge WebDriver $wv ready"
  Invoke-Native python -I (Join-Path $PSScriptRoot "make-fixtures.py") --huge
  "tests ready: python -I tests\e2e\run_e2e.py [groups]"
}
