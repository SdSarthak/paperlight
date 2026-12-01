; Paperlight installer hooks (per-user, no admin).
; Tauri's fileAssociations writes HKCU\Software\Classes\.pdf + the Paperlight.Pdf ProgId.
; These hooks add what Windows needs for Paperlight to be listed in Settings > Default apps,
; and remove all of it again on uninstall.

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "Software\Classes\.pdf\OpenWithProgids" "Paperlight.Pdf" ""
  WriteRegStr HKCU "Software\Classes\Applications\paperlight.exe" "FriendlyAppName" "Paperlight"
  WriteRegStr HKCU "Software\Classes\Applications\paperlight.exe\SupportedTypes" ".pdf" ""
  WriteRegStr HKCU "Software\Classes\Applications\paperlight.exe\shell\open\command" "" '"$INSTDIR\paperlight.exe" "%1"'
  WriteRegStr HKCU "Software\Paperlight\Capabilities" "ApplicationName" "Paperlight"
  WriteRegStr HKCU "Software\Paperlight\Capabilities" "ApplicationDescription" "A light, fast PDF viewer and editor."
  WriteRegStr HKCU "Software\Paperlight\Capabilities" "ApplicationIcon" '"$INSTDIR\paperlight.exe",0'
  WriteRegStr HKCU "Software\Paperlight\Capabilities\FileAssociations" ".pdf" "Paperlight.Pdf"
  WriteRegStr HKCU "Software\RegisteredApplications" "Paperlight" "Software\Paperlight\Capabilities"
  ; tell Explorer associations changed (SHCNE_ASSOCCHANGED)
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; WebView2 cache and the optional timing log (settings and signatures in %APPDATA% are kept)
  RMDir /r "$LOCALAPPDATA\app.paperlight.desktop"
  DeleteRegValue HKCU "Software\Classes\.pdf\OpenWithProgids" "Paperlight.Pdf"
  DeleteRegKey HKCU "Software\Classes\Applications\paperlight.exe"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Paperlight"
  DeleteRegKey HKCU "Software\Paperlight"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
