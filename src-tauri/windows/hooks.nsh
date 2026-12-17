; Hooks del instalador de StreamFab Limiter (Tauri NSIS).
; El instalador se ejecuta con permisos de administrador (installMode perMachine).

!macro SFL_StopLimiter
  ; Cerrar la app y descargar el driver WinDivert para poder sustituir sus archivos.
  nsExec::Exec 'taskkill /F /T /IM streamfab-limiter.exe'
  Sleep 800
  nsExec::Exec 'sc stop WinDivert'
  Sleep 800
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro SFL_StopLimiter
  ; Versión anterior instalada sólo para el usuario: desinstalarla en silencio.
  ReadEnvStr $R0 LOCALAPPDATA
  IfFileExists "$R0\StreamFab Limiter\uninstall.exe" 0 sfl_no_old
    ExecWait '"$R0\StreamFab Limiter\uninstall.exe" /S'
    Sleep 1500
    RMDir /r "$R0\StreamFab Limiter"
  sfl_no_old:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro SFL_StopLimiter
  ; Quitar la tarea de inicio con Windows.
  nsExec::Exec 'schtasks /Delete /TN "StreamFab Limiter" /F'
!macroend
