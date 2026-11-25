; Extra installer steps for Online Eye.

!macro NSIS_HOOK_PREINSTALL
  ; Close a running copy (it may live in the tray) so files can be replaced.
  nsExec::Exec 'taskkill /F /IM OnlineEye.exe'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec 'taskkill /F /IM OnlineEye.exe'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove the autostart entry created by the app.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "OnlineEye"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "OnlineEye"
!macroend
