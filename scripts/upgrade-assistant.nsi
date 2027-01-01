Unicode true
RequestExecutionLevel user
SilentInstall silent
CRCCheck force
SetCompress off
!include "x64.nsh"
Name "Mineradio 2.2.8"
Caption "Mineradio 2.2.8"
Icon "build\icon.ico"
OutFile "release\Mineradio-2.2.8-Setup.exe"
VIProductVersion "2.2.8.0"
VIAddVersionKey "ProductName" "Mineradio Upgrade Assistant"
VIAddVersionKey "ProductVersion" "2.2.8"
VIAddVersionKey "FileVersion" "2.2.8"
VIAddVersionKey "FileDescription" "Mineradio 2.2.8 - optional Rust Alpha.11 installation"
VIAddVersionKey "LegalCopyright" "Mineradio contributors (GPL-3.0-only)"
!define DEST "$LOCALAPPDATA\Programs\Mineradio Rust"
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\MineradioRustPreview"

Section
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "需要 Windows x64。"
    SetErrorLevel 1
    Quit
  ${EndIf}
  ; The legacy updater passes --updated /S --force-run. Always ask, even
  ; for that invocation. The default button declines the preview.
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2|MB_SETFOREGROUND "是否并行安装并启动 Mineradio Rust Alpha.11 预发布版？$\r$\n$\r$\n保留原播放器、快捷方式和数据。预览版首次启动会询问是否从旧版导入登录会话、歌单、播放记录、壁纸和设置。$\r$\n$\r$\n后续请从 Mineradio Rust Preview 启动。选择“否”可取消安装，继续使用原版。" IDYES consent
  SetErrorLevel 0
  Quit
consent:
  ReadRegStr $0 HKCU "${ARP}" "DisplayVersion"
  StrCmp $0 "" +2
    Goto existing
  IfFileExists "${DEST}\*.*" existing
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  ClearErrors
  File /oname=preview.exe "Mineradio-3.0.0-alpha.11-Setup.exe"
  IfErrors failed
  ExecWait '"$PLUGINSDIR\preview.exe" /S' $1
  IfErrors failed
  IntCmp $1 0 +2
    Goto failed
  ReadRegStr $0 HKCU "${ARP}" "DisplayVersion"
  StrCmp $0 "3.0.0-alpha.11" +2
    Goto failed
  IfFileExists "${DEST}\Mineradio.exe" +2
    Goto failed
  SetOutPath "${DEST}"
  ClearErrors
  Exec '"${DEST}\Mineradio.exe"'
  IfErrors failed
  SetErrorLevel 0
  Quit
existing:
  MessageBox MB_OK|MB_ICONINFORMATION "检测到已有 Rust 版或其安装目录，已跳过安装以免覆盖。请从 Mineradio Rust Preview 启动并检查更新。"
  SetErrorLevel 0
  Quit
failed:
  MessageBox MB_OK|MB_ICONSTOP "无法完成 Rust 预览版的安装或启动。原版仍可使用，请从 GitHub 发布页获取 Alpha.11。"
  SetErrorLevel 1
SectionEnd
