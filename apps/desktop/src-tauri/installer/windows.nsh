; The installer in Fogat's colours. Tauri includes it before its pages.
!define FOGAT_BACK "15171B"
!define FOGAT_FIELD "22252B"
!define FOGAT_TEXT "E9ECF2"

!define MUI_BGCOLOR "${FOGAT_BACK}"
!define MUI_TEXTCOLOR "${FOGAT_TEXT}"
!define MUI_DIRECTORYPAGE_BGCOLOR "${FOGAT_FIELD}"
!define MUI_DIRECTORYPAGE_TEXTCOLOR "${FOGAT_TEXT}"
!define MUI_INSTFILESPAGE_COLORS "${FOGAT_TEXT} ${FOGAT_FIELD}"
!define MUI_INSTFILESPAGE_PROGRESSBAR "colored smooth"
!define MUI_HEADERIMAGE_RIGHT
!define MUI_CUSTOMFUNCTION_GUIINIT FogatWindow
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.FogatWindow

; Buttons keep the look of Windows, its dark one where there is one. Everything
; else loses it, which is what lets it take another colour.
!macro FogatPaint UN
  Function ${UN}FogatChildren ; the parent is in $R9
    Push $R0
    Push $R1
    Push $R2
    StrCpy $R0 0
    ${Do}
      FindWindow $R0 "" "" $R9 $R0
      ${If} $R0 = 0
        ${Break}
      ${EndIf}
      System::Call 'user32::GetClassName(p $R0, t .R1, i 64)'
      System::Call 'user32::GetWindowLong(p $R0, i -16) i .R2'
      ${If} $R1 == "Button"
        IntOp $R2 $R2 & 0xF
        ${If} $R2 <= 1
          System::Call 'uxtheme::SetWindowTheme(p $R0, w "DarkMode_Explorer", p 0)'
        ${Else}
          System::Call 'uxtheme::SetWindowTheme(p $R0, w " ", w " ")'
          SetCtlColors $R0 "${FOGAT_TEXT}" "${FOGAT_BACK}"
        ${EndIf}
      ${ElseIf} $R1 == "Static"
        IntOp $R2 $R2 & 0x1F
        ; Not the pictures: 3 is an icon and 14 a bitmap.
        ${If} $R2 <> 3
        ${AndIf} $R2 <> 14
          SetCtlColors $R0 "${FOGAT_TEXT}" "${FOGAT_BACK}"
        ${EndIf}
      ${ElseIf} $R1 == "Edit"
        SetCtlColors $R0 "${FOGAT_TEXT}" "${FOGAT_FIELD}"
      ${ElseIf} $R1 == "msctls_progress32"
        System::Call 'uxtheme::SetWindowTheme(p $R0, w " ", w " ")'
        SendMessage $R0 0x409 0 0x1A6BFF ; its bar, as BGR
        SendMessage $R0 0x2001 0 0x2B2522 ; behind it
      ${EndIf}
    ${Loop}
    Pop $R2
    Pop $R1
    Pop $R0
  FunctionEnd

  Function ${UN}FogatWindow
    ; A dark title bar: Windows that do not know it ignore it.
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
    SetCtlColors $HWNDPARENT "${FOGAT_TEXT}" "${FOGAT_BACK}"
    Push $R9
    StrCpy $R9 $HWNDPARENT
    Call ${UN}FogatChildren
    Pop $R9
  FunctionEnd

  Function ${UN}FogatShow
    Push $R9
    FindWindow $R9 "#32770" "" $HWNDPARENT
    ${If} $R9 <> 0
      SetCtlColors $R9 "${FOGAT_TEXT}" "${FOGAT_BACK}"
      Call ${UN}FogatChildren
    ${EndIf}
    Pop $R9
  FunctionEnd
!macroend
!include LogicLib.nsh
!insertmacro FogatPaint ""
!insertmacro FogatPaint "un."

; Every page of MUI passes through this macro of its own when it is shown. Here
; it is also painted, after whatever that page had to do.
!macroundef MUI_PAGE_FUNCTION_CUSTOM
!macro MUI_PAGE_FUNCTION_CUSTOM TYPE
  !ifdef MUI_PAGE_CUSTOMFUNCTION_${TYPE}
    Call "${MUI_PAGE_CUSTOMFUNCTION_${TYPE}}"
    !undef MUI_PAGE_CUSTOMFUNCTION_${TYPE}
  !endif
  !if "${TYPE}" == "SHOW"
    Call ${MUI_PAGE_UNINSTALLER_FUNCPREFIX}FogatShow
  !endif
!macroend
