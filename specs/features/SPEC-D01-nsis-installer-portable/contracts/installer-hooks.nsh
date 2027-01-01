; SPEC-D01 contract sketch (REQ-D01-08, -10, -12, -13, -14, -21; DEC-132, DEC-133).
; Copy to crates/literaw-app/installer/hooks.nsh in T-D01-07. Macro names/plugins MUST be re-verified
; against the pinned Tauri 2.x NSIS template in T-D01-01 (02_PACKAGING §3: "cần xác minh").
; All user-facing strings come from installer/lang/{vi,en}.nsh (generated from common.installer.* in locales/*.json, REQ-D01-03).

; Template includes generated installer/lang/{vi,en}.nsh after the language tables.
; Preflight (version, running children, elevation, WebView2) runs in the template
; before SetOutPath creates $INSTDIR.

!define LR_PROGID   "LiteRAW.Raw"
!define LR_REGROOT  "Software\LiteRAW\Installer"

; ---------------------------------------------------------------- install
!macro NSIS_HOOK_POSTINSTALL
  ; 1) Decide association choice: /NOASSOC > remembered choice > silent default (1) > ask once (default Yes)
  ${GetParameters} $R9
  ClearErrors
  ${GetOptions} $R9 "/NOASSOC" $R8
  ${IfNot} ${Errors}
    StrCpy $R0 "0"
  ${Else}
    ReadRegStr $R0 SHCTX "${LR_REGROOT}" "FileAssoc"
    ${If} $R0 == ""
      ${If} ${Silent}
      ${OrIf} $PassiveMode = 1
      ${OrIf} $UpdateMode = 1
        StrCpy $R0 "1"
      ${Else}
        MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON1 "$(installer_assoc_prompt)" IDNO +3
          StrCpy $R0 "1"
          Goto +2
        StrCpy $R0 "0"
      ${EndIf}
    ${EndIf}
  ${EndIf}
  WriteRegStr SHCTX "${LR_REGROOT}" "FileAssoc" "$R0"

  ${If} $R0 == "1"
    ; ProgID (only reachable via "Open with"; .ext default value is NEVER written)
    WriteRegStr SHCTX "Software\Classes\${LR_PROGID}" "" "$(installer_assoc_progid_name)"
    WriteRegStr SHCTX "Software\Classes\${LR_PROGID}\DefaultIcon" "" '"$INSTDIR\literaw-studio.exe",0'
    WriteRegStr SHCTX "Software\Classes\${LR_PROGID}\shell\open\command" "" '"$INSTDIR\literaw-studio.exe" "%1"'
    !insertmacro LR_FOR_EACH_EXT LR_REGISTER_EXT
  ${Else}
    !insertmacro LR_FOR_EACH_EXT LR_UNREGISTER_EXT
    DeleteRegKey SHCTX "Software\Classes\${LR_PROGID}"
  ${EndIf}
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'   ; SHCNE_ASSOCCHANGED
!macroend

!macro LR_REGISTER_EXT EXT
  WriteRegNone SHCTX "Software\Classes\.${EXT}\OpenWithProgids" "${LR_PROGID}"      ; REG_NONE, empty
  WriteRegStr  SHCTX "Software\Classes\SystemFileAssociations\.${EXT}\shell\LiteRAW" "" "$(installer_assoc_context_menu)"
  WriteRegStr  SHCTX "Software\Classes\SystemFileAssociations\.${EXT}\shell\LiteRAW" "Icon" '"$INSTDIR\literaw-studio.exe",0'
  WriteRegStr  SHCTX "Software\Classes\SystemFileAssociations\.${EXT}\shell\LiteRAW\command" "" '"$INSTDIR\literaw-studio.exe" "%1"'
!macroend

!macro LR_UNREGISTER_EXT EXT
  DeleteRegValue SHCTX "Software\Classes\.${EXT}\OpenWithProgids" "${LR_PROGID}"
  DeleteRegKey   SHCTX "Software\Classes\SystemFileAssociations\.${EXT}\shell\LiteRAW"
  ; never delete Software\Classes\.${EXT} itself (may belong to other apps)
!macroend

!macro LR_FOR_EACH_EXT ACTION
  ; P01 RAW + DNG, DEC-133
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

!macro NSIS_HOOK_PREUNINSTALL
  ; The template verifies that the app and its children have exited before this hook.
  !insertmacro LR_FOR_EACH_EXT LR_UNREGISTER_EXT
  DeleteRegKey SHCTX "Software\Classes\${LR_PROGID}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode <> 1
  ${AndIf} $UpdateMode <> 1
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(installer_uninstall_remove_data_prompt)" IDNO lr_keep
      ; T-D01-07: remove only verified app-owned data under the default current-user
      ; local roots in installer-cli.md. Skip reparse points and unverifiable paths.
      ; The template removes only installed files from $INSTDIR, then empty directories.
    lr_keep:
  ${EndIf}
  ${If} $UpdateMode <> 1
    DeleteRegKey SHCTX "${LR_REGROOT}"
  ${EndIf}
!macroend
