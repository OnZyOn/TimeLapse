Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

Name "TimeLapse"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\TimeLapse"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TimeLapse" "InstallLocation"
RequestExecutionLevel user
!define MUI_ICON "${APP_ICON}"
!define MUI_ABORTWARNING
!define MUI_LANGDLL_REGISTRY_ROOT HKCU
!define MUI_LANGDLL_REGISTRY_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\TimeLapse"
!define MUI_LANGDLL_REGISTRY_VALUENAME "Language"

!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Czech"

LangString Program ${LANG_ENGLISH} "TimeLapse (required)"
LangString Program ${LANG_CZECH} "TimeLapse (povinné)"
LangString Desktop ${LANG_ENGLISH} "Desktop shortcut"
LangString Desktop ${LANG_CZECH} "Zástupce na ploše"
LangString CloseApp ${LANG_ENGLISH} "Close TimeLapse and click Retry. The program file is in use or cannot be written."
LangString CloseApp ${LANG_CZECH} "Ukončete TimeLapse a klikněte na Opakovat. Soubor programu se používá nebo do něj nelze zapisovat."

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\TimeLapse"

Function .onInit
    SetShellVarContext current
    ${IfNot} ${Silent}
        !insertmacro MUI_LANGDLL_DISPLAY
    ${EndIf}
FunctionEnd

Function un.onInit
    SetShellVarContext current
    !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

!macro CheckProgram filename
    ${Do}
        ${IfNot} ${FileExists} "$INSTDIR\${filename}"
            ${ExitDo}
        ${EndIf}
        ; OPEN_EXISTING with write access fails while Windows maps the executable.
        System::Call 'kernel32::CreateFileW(w "$INSTDIR\${filename}", i 0x40000000, i 7, p 0, i 3, i 0x80, p 0) p.r0'
        ${If} $0 != -1
            System::Call 'kernel32::CloseHandle(p r0)'
            ${ExitDo}
        ${EndIf}
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(CloseApp)" /SD IDCANCEL IDRETRY +3
        SetErrorLevel 1
        Quit
    ${Loop}
!macroend

Section "$(Program)"
    SectionIn RO
    !insertmacro CheckProgram "TimeLapse.exe"
    SetOutPath "$INSTDIR"
    File "${PAYLOAD}\TimeLapse.exe"
    File "${PAYLOAD}\LICENCE-TRETICH-STRAN.md"
    File "${PAYLOAD}\LICENCE-RAWLER-LGPL-2.1.txt"
    File "${PAYLOAD}\CTIMNE-README.txt"
    WriteUninstaller "$INSTDIR\Odinstalovat.exe"
    CreateShortcut "$SMPROGRAMS\TimeLapse.lnk" "$INSTDIR\TimeLapse.exe"

    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "TimeLapse"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\TimeLapse.exe"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Odinstalovat.exe"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Odinstalovat.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section /o "$(Desktop)"
    CreateShortcut "$DESKTOP\TimeLapse.lnk" "$INSTDIR\TimeLapse.exe"
SectionEnd

Section "Uninstall"
    !insertmacro CheckProgram "TimeLapse.exe"
    !insertmacro CheckProgram "TimeLapse.old.exe"
    Delete "$INSTDIR\TimeLapse.exe"
    Delete "$INSTDIR\TimeLapse.old.exe"
    Delete "$INSTDIR\LICENCE-TRETICH-STRAN.md"
    Delete "$INSTDIR\LICENCE-RAWLER-LGPL-2.1.txt"
    Delete "$INSTDIR\CTIMNE-README.txt"
    Delete "$INSTDIR\Odinstalovat.exe"
    Delete "$SMPROGRAMS\TimeLapse.lnk"
    Delete "$DESKTOP\TimeLapse.lnk"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
    RMDir "$INSTDIR"
SectionEnd
