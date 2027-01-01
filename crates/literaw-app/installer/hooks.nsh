; SPEC-D01 installer hooks, skeleton (T-D01-01). installer.nsi includes this file before its
; own defines and invokes each macro when it is defined. T-D01-07 fills them from
; specs/features/SPEC-D01-nsis-installer-portable/contracts/installer-hooks.nsh.
; Registry writes use SHCTX: HKCU for per-user, HKLM for per-machine installs.

!macro NSIS_HOOK_PREINSTALL
!macroend

!macro NSIS_HOOK_POSTINSTALL
!macroend

!macro NSIS_HOOK_PREUNINSTALL
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend
