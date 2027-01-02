; LiteRAW Studio NSIS template (SPEC-D01 T-D01-01).
; Source: tauri-apps/tauri, tag tauri-cli-v2.13.1 (e8a798648533627cda58889c09ec970a47e56dc8),
; crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi, Apache-2.0 OR MIT,
; (c) Tauri Programme within The Commons Conservancy. Changes are marked `LITERAW`.
; Re-diff against upstream whenever @tauri-apps/cli is bumped.
Target {{installer_target}}
Unicode {{unicode}}
ManifestDPIAware true
; Add in `dpiAwareness` `PerMonitorV2` to manifest for Windows 10 1607+ (note this should not affect lower versions since they should be able to ignore this and pick up `dpiAware` `true` set by `ManifestDPIAware true`)
; Currently undocumented on NSIS's website but is in the Docs folder of source tree, see
; https://github.com/kichik/nsis/blob/5fc0b87b819a9eec006df4967d08e522ddd651c9/Docs/src/attributes.but#L286-L300
; https://github.com/tauri-apps/tauri/pull/10106
ManifestDPIAwareness PerMonitorV2

!if "{{compression}}" == "none"
  SetCompress off
!else
  ; Set the compression algorithm. We default to LZMA.
  SetCompressor /SOLID "{{compression}}"
!endif

; Keep above !include to stay ahead of any plugin command
; see https://github.com/tauri-apps/tauri/pull/15422#discussion_r3289239624
{{#if signed_plugins_path}}
!addplugindir "{{signed_plugins_path}}"
{{else}}
{{#each additional_plugins_paths}}
!addplugindir "{{this}}"
{{/each}}
{{/if}}

!include MUI2.nsh
!include FileFunc.nsh
!include x64.nsh
!include WordFunc.nsh
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"

; The tauri directory, i.e. the one holding `tauri.conf.json`. Defined here
; rather than with the other defines below because the installer hooks are
; included on the next line and a hook can only use what is already defined,
; and pointing at a file kept next to the config is what a hook needs it for:
;   !define MUI_UNICON "${TAURIDIR}\nsis\uninstall.ico"
{{#if tauri_dir}}
!define TAURIDIR "{{tauri_dir}}"
{{/if}}

{{#if installer_hooks}}
!include "{{installer_hooks}}"
{{/if}}

!define MANUFACTURER "{{manufacturer}}"
!define PRODUCTNAME "{{product_name}}"
!define VERSION "{{version}}"
!define VERSIONWITHBUILD "{{version_with_build}}"
!define HOMEPAGE "{{homepage}}"
!define INSTALLMODE "{{install_mode}}"
!define LICENSE "{{license}}"
!define INSTALLERICON "{{installer_icon}}"
!define SIDEBARIMAGE "{{sidebar_image}}"
!define HEADERIMAGE "{{header_image}}"
!define UNINSTALLERICON "{{uninstaller_icon}}"
!define UNINSTALLERHEADERIMAGE "{{uninstaller_header_image}}"
!define MAINBINARYNAME "{{main_binary_name}}"
!define MAINBINARYSRCPATH "{{main_binary_path}}"
!define BUNDLEID "{{bundle_id}}"
!define COPYRIGHT "{{copyright}}"
!define OUTFILE "{{out_file}}"
!define ARCH "{{arch}}"
!define DISPLAYLANGUAGESELECTOR "{{display_language_selector}}"
!define INSTALLWEBVIEW2MODE "{{install_webview2_mode}}"
!define WEBVIEW2INSTALLERARGS "{{webview2_installer_args}}"
!define WEBVIEW2BOOTSTRAPPERPATH "{{webview2_bootstrapper_path}}"
!define WEBVIEW2INSTALLERPATH "{{webview2_installer_path}}"
!define WINDOWSUNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall"
!define UNINSTKEY "${WINDOWSUNINSTKEY}\${PRODUCTNAME}"
!define MANUKEY "Software\${MANUFACTURER}"
!define MANUPRODUCTKEY "${MANUKEY}\${PRODUCTNAME}"
!define UNINSTALLERSIGNCOMMAND "{{uninstaller_sign_cmd}}"
!define ESTIMATEDSIZE "{{estimated_size}}"
!define STARTMENUFOLDER "{{start_menu_folder}}"

# additional plugins
;
; Keep above the includes below, they use plugin commands
!addplugindir "${ADDITIONALPLUGINSPATH}"

; Command line arguments without the executable path
Var InstallerArgs

; Command line flags, set to 1 when the flag was passed to the installer
Var PassiveMode    ; /P
Var UpdateMode     ; /UPDATE
Var NoShortcutMode ; /NS
Var NonInteractive ; /S, /P, or /UPDATE

; Start menu folder picked in the start menu page,
; also used by the uninstaller to find the shortcut to delete
Var AppStartMenuFolder

; The pinned shortcut functions still read these when migrating old shortcuts.
Var WixUninstallKey
Var OldMainBinaryName

; Install directory of a previous installation, read from the registry
Var PreviousInstallDir

; Install directory passed with `/D=`, empty if there is none.
; Kept because `MULTIUSER_INIT` overwrites $INSTDIR when install mode is `both`
Var CmdLineInstallDir

; Version of a previous installation, empty if there is none
Var ExistingVersion

; How ${VERSION} compares to the version of a previous installation,
; 0 if equal, 1 if we are upgrading and -1 if we are downgrading
Var VersionCompareResult

; Macros and variables only, with no instructions and no dependency on installer
; state, so that they stay safe to include from anywhere in a template
!include "console.nsh"
!include "context.nsh"
!include "dpi.nsh"
!include "shell.nsh"

; Functions built on top of the macros above
!include "shortcuts.nsh"

Name "${PRODUCTNAME}"
BrandingText "${COPYRIGHT}"
OutFile "${OUTFILE}"

; We don't actually use this value as default install path,
; it's just for nsis to append the product name folder in the directory selector
; https://nsis.sourceforge.io/Reference/InstallDir
!define PLACEHOLDER_INSTALL_DIR "placeholder\${PRODUCTNAME}"
InstallDir "${PLACEHOLDER_INSTALL_DIR}"

VIProductVersion "${VERSIONWITHBUILD}"
VIAddVersionKey "ProductName" "${PRODUCTNAME}"
VIAddVersionKey "FileDescription" "${PRODUCTNAME}"
VIAddVersionKey "LegalCopyright" "${COPYRIGHT}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

; Uninstaller signing command
!if "${UNINSTALLERSIGNCOMMAND}" != ""
  !uninstfinalize '${UNINSTALLERSIGNCOMMAND}'
!endif

; Handle install mode, `perUser`, `perMachine` or `both`
!if "${INSTALLMODE}" == "perMachine"
  RequestExecutionLevel admin
!endif

!if "${INSTALLMODE}" == "currentUser"
  RequestExecutionLevel user
!endif

!if "${INSTALLMODE}" == "both"
  !define MULTIUSER_MUI
  !define MULTIUSER_INSTALLMODE_INSTDIR "${PRODUCTNAME}"
  ; LITERAW (REQ-D01-02, REQ-D01-21): omit MULTIUSER_INSTALLMODE_COMMANDLINE because
  ; MULTIUSER_INIT shows a blocking MessageBox on `/S /ALLUSERS` when unelevated;
  ; SelectInstallScope parses `/ALLUSERS` and `/CURRENTUSER` and exits 4 when silent/passive.
  !if "${ARCH}" == "x64"
    !define MULTIUSER_USE_PROGRAMFILES64
  !else if "${ARCH}" == "arm64"
    !define MULTIUSER_USE_PROGRAMFILES64
  !endif
  !define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_KEY "${UNINSTKEY}"
  !define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_VALUENAME "CurrentUser"
  !define MULTIUSER_INSTALLMODEPAGE_SHOWUSERNAME
  !define MULTIUSER_INSTALLMODE_FUNCTION SetMultiUserInstallLocation
  !define MULTIUSER_EXECUTIONLEVEL Highest
  !include MultiUser.nsh
  ; LITERAW (REQ-D01-02): `Highest` would show UAC to admins at start. Start as the user and
  ; elevate only once per-machine is chosen. The last RequestExecutionLevel wins.
  RequestExecutionLevel user
!endif

; Installer icon, unless an installer hook already defined one
!if "${INSTALLERICON}" != ""
  !ifndef MUI_ICON
    !define MUI_ICON "${INSTALLERICON}"
  !endif
!endif

; Installer sidebar image
!if "${SIDEBARIMAGE}" != ""
  !define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDEBARIMAGE}"
!endif

; Enable header images for installer and uninstaller pages when either image is configured.
!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!else if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!endif

; Installer header image
!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_BITMAP "${HEADERIMAGE}"
!endif

; Uninstaller header image
!if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_UNBITMAP "${UNINSTALLERHEADERIMAGE}"
!endif

; Uninstaller icon, unless an installer hook already defined one
!if "${UNINSTALLERICON}" != ""
  !ifndef MUI_UNICON
    !define MUI_UNICON "${UNINSTALLERICON}"
  !endif
!endif

; Define registry key to store installer language
!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "${MANUPRODUCTKEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "Installer Language"

; Installer pages, must be ordered as they appear
; 1. Welcome Page
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_WELCOME

; 2. License Page (if defined)
!if "${LICENSE}" != ""
  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
  !insertmacro MUI_PAGE_LICENSE "${LICENSE}"
!endif

; 3. Install mode (if it is set to `both`)
!if "${INSTALLMODE}" == "both"
  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
  !define MUI_PAGE_CUSTOMFUNCTION_LEAVE ElevateIfPerMachine ; LITERAW
  !insertmacro MULTIUSER_PAGE_INSTALLMODE
!endif

; 4. Choose install directory page
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_DIRECTORY

; 5. Start menu shortcut page
!if "${STARTMENUFOLDER}" != ""
  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
  !define MUI_STARTMENUPAGE_DEFAULTFOLDER "${STARTMENUFOLDER}"
!else
  !define MUI_PAGE_CUSTOMFUNCTION_PRE Skip
!endif
!insertmacro MUI_PAGE_STARTMENU Application $AppStartMenuFolder

; 6. Installation page
!insertmacro MUI_PAGE_INSTFILES

; 7. Finish page
;
; Don't auto jump to finish page after installation page,
; because the installation page has useful info that can be used debug any issues with the installer.
!define MUI_FINISHPAGE_NOAUTOCLOSE
; Use show readme button in the finish page as a button create a desktop shortcut
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(createDesktop)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateOrUpdateDesktopShortcut
; Show run app after installation.
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION RunMainBinary
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
; Allow hooks to `!undef` or redefine the finish page defines above
!ifmacrodef NSIS_HOOK_PREFINISHPAGE
  !insertmacro NSIS_HOOK_PREFINISHPAGE
!endif
!insertmacro MUI_PAGE_FINISH

Function RunMainBinary
  nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" ""
FunctionEnd

; Uninstaller Pages
; 1. Confirm uninstall page
; LITERAW (REQ-D01-12): upstream's "Delete app data" checkbox page include is not used.
!define MUI_PAGE_CUSTOMFUNCTION_PRE un.SkipIfPassive
!insertmacro MUI_UNPAGE_CONFIRM

; 2. Uninstalling Page
!insertmacro MUI_UNPAGE_INSTFILES

;Languages
{{#each languages}}
!insertmacro MUI_LANGUAGE "{{this}}"
{{/each}}
!insertmacro MUI_RESERVEFILE_LANGDLL
{{#each language_files}}
  !include "{{this}}"
{{/each}}
!include "${TAURIDIR}/installer/lang/vi.nsh"
!include "${TAURIDIR}/installer/lang/en.nsh"

; LITERAW: all non-interactive entry points share the same prompt policy.
!macro LR_SetNonInteractive
  StrCpy $NonInteractive 0
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    StrCpy $NonInteractive 1
  ${EndIf}
!macroend

Function .onInit
  ${GetParameters} $InstallerArgs
  ${GetOptions} $InstallerArgs "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $InstallerArgs "/NS" $NoShortcutMode
  ${IfNot} ${Errors}
    StrCpy $NoShortcutMode 1
  ${EndIf}

  ${GetOptions} $InstallerArgs "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  !insertmacro LR_SetNonInteractive
  !if "${DISPLAYLANGUAGESELECTOR}" == "true"
    ${If} $NonInteractive = 0
      !insertmacro MUI_LANGDLL_DISPLAY
    ${EndIf}
  !endif

  !insertmacro SetContext

  ${If} $INSTDIR != "${PLACEHOLDER_INSTALL_DIR}"
    ; Remember the install dir passed with `/D=`,
    ; `MULTIUSER_INIT` overwrites $INSTDIR when install mode is `both`
    StrCpy $CmdLineInstallDir $INSTDIR
  ${Else}
    ; Set default install location
    !if "${INSTALLMODE}" == "perMachine"
      ${If} ${RunningX64}
        !if "${ARCH}" == "x64"
          StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
        !else if "${ARCH}" == "arm64"
          StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
        !else
          StrCpy $INSTDIR "$PROGRAMFILES32\${PRODUCTNAME}"
        !endif
      ${Else}
        StrCpy $INSTDIR "$PROGRAMFILES\${PRODUCTNAME}"
      ${EndIf}
    !else if "${INSTALLMODE}" == "currentUser"
      StrCpy $INSTDIR "$LOCALAPPDATA\${PRODUCTNAME}"
    !endif

    Call RestorePreviousInstallLocation
  ${EndIf}


  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_INIT
    Call SelectInstallScope ; LITERAW
  !endif

FunctionEnd

!macro LR_CheckAppStopped
  !define LR_RETRY lr_retry_${__LINE__}
  ${LR_RETRY}:
  ; The main process and both helper modes run from the same executable.
  nsis_tauri_utils::FindProcess "${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 != 1
    ${If} $NonInteractive = 0
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(installer_running_app)" IDRETRY ${LR_RETRY}
    ${Else}
      !insertmacro WriteErrorToConsole "$(installer_running_app)$\n"
    ${EndIf}
    SetErrorLevel 1
    Quit
  ${EndIf}
  !undef LR_RETRY
!macroend

; All checks in this section run before WebView2 or any write to the destination.
Section -Preflight
  !insertmacro LR_CheckAppStopped
  ReadRegStr $ExistingVersion SHCTX "${UNINSTKEY}" "DisplayVersion"
  nsis_tauri_utils::SemverCompare "${VERSION}" $ExistingVersion
  Pop $VersionCompareResult
  ${If} $VersionCompareResult = -1
    ${If} $NonInteractive = 1
      !insertmacro WriteErrorToConsole "$(installer_downgrade_warning)$\n"
      SetErrorLevel 2
      Quit
    ${EndIf}
    MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "$(installer_downgrade_warning)" IDYES +3
    SetErrorLevel 1
    Quit
  ${EndIf}
SectionEnd

; LITERAW: bootstrap the runtime in NSIS's private temporary directory.
!if "${INSTALLWEBVIEW2MODE}" != ""
!define WEBVIEW2CLIENT "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Function ReadWebview2Version
  ${If} ${RunningX64}
    ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW2CLIENT}" "pv"
  ${Else}
    ReadRegStr $0 HKLM "SOFTWARE\${WEBVIEW2CLIENT}" "pv"
  ${EndIf}
  ${If} $0 == "0.0.0.0"
    StrCpy $0 ""
  ${EndIf}
  ; An administrator's per-user runtime is insufficient for a machine install.
  !if "${INSTALLMODE}" == "both"
    ${If} $MultiUser.InstallMode == "AllUsers"
      Return
    ${EndIf}
  !endif
  !if "${INSTALLMODE}" != "perMachine"
    ${If} $0 == ""
      ReadRegStr $0 HKCU "SOFTWARE\${WEBVIEW2CLIENT}" "pv"
    ${EndIf}
    ${If} $0 == "0.0.0.0"
      StrCpy $0 ""
    ${EndIf}
  !endif
FunctionEnd

Section WebView2
  Call ReadWebview2Version
  ${If} $0 != ""
    Goto webview_ready
  ${EndIf}
  StrCpy $2 -1
  InitPluginsDir
  StrCmp $PLUGINSDIR "" webview_failed
  StrCpy $1 "$PLUGINSDIR\WebView2Setup.exe"
  SetOverwrite try
  ClearErrors
  !if "${INSTALLWEBVIEW2MODE}" == "downloadBootstrapper"
    DetailPrint "$(webview2Downloading)"
    ; Stage the HTTPS download without opening a separate download window.
    System::Call 'urlmon::URLDownloadToFileW(p 0, w "https://go.microsoft.com/fwlink/p/?LinkId=2124703", w r1, i 0, p 0) i .r2'
    StrCmp $2 "0" 0 webview_failed
    StrCpy $2 2 ; ERROR_FILE_NOT_FOUND, if the download returned without a file
    IfFileExists "$1" +2
    Goto webview_failed
  !else if "${INSTALLWEBVIEW2MODE}" == "embedBootstrapper"
    File "/oname=$1" "${WEBVIEW2BOOTSTRAPPERPATH}"
    IfErrors webview_failed
  !else if "${INSTALLWEBVIEW2MODE}" == "offlineInstaller"
    File "/oname=$1" "${WEBVIEW2INSTALLERPATH}"
    IfErrors webview_failed
  !endif

  DetailPrint "$(installingWebview2)"
  StrCpy $2 -1
  ClearErrors
  ExecWait '"$1" ${WEBVIEW2INSTALLERARGS} /install' $2
  IfErrors webview_failed
  StrCmp $2 "0" 0 webview_failed
  Call ReadWebview2Version
  StrCpy $2 2 ; the bootstrapper exited successfully but the runtime is absent
  StrCmp $0 "" webview_failed webview_ready

webview_failed:
  DetailPrint "$(installer_webview2_failed) ($2)"
  ${If} $NonInteractive = 1
    !insertmacro WriteErrorToConsole "$(installer_webview2_failed) ($2)$\n"
  ${Else}
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(installer_webview2_failed) ($2)"
  ${EndIf}
  SetErrorLevel 3
  Quit
webview_ready:
SectionEnd
!endif

; Size of the installation in KB and the amount of files and directories
; it contains, only the size is used but `${GetSize}` needs all three
Var InstalledSize
Var InstalledFileCount
Var InstalledDirCount

Section Install
  ; WebView2 installation may take long enough for the app to have reopened.
  !insertmacro LR_CheckAppStopped
  ClearErrors
  SetOutPath $INSTDIR
  IfErrors install_access_failed
  GetTempFileName $0 "$INSTDIR"
  IfErrors install_access_failed
  Delete "$0"
  IfErrors install_access_failed

  ; Report a failed write without the stock File retry dialog in /S or /P.
  SetOverwrite try

  ; Copy main executable
  File "${MAINBINARYSRCPATH}"
  IfErrors install_access_failed

  ; Copy resources
  {{#each resources_dirs}}
    CreateDirectory "$INSTDIR\{{this}}"
    IfErrors install_access_failed
  {{/each}}
  {{#each resources}}
    File /a "/oname={{this.[1]}}" "{{no-escape @key}}"
    IfErrors install_access_failed
  {{/each}}

  ; Copy external binaries
  {{#each binaries}}
    File /a "/oname={{this}}" "{{no-escape @key}}"
    IfErrors install_access_failed
  {{/each}}

  ; Register deep links
  {{#each deep_link_protocols as |protocol| ~}}
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "URL Protocol" ""
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "" "URL:${BUNDLEID} protocol"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\DefaultIcon" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\shell\open\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
  {{/each}}

  ; Create uninstaller
  WriteUninstaller "$INSTDIR\uninstall.exe"
  IfErrors install_access_failed

  ; Save $INSTDIR in registry for future installations
  WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR

  !if "${INSTALLMODE}" == "both"
    ; Save install mode to be selected by default for the next installation such as updating
    ; or when uninstalling
    WriteRegStr SHCTX "${UNINSTKEY}" $MultiUser.InstallMode 1
  !endif
  IfErrors install_access_failed

  ; Read the old executable name for shortcut migration.
  StrCpy $WixUninstallKey ""
  ReadRegStr $OldMainBinaryName SHCTX "${UNINSTKEY}" "MainBinaryName"
  ClearErrors ; older installs may not have saved the name
  WriteRegStr SHCTX "${UNINSTKEY}" "MainBinaryName" "${MAINBINARYNAME}.exe"

  ; Registry information for add/remove programs
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${UNINSTKEY}" "Publisher" "${MANUFACTURER}"
  WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoModify" "1"
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoRepair" "1"
  IfErrors install_access_failed

  ${GetSize} "$INSTDIR" "/M=uninstall.exe /S=0K /G=0" $InstalledSize $InstalledFileCount $InstalledDirCount
  IntOp $InstalledSize $InstalledSize + ${ESTIMATEDSIZE}
  IntFmt $InstalledSize "0x%08X" $InstalledSize
  WriteRegDWORD SHCTX "${UNINSTKEY}" "EstimatedSize" "$InstalledSize"

  !if "${HOMEPAGE}" != ""
    WriteRegStr SHCTX "${UNINSTKEY}" "URLInfoAbout" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "URLUpdateInfo" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "HelpLink" "${HOMEPAGE}"
  !endif

  IfErrors install_access_failed

  ; Create start menu shortcut
  !insertmacro MUI_STARTMENU_WRITE_BEGIN Application
    Call CreateOrUpdateStartMenuShortcut
  !insertmacro MUI_STARTMENU_WRITE_END

  ; Create desktop shortcut for silent and passive installers
  ; because finish page will be skipped
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    Call CreateOrUpdateDesktopShortcut
  ${EndIf}

  !ifmacrodef NSIS_HOOK_POSTINSTALL
    !insertmacro NSIS_HOOK_POSTINSTALL
  !endif

  ${If} $NonInteractive = 1
    SetAutoClose true
  ${EndIf}
  SetErrorLevel 0
  Goto install_done

install_access_failed:
  ${If} $NonInteractive = 1
    !insertmacro WriteErrorToConsole "$(^CantWrite)$INSTDIR$\n"
  ${Else}
    MessageBox MB_OK|MB_ICONSTOP "$(^CantWrite)$INSTDIR"
  ${EndIf}
  SetErrorLevel 4
  Quit
install_done:
SectionEnd

; Arguments passed with the `/ARGS` flag,
; forwarded to the app when it is started by the installer
Var LaunchArgs

Function .onInstSuccess
  ; Check for `/R` flag only in silent and passive installers because
  ; GUI installer has a toggle for the user to (re)start the app
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    ${GetParameters} $InstallerArgs
    ${GetOptions} $InstallerArgs "/R" $LaunchArgs
    ${IfNot} ${Errors}
      ${GetOptions} $InstallerArgs "/ARGS" $LaunchArgs
      nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" "$LaunchArgs"
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro SetContext

  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_UNINIT
  !endif

  ${un.GetParameters} $InstallerArgs
  ${GetOptions} $InstallerArgs "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $InstallerArgs "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  !insertmacro LR_SetNonInteractive
  ${If} $NonInteractive = 0
    !insertmacro MUI_UNGETLANGUAGE
  ${EndIf}
  !if "${INSTALLMODE}" == "both"
    Call un.SelectInstallScope ; LITERAW
  !endif

  ; Do not act on an arbitrary directory supplied through NSIS's _?= argument.
  ReadRegStr $0 SHCTX "${UNINSTKEY}" "InstallLocation"
  ${If} $0 != '$\"$INSTDIR$\"'
    SetErrorLevel 4
    Abort
  ${EndIf}
FunctionEnd

{{#if deep_link_protocols}}
; Command a deep link protocol is registered to open,
; used to check whether the protocol belongs to this app
Var DeepLinkCommand
{{/if}}

; Return the leaf attributes only if every component is physical and readable.
; Zero means the path cannot be verified. GetParent returns C: at the drive root.
Function un.PhysicalPathAttributes
  Pop $0
  StrCpy $1 0
  ${DoWhile} $0 != ""
    StrCpy $2 $0 1 -1
    ${If} $2 == ":"
      StrLen $2 $0
      ${If} $2 = 2
        Push $1
        Return
      ${EndIf}
      ${ExitDo}
    ${EndIf}
    System::Call 'kernel32::GetFileAttributesW(w r0) i .r2'
    ${If} $2 = -1
      ${ExitDo}
    ${EndIf}
    IntOp $3 $2 & 0x400 ; FILE_ATTRIBUTE_REPARSE_POINT
    ${If} $3 != 0
      ${ExitDo}
    ${EndIf}
    ${If} $1 = 0
      StrCpy $1 $2
    ${EndIf}
    ${un.GetParent} $0 $0
  ${Loop}
  Push 0
FunctionEnd

; Delete the verified object through its handle. A path replaced after the
; attributes check must not redirect deletion through a junction.
Function un.RemovePhysicalPath
  Pop $5 ; expected file type, 0 for a file or 0x10 for a directory
  Pop $0
  ; DELETE | FILE_READ_ATTRIBUTES, no sharing for delete/rename,
  ; OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT.
  System::Call 'kernel32::CreateFileW(w r0, i 0x10080, i 3, p 0, i 3, i 0x02200000, p 0) p .r1'
  ${If} $1 P= -1
    Push 0
    Return
  ${EndIf}
  StrCpy $4 1 ; an unverifiable path is skipped
  System::Call 'kernel32::GetFinalPathNameByHandleW(p r1, w .r2, i ${NSIS_MAX_STRLEN}, i 0) i .r3'
  ${If} $3 > 0
  ${AndIf} $3 < ${NSIS_MAX_STRLEN}
  ${AndIf} $2 == "\\?\$0"
    ; FileAttributeTagInfo, then FileDispositionInfo (one BOOLEAN).
    System::Call 'kernel32::GetFileInformationByHandleEx(p r1, i 9, *l .r3, i 8) i .r2'
    IntOp $3 $3 & 0x410 ; FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY
    ${If} $2 != 0
    ${AndIf} $3 = $5
      System::Call 'kernel32::SetFileInformationByHandle(p r1, i 4, *i 1, i 1) i .r4'
    ${EndIf}
  ${EndIf}
  System::Call 'kernel32::CloseHandle(p r1)'
  Push $4
FunctionEnd

!macro LR_DeleteInstalledFile PATH
  Push "${PATH}"
  Call un.PhysicalPathAttributes
  Pop $0
  ${If} $0 != 0
    IntOp $0 $0 & 0x10 ; FILE_ATTRIBUTE_DIRECTORY
    ${If} $0 = 0
      Push "${PATH}"
      Push 0
      Call un.RemovePhysicalPath
      Pop $0
      ${If} $0 = 0
        Goto uninstall_write_failed
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro LR_RemoveEmptyDir PATH
  Push "${PATH}"
  Call un.PhysicalPathAttributes
  Pop $0
  IntOp $0 $0 & 0x10
  ${If} $0 != 0
    Push "${PATH}"
    Push 0x10
    Call un.RemovePhysicalPath
    Pop $0
  ${EndIf}
!macroend

!ifmacrodef LR_HOOK_FUNCTIONS
  !insertmacro LR_HOOK_FUNCTIONS
!endif

Section Uninstall
  !insertmacro LR_CheckAppStopped

  ; Only entries from the bundle and empty directories belong to the uninstaller.
  !insertmacro LR_DeleteInstalledFile "$INSTDIR\${MAINBINARYNAME}.exe"
  {{#each resources}}
    !insertmacro LR_DeleteInstalledFile "$INSTDIR\{{this.[1]}}"
  {{/each}}
  {{#each binaries}}
    !insertmacro LR_DeleteInstalledFile "$INSTDIR\{{this}}"
  {{/each}}

  !ifmacrodef NSIS_HOOK_PREUNINSTALL
    !insertmacro NSIS_HOOK_PREUNINSTALL
  !endif

  ; Delete deep links
  {{#each deep_link_protocols as |protocol| ~}}
    ReadRegStr $DeepLinkCommand SHCTX "Software\Classes\\{{protocol}}\shell\open\command" ""
    ${If} $DeepLinkCommand == "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
      DeleteRegKey SHCTX "Software\Classes\\{{protocol}}"
    ${EndIf}
  {{/each}}


  ; Delete uninstaller
  !insertmacro LR_DeleteInstalledFile "$INSTDIR\uninstall.exe"

  {{#each resources_ancestors}}
    !insertmacro LR_RemoveEmptyDir "$INSTDIR\{{this}}"
  {{/each}}
  !insertmacro LR_RemoveEmptyDir "$INSTDIR"

  ; Remove shortcuts if not updating
  ${If} $UpdateMode <> 1
    !insertmacro DeleteAppUserModelId

    ; Remove start menu shortcut
    !insertmacro MUI_STARTMENU_GETFOLDER Application $AppStartMenuFolder
    !insertmacro IsShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      RMDir "$SMPROGRAMS\$AppStartMenuFolder"
    ${EndIf}
    !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${EndIf}

    ; Remove desktop shortcuts
    !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$DESKTOP\${PRODUCTNAME}.lnk"
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}

  ; Remove registry information for add/remove programs
  !if "${INSTALLMODE}" == "both"
    DeleteRegKey SHCTX "${UNINSTKEY}"
  !else if "${INSTALLMODE}" == "perMachine"
    DeleteRegKey HKLM "${UNINSTKEY}"
  !else
    DeleteRegKey HKCU "${UNINSTKEY}"
  !endif

  ; Removes the Autostart entry for ${PRODUCTNAME} from the HKCU Run key if it exists.
  ; This ensures the program does not launch automatically after uninstallation if it exists.
  ; If it doesn't exist, it does nothing.
  ; We do this when not updating (to preserve the registry value on updates)
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
  ${EndIf}

  ; LITERAW (REQ-D01-12): forget the install location and language, registry only.
  ; App data removal is T-D01-07's allow-listed cleanup, never upstream's recursive delete.
  ${If} $UpdateMode <> 1
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"
    DeleteRegValue HKCU "${MANUPRODUCTKEY}" "Installer Language"
    DeleteRegKey /ifempty HKCU "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty HKCU "${MANUKEY}"
  ${EndIf}

  !ifmacrodef NSIS_HOOK_POSTUNINSTALL
    !insertmacro NSIS_HOOK_POSTUNINSTALL
  !endif

  ${If} $NonInteractive = 1
    SetAutoClose true
  ${EndIf}
  SetErrorLevel 0
  Goto uninstall_done

uninstall_write_failed:
  ${If} $NonInteractive = 0
    MessageBox MB_OK|MB_ICONSTOP "$(^CantWrite)$INSTDIR"
  ${EndIf}
  SetErrorLevel 4
  Quit
uninstall_done:
SectionEnd

!if "${INSTALLMODE}" == "both"
Function SetMultiUserInstallLocation
  ; MultiUser defaults to the installer's Program Files folder. Use the app's
  ; architecture when a native x64 installer contains a 32-bit application.
  ; LITERAW (REQ-D01-02): per-user goes under %LOCALAPPDATA%\Programs.
  ${If} $MultiUser.InstallMode == "CurrentUser"
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${PRODUCTNAME}"
  ${EndIf}
  !if "${ARCH}" == "x86"
    ${If} $MultiUser.InstallMode == "AllUsers"
      StrCpy $INSTDIR "$PROGRAMFILES32\${PRODUCTNAME}"
    ${EndIf}
  !endif

  Call RestorePreviousInstallLocation
FunctionEnd

; LITERAW (REQ-D01-02, DEC-126): install scope for a process that starts unelevated.
Function SelectInstallScope
  UserInfo::GetAccountType ; "Admin" only when the token is actually elevated
  Pop $0

  ; /ALLUSERS and /CURRENTUSER, else keep an existing per-machine install
  StrCpy $R2 ""
  ClearErrors
  ${GetOptions} $InstallerArgs "/ALLUSERS" $R1
  ${IfNot} ${Errors}
    StrCpy $R2 "AllUsers"
  ${Else}
    ClearErrors
    ${GetOptions} $InstallerArgs "/CURRENTUSER" $R1
    ${If} ${Errors}
      ReadRegStr $R1 HKCU "${UNINSTKEY}" "CurrentUser"
      ${If} $R1 == ""
        ReadRegStr $R1 HKLM "${UNINSTKEY}" "AllUsers"
        ${If} $R1 != ""
          StrCpy $R2 "AllUsers"
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}

  ; Offer the per-machine choice to unelevated users too: UAC asks on leaving the page
  StrCpy $MultiUser.Privileges "Admin"

  ${If} $R2 != "AllUsers"
    Call MultiUser.InstallMode.CurrentUser
    Return
  ${EndIf}
  ${If} $0 != "Admin"
    ${If} $NonInteractive = 1
      SetErrorLevel 4
      Abort
    ${EndIf}
  ${EndIf}
  Call MultiUser.InstallMode.AllUsers
FunctionEnd

Function ElevateIfPerMachine
  ${If} $MultiUser.InstallMode != "AllUsers"
    Return
  ${EndIf}
  UserInfo::GetAccountType
  Pop $0
  ${If} $0 == "Admin"
    Return
  ${EndIf}
  ; NSIS strips /D= from the command line and requires it last, unquoted
  StrCpy $R1 "/ALLUSERS $InstallerArgs"
  ${If} $CmdLineInstallDir != ""
    StrCpy $R1 "$R1 /D=$CmdLineInstallDir"
  ${EndIf}
  ClearErrors
  ExecShell "runas" "$EXEPATH" "$R1"
  ${If} ${Errors}
    Abort ; UAC refused: stay on the page
  ${EndIf}
  Quit
FunctionEnd

; The uninstaller also starts unelevated, a per-machine one must elevate itself
Function un.SelectInstallScope
  ReadRegStr $R1 HKLM "${UNINSTKEY}" "InstallLocation"
  ${If} $R1 != "$\"$INSTDIR$\""
    Call un.MultiUser.InstallMode.CurrentUser
    Return
  ${EndIf}
  Call un.MultiUser.InstallMode.AllUsers
  UserInfo::GetAccountType
  Pop $0
  ${If} $0 != "Admin"
    ${If} $NonInteractive = 1
      SetErrorLevel 4
      Abort
    ${EndIf}
    SetShellVarContext current
    ClearErrors
    ExecShell "runas" "$INSTDIR\uninstall.exe" '$InstallerArgs /ORIGINALPROFILE="$PROFILE"'
    ${If} ${Errors}
      SetErrorLevel 1
      Abort
    ${EndIf}
    Quit
  ${EndIf}
FunctionEnd
!endif

Function RestorePreviousInstallLocation
  ; Install dir passed with `/D=` takes precedence
  ${If} $CmdLineInstallDir != ""
    StrCpy $INSTDIR $CmdLineInstallDir
    Return
  ${EndIf}

  Call GetPreviousInstallLocation
  StrCmp $PreviousInstallDir "" +2 0
    StrCpy $INSTDIR $PreviousInstallDir
FunctionEnd

Function GetPreviousInstallLocation
  ; The registered uninstaller path does not depend on the publisher, which may
  ; have changed since the previous installation. Strip its surrounding quotes.
  ReadRegStr $PreviousInstallDir SHCTX "${UNINSTKEY}" "UninstallString"
  StrCpy $PreviousInstallDir $PreviousInstallDir -1 1
  ${GetParent} $PreviousInstallDir $PreviousInstallDir
FunctionEnd

!if "${STARTMENUFOLDER}" == ""
  Function Skip
    Abort
  FunctionEnd
!endif

Function SkipIfPassive
  ${IfThen} $NonInteractive = 1  ${|} Abort ${|}
FunctionEnd
Function un.SkipIfPassive
  ${IfThen} $NonInteractive = 1  ${|} Abort ${|}
FunctionEnd
