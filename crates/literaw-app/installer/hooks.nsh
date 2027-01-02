; SPEC-D01 installer hooks. Association keys follow the selected SHCTX.
!define LR_PROGID "LiteRAW.Raw"
!define LR_REGROOT "Software\LiteRAW\Installer"

!macro LR_FOR_EACH_EXT ACTION
  !insertmacro ${ACTION} raf
  !insertmacro ${ACTION} arw
  !insertmacro ${ACTION} cr2
  !insertmacro ${ACTION} cr3
  !insertmacro ${ACTION} nef
  !insertmacro ${ACTION} nrw
  !insertmacro ${ACTION} rw2
  !insertmacro ${ACTION} orf
  !insertmacro ${ACTION} dng
!macroend

!macro LR_REGISTER_EXT EXT
  Push "Software\Classes\.${EXT}\OpenWithProgids"
  Call WriteOpenWithProgId
  WriteRegStr SHCTX "Software\Classes\SystemFileAssociations\.${EXT}\shell\LiteRAW" "" "$(installer_assoc_context_menu)"
  WriteRegStr SHCTX "Software\Classes\SystemFileAssociations\.${EXT}\shell\LiteRAW" "Icon" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr SHCTX "Software\Classes\SystemFileAssociations\.${EXT}\shell\LiteRAW\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
!macroend

!macro LR_UNREGISTER_EXT EXT
  DeleteRegValue SHCTX "Software\Classes\.${EXT}\OpenWithProgids" "${LR_PROGID}"
  DeleteRegKey SHCTX "Software\Classes\SystemFileAssociations\.${EXT}\shell\LiteRAW"
!macroend

!macro LR_REMOVE_ASSOCIATIONS
  !insertmacro LR_FOR_EACH_EXT LR_UNREGISTER_EXT
  DeleteRegKey SHCTX "Software\Classes\${LR_PROGID}"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${GetOptions} $InstallerArgs "/NOASSOC" $R1
  ${IfNot} ${Errors}
  ${AndIf} $R1 == ""
    StrCpy $R0 "0"
  ${Else}
    ReadRegStr $R0 SHCTX "${LR_REGROOT}" "FileAssoc"
    ${If} $R0 != "0"
    ${AndIf} $R0 != "1"
      StrCpy $R0 "1"
      ${If} $NonInteractive = 0
        MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON1 "$(installer_assoc_prompt)" IDYES +2
        StrCpy $R0 "0"
      ${EndIf}
    ${EndIf}
  ${EndIf}

  ${If} $R0 == "1"
    ClearErrors
    WriteRegStr SHCTX "Software\Classes\${LR_PROGID}" "" "$(installer_assoc_progid_name)"
    WriteRegStr SHCTX "Software\Classes\${LR_PROGID}\DefaultIcon" "" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
    WriteRegStr SHCTX "Software\Classes\${LR_PROGID}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
    !insertmacro LR_FOR_EACH_EXT LR_REGISTER_EXT
    IfErrors install_access_failed
  ${Else}
    !insertmacro LR_REMOVE_ASSOCIATIONS
  ${EndIf}
  ClearErrors
  WriteRegStr SHCTX "${LR_REGROOT}" "FileAssoc" "$R0"
  IfErrors install_access_failed
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    !insertmacro LR_REMOVE_ASSOCIATIONS
    DeleteRegValue SHCTX "${LR_REGROOT}" "FileAssoc"
    DeleteRegKey /ifempty SHCTX "${LR_REGROOT}"
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $NonInteractive = 0
    Call un.CleanLocalData
  ${EndIf}
!macroend

!macro LR_HOOK_FUNCTIONS
; WriteRegBin would create REG_BINARY. OpenWithProgids requires an empty REG_NONE.
Function WriteOpenWithProgId
  Pop $0
  StrCpy $1 -2147483647 ; HKEY_CURRENT_USER
  !if "${INSTALLMODE}" == "perMachine"
    StrCpy $1 -2147483646 ; HKEY_LOCAL_MACHINE
  !else if "${INSTALLMODE}" == "both"
    ${If} $MultiUser.InstallMode == "AllUsers"
      StrCpy $1 -2147483646
    ${EndIf}
  !endif
  StrCpy $2 0x0002 ; KEY_SET_VALUE
  !if "${ARCH}" != "x86"
    ${If} ${RunningX64}
      StrCpy $2 0x0102 ; KEY_SET_VALUE | KEY_WOW64_64KEY, as in SetContext
    ${EndIf}
  !endif
  System::Call 'advapi32::RegCreateKeyExW(p r1, w r0, i 0, p 0, i 0, i r2, p 0, *p .r3, p 0) i .r4'
  ${If} $4 = 0
    System::Call 'advapi32::RegSetValueExW(p r3, w "${LR_PROGID}", i 0, i 0, p 0, i 0) i .r4'
    System::Call 'advapi32::RegCloseKey(p r3)'
  ${EndIf}
  ${If} $4 != 0
    SetErrors
  ${EndIf}
