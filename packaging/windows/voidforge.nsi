; VoidForge Windows installer (per-machine, needs admin). Build: makensis -DVER=1.0.0 packaging/windows/voidforge.nsi
Unicode true
!ifndef VER
  !define VER "1.0.0"
!endif
!ifndef SRC
  !define SRC "..\.."
!endif
Name "VoidForge ${VER}"
OutFile "${SRC}\dist\VoidForge_${VER}_x64-setup.exe"
InstallDir "$PROGRAMFILES64\VoidForge"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "VoidForge"
  SetRegView 64
  SetOutPath "$INSTDIR"
  File "${SRC}\app\src-tauri\target\x86_64-pc-windows-gnu\release\voidforge-gui.exe"
  File "${SRC}\app\src-tauri\target\x86_64-pc-windows-gnu\release\WebView2Loader.dll"
  File "${SRC}\target\x86_64-pc-windows-gnu\release\voidforge-helper.exe"
  File "${SRC}\target\x86_64-pc-windows-gnu\release\voidforge.exe"
  File "${SRC}\README.md"
  File "${SRC}\USER_GUIDE.md"
  File "${SRC}\SECURITY.md"
  File "${SRC}\RECOVERY.md"
  CreateDirectory "$APPDATA\Microsoft\Windows\Start Menu\Programs\VoidForge"
  SetShellVarContext all
  CreateDirectory "$SMPROGRAMS\VoidForge"
  CreateShortcut "$SMPROGRAMS\VoidForge\VoidForge.lnk" "$INSTDIR\voidforge-gui.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidForge" "DisplayName" "VoidForge"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidForge" "DisplayVersion" "${VER}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidForge" "UninstallString" '"$INSTDIR\uninstall.exe"'
  ; the audit log directory is created by the helper (admin-only); the installer never touches disks
SectionEnd

Section "Uninstall"
  SetRegView 64
  SetShellVarContext all
  Delete "$INSTDIR\voidforge-gui.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\voidforge-helper.exe"
  Delete "$INSTDIR\voidforge.exe"
  Delete "$INSTDIR\*.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\VoidForge\VoidForge.lnk"
  RMDir "$SMPROGRAMS\VoidForge"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidForge"
  ; audit logs under %ProgramData%\VoidForge are evidence: intentionally kept
SectionEnd
