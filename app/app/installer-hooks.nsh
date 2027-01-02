!macro NSIS_HOOK_PREINSTALL
  ; 安装前关闭残留的旧版进程，避免文件占用导致覆盖失败
﻿!macro NSIS_HOOK_PREINSTALL
  ; 安装前关闭残留的旧版进程，避免文件占用导致覆盖失败
  nsExec::Exec 'taskkill /F /IM lanmate-app.exe /T'
  Delete "$DESKTOP\蓝莓特LANMate.lnk"
  Delete "$DESKTOP\蓝莓特 LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特 LANMate.lnk"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; 清理 productName 改为 LanMate 之前遗留的旧卸载项与快捷方式
  Delete "$DESKTOP\蓝莓特LANMate.lnk"
  Delete "$DESKTOP\蓝莓特 LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特 LANMate.lnk"
  ${If} $INSTDIR != "$LOCALAPPDATA\蓝莓特LANMate"
    RMDir /r "$LOCALAPPDATA\蓝莓特LANMate"
  ${EndIf}
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\蓝莓特LANMate"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$DESKTOP\蓝莓特LANMate.lnk"
  Delete "$DESKTOP\蓝莓特 LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特 LANMate.lnk"
!macroend
  Pop $0
  Delete "$DESKTOP\蓝莓特LANMate.lnk"
  Delete "$DESKTOP\蓝莓特 LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特 LANMate.lnk"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; 清理 productName 改为 LanMate 之前遗留的旧卸载项与快捷方式
  Delete "$DESKTOP\蓝莓特LANMate.lnk"
  Delete "$DESKTOP\蓝莓特 LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特 LANMate.lnk"
  ${If} $INSTDIR != "$LOCALAPPDATA\蓝莓特LANMate"
    RMDir /r "$LOCALAPPDATA\蓝莓特LANMate"
  ${EndIf}
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\蓝莓特LANMate"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$DESKTOP\蓝莓特LANMate.lnk"
  Delete "$DESKTOP\蓝莓特 LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特LANMate.lnk"
  Delete "$SMPROGRAMS\蓝莓特 LANMate.lnk"
!macroend
