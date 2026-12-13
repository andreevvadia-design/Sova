Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SovaBrowser"
!define RUNTIME "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Name "Sova"
OutFile ".tools\Sova-Setup-0.1.0-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Sova"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "sova.ico"
!define MUI_UNICON "sova.ico"
!define MUI_WELCOMEPAGE_TITLE "Установка Sova"
!define MUI_WELCOMEPAGE_TEXT "Браузер Sova будет установлен для текущего пользователя. Закройте предыдущую версию перед обновлением.$\r$\n$\r$\nЕсли Microsoft Edge WebView2 отсутствует, установщик загрузит его через интернет."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\sova.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"
VIProductVersion "0.1.0.0"
VIAddVersionKey "ProductName" "Sova"
VIAddVersionKey "FileDescription" "Sova Browser Setup"
VIAddVersionKey "FileVersion" "0.1.0"
VIAddVersionKey "LegalCopyright" "Sova contributors"
Function .onInit
 ${IfNot} ${RunningX64}
  MessageBox MB_ICONSTOP "Требуется 64-разрядная Windows." /SD IDOK
  Abort
 ${EndIf}
FunctionEnd
Section
 SetRegView 32
 ReadRegStr $0 HKLM "${RUNTIME}" "pv"
 StrCmp $0 "" checkuser
 StrCmp $0 "0.0.0.0" checkuser ready
 checkuser:
 ReadRegStr $0 HKCU "${RUNTIME}" "pv"
 StrCmp $0 "" runtime
 StrCmp $0 "0.0.0.0" runtime ready
 runtime:
 InitPluginsDir
 SetOutPath "$PLUGINSDIR"
 File ".tools\MicrosoftEdgeWebview2Setup.exe"
 ClearErrors
 ExecWait '"$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe" /silent /install' $1
 IfErrors failed
 StrCmp $1 0 ready
 failed:
 MessageBox MB_ICONSTOP "Не удалось установить WebView2. Проверьте подключение к интернету и повторите попытку." /SD IDOK
 SetErrorLevel 1
 Abort
 ready:
 SetOutPath "$INSTDIR"
 File "target\release\sova.exe"
 File "WebView2Loader.dll"
 File "README.md"
 WriteUninstaller "$INSTDIR\Uninstall.exe"
 ${GetParameters} $0
 StrCmp $0 "/S /TEST" done
 CreateShortcut "$DESKTOP\Sova.lnk" "$INSTDIR\sova.exe"
 CreateShortcut "$SMPROGRAMS\Sova.lnk" "$INSTDIR\sova.exe"
 SetRegView 64
 WriteRegStr HKCU "${APPKEY}" "DisplayName" "Sova"
 WriteRegStr HKCU "${APPKEY}" "DisplayVersion" "0.1.0"
 WriteRegStr HKCU "${APPKEY}" "DisplayIcon" "$INSTDIR\sova.exe"
 WriteRegStr HKCU "${APPKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
 WriteRegDWORD HKCU "${APPKEY}" "NoModify" 1
 WriteRegDWORD HKCU "${APPKEY}" "NoRepair" 1
 WriteRegStr HKCU "Software\Classes\SovaURL" "" "Sova URL"
 WriteRegStr HKCU "Software\Classes\SovaURL" "URL Protocol" ""
 WriteRegStr HKCU "Software\Classes\SovaURL\DefaultIcon" "" "$INSTDIR\sova.exe,0"
 WriteRegStr HKCU "Software\Classes\SovaURL\shell\open\command" "" '"$INSTDIR\sova.exe" "%1"'
 WriteRegStr HKCU "Software\Classes\SovaHTML" "" "Sova HTML"
 WriteRegStr HKCU "Software\Classes\SovaHTML\DefaultIcon" "" "$INSTDIR\sova.exe,0"
 WriteRegStr HKCU "Software\Classes\SovaHTML\shell\open\command" "" '"$INSTDIR\sova.exe" "%1"'
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova" "" "Sova"
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\DefaultIcon" "" "$INSTDIR\sova.exe,0"
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\shell\open\command" "" '"$INSTDIR\sova.exe"'
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\Capabilities" "ApplicationName" "Sova"
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\Capabilities" "ApplicationIcon" "$INSTDIR\sova.exe,0"
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\Capabilities" "ApplicationDescription" "Браузер Sova"
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\Capabilities\Startmenu" "StartMenuInternet" "Sova"
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\Capabilities\URLAssociations" "http" "SovaURL"
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\Capabilities\URLAssociations" "https" "SovaURL"
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\Capabilities\FileAssociations" ".html" "SovaHTML"
 WriteRegStr HKCU "Software\Clients\StartMenuInternet\Sova\Capabilities\FileAssociations" ".htm" "SovaHTML"
 WriteRegStr HKCU "Software\RegisteredApplications" "Sova" "Software\Clients\StartMenuInternet\Sova\Capabilities"
 System::Call 'shell32::SHChangeNotify(i 0x08000000,i 0,p 0,p 0)'
 done:
SectionEnd
Section "Uninstall"
 SetRegView 64
 ReadRegStr $0 HKCU "${APPKEY}" "DisplayIcon"
 StrCmp $0 "$INSTDIR\sova.exe" 0 files
 DeleteRegKey HKCU "${APPKEY}"
 Delete "$DESKTOP\Sova.lnk"
 Delete "$SMPROGRAMS\Sova.lnk"
 DeleteRegValue HKCU "Software\RegisteredApplications" "Sova"
 DeleteRegKey HKCU "Software\Clients\StartMenuInternet\Sova"
 DeleteRegKey HKCU "Software\Classes\SovaURL"
 DeleteRegKey HKCU "Software\Classes\SovaHTML"
 System::Call 'shell32::SHChangeNotify(i 0x08000000,i 0,p 0,p 0)'
 files:
 Delete "$INSTDIR\sova.exe"
 Delete "$INSTDIR\WebView2Loader.dll"
 Delete "$INSTDIR\README.md"
 Delete "$INSTDIR\Uninstall.exe"
 RMDir "$INSTDIR"
SectionEnd

