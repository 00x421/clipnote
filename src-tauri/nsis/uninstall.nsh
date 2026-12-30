; SPDX-License-Identifier: GPL-3.0-or-later
!include "LogicLib.nsh"

!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Stopping ClipNote before uninstall..."

  ; ClipNote 最小化到托盘时主窗口隐藏，卸载器无法依赖正常关闭请求。
  ; 在删除文件前强制结束进程，避免 exe 被占用导致卸载失败。
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM clipnote.exe'
  Sleep 1200

  ; 清理 tauri-plugin-autostart 写入的开机自启注册表项，
  ; 避免系统在卸载后仍尝试启动已删除的程序。
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ClipNote"

  ; 清理 NSIS 记录的上次安装路径，避免下次静默安装继续复用旧目录。
  DeleteRegKey HKCU "Software\ClipNote\ClipNote"
  DeleteRegKey /ifempty HKCU "Software\ClipNote"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; 兜底：如果卸载器还没完全退出，安装目录可能暂时删不掉，
  ; 这里拉一个后台任务等待几秒后再尝试清理残留。
  DetailPrint "Scheduling leftover install directory cleanup..."
  nsExec::Exec '"$SYSDIR\cmd.exe" /C start "" /MIN powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command "Start-Sleep -Seconds 3; Stop-Process -Name clipnote -Force -ErrorAction SilentlyContinue; Remove-Item -LiteralPath ''$INSTDIR'' -Force -Recurse -ErrorAction SilentlyContinue"'
!macroend
