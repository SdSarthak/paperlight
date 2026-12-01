# Flip the Windows "app mode" (light/dark) for the live-theme test, and restore it afterwards.
# The original value is kept in %TEMP%\paperlight\theme-orig.txt so restore only undoes our change.
param([ValidateSet("flip", "dark", "light", "restore")][string]$Mode)
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
$marker = Join-Path $env:TEMP "paperlight\theme-orig.txt"
$env:LIB = $null
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class B {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, UIntPtr w, string l, uint f, uint t, out UIntPtr r);
}
"@
function Notify {
  $r = [UIntPtr]::Zero
  # HWND_BROADCAST, WM_SETTINGCHANGE, "ImmersiveColorSet"
  [void][B]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [UIntPtr]::Zero, "ImmersiveColorSet", 2, 3000, [ref]$r)
}
if ($Mode -ne "restore") {
  $orig = (Get-ItemProperty $key).AppsUseLightTheme
  New-Item -ItemType Directory -Force (Split-Path $marker) | Out-Null
  # keep the first original if a previous run never restored
  if (-not (Test-Path $marker)) { Set-Content -Path $marker -Value $orig }
  $new = switch ($Mode) { "dark" { 0 } "light" { 1 } default { [int](-not [bool]$orig) } }
  Set-ItemProperty $key AppsUseLightTheme $new
  Notify
  "orig=$orig now=$((Get-ItemProperty $key).AppsUseLightTheme)"
} else {
  if (Test-Path $marker) {
    $orig = [int](Get-Content $marker)
    Set-ItemProperty $key AppsUseLightTheme $orig
    Remove-Item $marker
    Notify
    "restored=$orig"
  } else { "nothing to restore" }
}
