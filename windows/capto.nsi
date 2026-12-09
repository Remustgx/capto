; Installeur Windows de Capto (construit depuis Ubuntu par construire-windows.sh)
Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef SOURCE
  !define SOURCE "../target/windows/paquet"
!endif

Name "Capto ${VERSION}"
OutFile "../Capto-${VERSION}-installeur.exe"
InstallDir "$LOCALAPPDATA\Programs\Capto"
InstallDirRegKey HKCU "Software\Capto" "Dossier"
RequestExecutionLevel user          ; aucun droit administrateur nécessaire
SetCompressor /SOLID lzma

!define MUI_ICON "${SOURCE}\capto.ico"
!define MUI_UNICON "${SOURCE}\capto.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\capto.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Lancer Capto"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"

Section "Capto"
  ; Fermer un Capto déjà ouvert (mise à jour).
  nsExec::Exec 'taskkill /IM capto.exe /F'
  SetOutPath "$INSTDIR"
  File "${SOURCE}\capto.exe"
  File "${SOURCE}\capto.ico"
  File /nonfatal "${SOURCE}\ffmpeg.exe"
  File /nonfatal "${SOURCE}\ffprobe.exe"
  File /nonfatal "${SOURCE}\ffplay.exe"
  File /nonfatal "${SOURCE}\LICENCE-ffmpeg.txt"

  CreateShortcut "$SMPROGRAMS\Capto.lnk" "$INSTDIR\capto.exe" "--principale" "$INSTDIR\capto.ico"
  CreateShortcut "$DESKTOP\Capto.lnk" "$INSTDIR\capto.exe" "--principale" "$INSTDIR\capto.ico"

  WriteUninstaller "$INSTDIR\desinstaller.exe"
  WriteRegStr HKCU "Software\Capto" "Dossier" "$INSTDIR"
  !define DESINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Capto"
  WriteRegStr HKCU "${DESINST}" "DisplayName" "Capto"
  WriteRegStr HKCU "${DESINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${DESINST}" "Publisher" "Rémi"
  WriteRegStr HKCU "${DESINST}" "DisplayIcon" "$INSTDIR\capto.ico"
  WriteRegStr HKCU "${DESINST}" "UninstallString" '"$INSTDIR\desinstaller.exe"'
  WriteRegDWORD HKCU "${DESINST}" "NoModify" 1
  WriteRegDWORD HKCU "${DESINST}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM capto.exe /F'
  Delete "$SMPROGRAMS\Capto.lnk"
  Delete "$DESKTOP\Capto.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Capto"
  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "Software\Capto"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Capto"
  ; Les captures et vidéos de l'utilisateur ne sont jamais supprimées.
SectionEnd