FunctionEnd

Function un.CleanLocalData
  SetShellVarContext current
  ; The elevation relaunch may run under another account. Only clean the same profile.
  ${GetOptions} $InstallerArgs "/ORIGINALPROFILE=" $0
  ${IfNot} ${Errors}
  ${AndIf} $0 != "$PROFILE"
    Return
  ${EndIf}
  ; Do not follow a redirected Local AppData or U09 storage overrides.
  ${If} "$LOCALAPPDATA" != "$PROFILE\AppData\Local"
    Return
  ${EndIf}

  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(installer_uninstall_remove_data_prompt)" IDYES +2
  Return

  ; Scope the traversal and filename patterns to artifacts written by each producer.
  Push "$LOCALAPPDATA\LiteRAW\cache\ai"
  Push "*.lrai"
  Call un.CleanArtifacts
  Push "$LOCALAPPDATA\LiteRAW\models"
  Push "*.onnx;*.tflite;*.task;ai-health.json"
  Call un.CleanArtifacts
  Push "$LOCALAPPDATA\LiteRAW\logs"
  Push "literaw-*.jsonl"
  Call un.CleanArtifacts
  Push "$LOCALAPPDATA\LiteRAW\crash"
  Push "*.dmp;*.dmp.json;*-panic.json"
  Call un.CleanArtifacts
  Push "$LOCALAPPDATA\LiteRAW\webview\EBWebView"
  Push "CURRENT;LOCK;LOG;LOG.old;*.ldb;*.log;*.pma;data_0;data_1;data_2;data_3;index;the-real-index;Local State;Preferences;Secure Preferences;History;History-journal;Cookies;Cookies-journal"
  Call un.CleanArtifacts
  !insertmacro LR_RemoveEmptyDir "$LOCALAPPDATA\LiteRAW\cache"
  !insertmacro LR_RemoveEmptyDir "$LOCALAPPDATA\LiteRAW\webview"
  !insertmacro LR_RemoveEmptyDir "$LOCALAPPDATA\LiteRAW"
FunctionEnd

Function un.CleanArtifacts
  Pop $R1 ; semicolon-separated basename patterns
  Pop $R0 ; directory
  Push $R0
  Call un.PhysicalPathAttributes
  Pop $R2
  IntOp $R2 $R2 & 0x10 ; FILE_ATTRIBUTE_DIRECTORY
  ${If} $R2 = 0
    Return
  ${EndIf}
  FindFirst $R2 $R3 "$R0\*"
  ${If} ${Errors}
    Return
  ${EndIf}
  ${DoWhile} $R3 != ""
    ${If} $R3 != "."
    ${AndIf} $R3 != ".."
      Push "$R0\$R3"
      Call un.PhysicalPathAttributes
      Pop $R4
      ${If} $R4 != 0
        IntOp $R4 $R4 & 0x10
        ${If} $R4 != 0
          Push $R0
          Push $R2
          Push $R3
          Push "$R0\$R3"
          Push $R1
          Call un.CleanArtifacts
          Pop $R3
          Pop $R2
          Pop $R0
        ${Else}
          System::Call 'shlwapi::PathMatchSpecExW(w "$R3", w "$R1", i 1) i .r4' ; PMSF_MULTIPLE
          ${If} $4 = 0 ; S_OK
            Push "$R0\$R3"
            Push 0
            Call un.RemovePhysicalPath
            Pop $4
          ${EndIf}
        ${EndIf}
      ${EndIf}
    ${EndIf}
    FindNext $R2 $R3
  ${LoopUntil} ${Errors}
  FindClose $R2
  !insertmacro LR_RemoveEmptyDir "$R0"
FunctionEnd
!macroend
