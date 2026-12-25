; ADR-0060: the uninstaller takes back every Windows registration the app made (Explorer verbs, Open with,
; magnet: links, start with Windows), with the same code as Settings, About, Remove from Windows.
!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --unregister-shell'
!macroend
