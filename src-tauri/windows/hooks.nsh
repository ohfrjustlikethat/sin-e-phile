; ADR-0060: the uninstaller takes back every Windows registration the app made (Explorer verbs, Open with,
; magnet: links, start with Windows), with the same code as Settings, About, Remove from Windows.
!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --unregister-shell'
!macroend

; Phase 21 E1: Tauri's uninstaller keeps the key that remembers the install folder unless "Delete app data" is
; ticked (a silent uninstall never ticks it). It is not the person's data, only where to install next time, and with
; the app gone it is an orphan: removed here, except when the uninstall is part of an update, which writes it again.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"
    DeleteRegKey HKCU "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty HKCU "${MANUKEY}"
  ${EndIf}
!macroend
