!include "nsDialogs.nsh"
!define MUI_BGCOLOR "18191E"
!define MUI_TEXTCOLOR "F6F5FC"
!define MUI_INSTFILESPAGE_COLORS "C8BFFF 18191E"
!define MUI_CUSTOMFUNCTION_GUIINIT SovaTheme
BrandingText " "
Var Wizard
Var Graphic
Var Action
Var HeadFont
Var BodyFont
Var LabelFont
Var DonePage
Var FolderEdit
Var BrowseButton

Function BrowseFolder
 Pop $0
 ${NSD_GetText} $FolderEdit $1
 nsDialogs::SelectFolderDialog "Выберите папку для Sova" "$1"
 Pop $1
 StrCmp $1 "error" done
 StrCmp $1 "" done
 ${GetRoot} "$1" $2
 StrCmp "$1" "$2" root
 StrCmp "$1" "$2\" root chosen
 root:
 StrCpy $1 "$2\Sova"
 chosen:
 IfFileExists "$1\sova.exe" selected
 FindFirst $2 $3 "$1\*"
 check_content:
 StrCmp $3 "" no_content
 StrCmp $3 "." skip
 StrCmp $3 ".." skip
 FindClose $2
 Goto subfolder
 skip:
 FindNext $2 $3
 Goto check_content
 no_content:
 FindClose $2
 Goto selected
 subfolder:
 ${GetFileName} "$1" $2
 StrCmp $2 "Sova" selected
 StrCpy $1 "$1\Sova"
 selected:
 ${NSD_SetText} $FolderEdit "$1"
 done:
FunctionEnd

Function CheckFolder
 ${NSD_GetText} $FolderEdit $0
 StrLen $1 $0
 ${If} $1 > 230
  MessageBox MB_ICONEXCLAMATION "Путь слишком длинный. Выберите папку с более коротким именем."
  Abort
 ${EndIf}
 StrCpy $1 $0 2 1
 StrCmp $1 ":\" 0 invalid
 System::Call 'kernel32::GetFullPathNameW(w r0, i ${NSIS_MAX_STRLEN}, w .r1, p 0)i.r2'
 ${If} $2 == 0
 ${OrIf} $2 > 230
  Goto invalid
 ${EndIf}
 StrLen $2 $1
 ${If} $2 < 4
  Goto invalid
 ${EndIf}
 IfFileExists "$1\sova.exe" 0 check_empty
 IfFileExists "$1\Uninstall.exe" 0 occupied
 IfFileExists "$1\WebView2Loader.dll" writable occupied
 check_empty:
 FindFirst $2 $3 "$1\*"
 loop:
 StrCmp $3 "" empty
 StrCmp $3 "." next
 StrCmp $3 ".." next
 FindClose $2
 occupied:
 MessageBox MB_ICONEXCLAMATION "В этой папке уже есть другие файлы. Выберите пустую папку или папку установленной Sova."
 Abort
 next:
 FindNext $2 $3
 Goto loop
 empty:
 FindClose $2
 writable:
 ClearErrors
 CreateDirectory "$1"
 IfErrors denied
 GetTempFileName $2 "$1"
 IfErrors denied
 Delete "$2"
 StrCpy $INSTDIR "$1"
 Return
 invalid:
 MessageBox MB_ICONEXCLAMATION "Укажите полный путь к папке, например E:\Браузеры\Sova."
 Abort
 denied:
 MessageBox MB_ICONEXCLAMATION "Не удалось записать файл. Выберите другую папку, доступную для записи."
 Abort
FunctionEnd


Page custom Welcome CheckFolder
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ProgressTheme
!insertmacro MUI_PAGE_INSTFILES
Page custom Finish
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

Function SovaTheme
 SetCtlColors $HWNDPARENT F5F4FC 18191E
 System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT,i 20,*i 1,i 4)'
 System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT,i 35,*i 0x001E1918,i 4)'
 CreateFont $HeadFont "Segoe UI" 19 700
 CreateFont $BodyFont "Segoe UI" 10 400
 CreateFont $LabelFont "Segoe UI" 10 600
 InitPluginsDir
 File /oname=$PLUGINSDIR\sova-wizard.bmp ".tools\sova-wizard.bmp"
FunctionEnd

Function HideChrome

 !macro HideControl id
 GetDlgItem $0 $HWNDPARENT ${id}
 ShowWindow $0 0
 !macroend
 !insertmacro HideControl 1
 !insertmacro HideControl 2
 !insertmacro HideControl 3
 !insertmacro HideControl 1028
 !insertmacro HideControl 1256
 !insertmacro HideControl 1035
 !insertmacro HideControl 1045
FunctionEnd

Function ProgressTheme
 ; A custom final page does not enable the MUI finish-page transition.
 SetAutoClose true
 Call HideChrome
 ; Keep the standard navigation available if copying fails.
 ShowWindow $mui.Button.Next 5
 ShowWindow $mui.Button.Cancel 5
 ShowWindow $mui.Header.Background 5
 ShowWindow $mui.Header.Text 5
 ShowWindow $mui.Header.SubText 5
 SetCtlColors $mui.Header.Background F6F5FC 18191E
 SetCtlColors $mui.Header.Text F6F5FC 18191E
 SetCtlColors $mui.Header.SubText BCB9CC 18191E
 FindWindow $0 "#32770" "" $HWNDPARENT
 SetCtlColors $0 F6F5FC 18191E
 GetDlgItem $1 $0 1006
 SetCtlColors $1 C8BFFF 18191E
FunctionEnd

Function NextStep
 Pop $0
 ${If} $DonePage == 1
 ClearErrors
 Exec '"$INSTDIR\sova.exe"'
 ${If} ${Errors}
 MessageBox MB_ICONEXCLAMATION "Не удалось запустить Sova. Откройте браузер с рабочего стола."
 ${EndIf}
 ${EndIf}
 SendMessage $HWNDPARENT 0x408 1 0
FunctionEnd

Function Dismiss
 Pop $0
 ${If} $DonePage == 1
 SendMessage $HWNDPARENT 0x408 1 0
 ${Else}
 SendMessage $HWNDPARENT 0x10 0 0
 ${EndIf}
FunctionEnd

!macro TextBlock top height color font text
 ${NSD_CreateLabel} 43% ${top} 53% ${height} "${text}"
 Pop $0
 SetCtlColors $0 ${color} 18191E
 SendMessage $0 ${WM_SETFONT} ${font} 1
!macroend

!macro SovaPage title body note action cancel
 Call HideChrome
 !insertmacro HideControl 1034
 !insertmacro HideControl 1037
 !insertmacro HideControl 1038
 !insertmacro HideControl 1039
 nsDialogs::Create 1044
 Pop $Wizard
 SetCtlColors $Wizard F6F5FC 18191E
 System::Alloc 16
 Pop $0
 System::Call 'user32::GetClientRect(p $HWNDPARENT,p r0)'
 System::Call '*$0(i,i,i.r1,i.r2)'
 System::Free $0
 System::Call 'user32::MoveWindow(p $Wizard,i 0,i 0,i r1,i r2,i 1)'
 ${NSD_CreateBitmap} 0 0 40% 100% ""
 Pop $0
 ${NSD_SetStretchedImage} $0 "$PLUGINSDIR\sova-wizard.bmp" $Graphic
 !insertmacro TextBlock 11% 8% BCB1FF $LabelFont "SOVA   /   0.1.10"
 !insertmacro TextBlock 20% 14% F6F5FC $HeadFont "${title}"
 ${If} $DonePage == 0
 !insertmacro TextBlock 35% 7% DAD9E4 $BodyFont "Папка установки"
 ${NSD_CreateDirRequest} 43% 43% 36% 8% "$INSTDIR"
 Pop $FolderEdit
 SetCtlColors $FolderEdit F6F5FC 292A33
 SendMessage $FolderEdit ${WM_SETFONT} $BodyFont 1
 ${NSD_CreateButton} 80% 43% 16% 8% "Обзор…"
 Pop $BrowseButton
 ${NSD_OnClick} $BrowseButton BrowseFolder
 !insertmacro TextBlock 54% 21% ABA9BA $BodyFont "Закройте Sova перед установкой. Для загрузки WebView2 может понадобиться интернет."
 ${Else}
 !insertmacro TextBlock 36% 17% DAD9E4 $BodyFont "${body}"
 !insertmacro TextBlock 54% 18% ABA9BA $BodyFont "${note}"
 ${EndIf}
 nsDialogs::CreateControl STATIC 0x50000301 0 43% 76% 31% 12% "${action}"
 Pop $Action
 SetCtlColors $Action 211D35 BDB2FF
 SendMessage $Action ${WM_SETFONT} $LabelFont 1
 System::Alloc 16
 Pop $0
 System::Call 'user32::GetClientRect(p $Action,p r0)'
 System::Call '*$0(i,i,i.r1,i.r2)'
 System::Free $0
 IntOp $1 $1 + 1
 IntOp $2 $2 + 1
 System::Call 'gdi32::CreateRoundRectRgn(i 0,i 0,i r1,i r2,i 20,i 20)p.r3'
 System::Call 'user32::SetWindowRgn(p $Action,p r3,i 1)'
 ${NSD_OnClick} $Action NextStep
 nsDialogs::CreateControl STATIC 0x50000301 0 75% 76% 20% 12% "${cancel}"
 Pop $0
 SetCtlColors $0 C9C8D3 18191E
 SendMessage $0 ${WM_SETFONT} $BodyFont 1
 ${NSD_OnClick} $0 Dismiss
 nsDialogs::Show
 ${NSD_FreeImage} $Graphic
!macroend

Function Welcome
 StrCpy $DonePage 0
 !insertmacro SovaPage "Установка Sova" "Перед обновлением закройте все окна Sova. Ваш профиль сохранится." "Если WebView2 не установлен, для его загрузки понадобится интернет." "Установить" "Отмена"
FunctionEnd
Function Finish
 EnableWindow $mui.Button.Cancel 1
 System::Call 'user32::GetSystemMenu(p $HWNDPARENT,i 0)p.r0'
 System::Call 'user32::EnableMenuItem(p r0,i 0xF060,i 0)'
 System::Call 'user32::DrawMenuBar(p $HWNDPARENT)'
 StrCpy $DonePage 1
 !insertmacro SovaPage "Всё готово" "Браузер установлен. Ярлык Sova уже на рабочем столе." "Настройки, расширения и загрузки доступны справа от адресной строки." "Открыть Sova" "Закрыть"
FunctionEnd
