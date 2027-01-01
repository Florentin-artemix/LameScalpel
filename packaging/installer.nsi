; Installateur par utilisateur (sans droits administrateur) pour LAME Scalpel
; Compilé avec NSIS 3.x (makensis.exe)

Unicode True

!include "MUI2.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "0.2.0"
!endif

!define APP_NAME "LAME Scalpel"
!define APP_PUBLISHER "LAME informatique"
!define APP_EXE "lame-scalpel.exe"
!define UNINST_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\LAMEScalpel"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "..\dist\LAME-Scalpel-Setup-Windows-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\LAME Scalpel"
InstallDirRegKey HKCU "${UNINST_REG_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show

!define MUI_ICON "..\assets\icons\lame-scalpel.ico"
!define MUI_UNICON "..\assets\icons\lame-scalpel.ico"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "Installation de LAME Scalpel (${APP_VERSION})"
!define MUI_WELCOMEPAGE_TEXT "LAME Scalpel vous aide à vérifier un PC neuf ou d'occasion avant de payer, 100 % hors ligne et sans compte administrateur.$\r$\n$\r$\nRemarque : cette version bêta interne n'est pas encore signée numériquement (Authenticode). Vérifiez l'empreinte SHA-256 avant distribution."

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "LICENSE_INSTALL.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Lancer LAME Scalpel maintenant"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "French"

Section "LAME Scalpel (programme et documentation)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "..\target\x86_64-pc-windows-msvc\release\${APP_EXE}"
  File "..\docs\GUIDE_UTILISATEUR.md"
  File "..\docs\LIMITES_DETECTION.md"
  File "..\docs\THIRD_PARTY_LICENSES.md"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  WriteRegStr HKCU "${UNINST_REG_KEY}" "DisplayName" "${APP_NAME} — vérifiez un PC avant de payer"
  WriteRegStr HKCU "${UNINST_REG_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_REG_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_REG_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINST_REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_REG_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST_REG_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_REG_KEY}" "NoRepair" 1
SectionEnd

Section "Raccourcis Menu Démarrer" SecStartMenu
  CreateDirectory "$SMPROGRAMS\LAME Scalpel"
  CreateShortcut "$SMPROGRAMS\LAME Scalpel\LAME Scalpel.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\LAME Scalpel\Guide d'utilisation.lnk" "$INSTDIR\GUIDE_UTILISATEUR.md"
  CreateShortcut "$SMPROGRAMS\LAME Scalpel\Désinstaller LAME Scalpel.lnk" "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Raccourci Bureau" SecDesktop
  CreateShortcut "$DESKTOP\LAME Scalpel.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

LangString DESC_SecCore ${LANG_FRENCH} "Exécutable autonome hors ligne et guides en français."
LangString DESC_SecStartMenu ${LANG_FRENCH} "Ajoute LAME Scalpel et le guide dans votre Menu Démarrer."
LangString DESC_SecDesktop ${LANG_FRENCH} "Ajoute un raccourci LAME Scalpel sur le Bureau."

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} $(DESC_SecCore)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} $(DESC_SecStartMenu)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_SecDesktop)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  Delete "$DESKTOP\LAME Scalpel.lnk"
  Delete "$SMPROGRAMS\LAME Scalpel\LAME Scalpel.lnk"
  Delete "$SMPROGRAMS\LAME Scalpel\Guide d'utilisation.lnk"
  Delete "$SMPROGRAMS\LAME Scalpel\Désinstaller LAME Scalpel.lnk"
  RMDir "$SMPROGRAMS\LAME Scalpel"

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\GUIDE_UTILISATEUR.md"
  Delete "$INSTDIR\LIMITES_DETECTION.md"
  Delete "$INSTDIR\THIRD_PARTY_LICENSES.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINST_REG_KEY}"
SectionEnd
