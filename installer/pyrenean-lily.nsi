; Pyrenean Lily 单用户安装程序（无需管理员权限）。
; 打包 pyrenean-lily.exe、同目录的 rgx.exe，以及两者唯一导入的 MSVC 140 运行库。
; 构建：scripts/build-installer.ps1（先备好 dist\stage\，再调 makensis）。
; 本文件是**不带 BOM** 的 UTF-8：NSIS 没有 BOM 时会按代码页读，中文就报 Bad text encoding，
; 所以构建脚本给 makensis 加了 /INPUTCHARSET UTF8。手改后别去掉那个参数，也别指望 BOM。

Unicode True
RequestExecutionLevel user
ManifestDPIAware true

!ifndef PRODUCT_VERSION
    !define PRODUCT_VERSION "0.1.0"
!endif

!define PRODUCT_NAME "Pyrenean Lily"
!define PRODUCT_PUBLISHER "Rosmeowtis"
!define PRODUCT_EXE "pyrenean-lily.exe"
!define PRODUCT_REG_KEY "Software\Rosmeowtis\Pyrenean Lily"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PyreneanLily"
; dist/ 由构建脚本填好，NSI 只读不写
!ifndef STAGE
    !define STAGE "..\dist\stage"
!endif

Name "${PRODUCT_NAME} ${PRODUCT_VERSION}"
BrandingText "${PRODUCT_NAME} ${PRODUCT_VERSION}"
OutFile "..\dist\pyrenean-lily-${PRODUCT_VERSION}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Pyrenean Lily"
InstallDirRegKey HKCU "${PRODUCT_REG_KEY}" "InstallDir"
ShowInstDetails show
ShowUninstDetails show

!include "MUI2.nsh"
!include "FileFunc.nsh"

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${PRODUCT_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "立即运行 Pyrenean Lily"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"

Section "Pyrenean Lily（必需）" SecMain
    SectionIn RO

    ; 单用户安装：快捷方式落在当前用户的开始菜单 / 桌面，卸载项写 HKCU
    SetShellVarContext current

    SetOutPath "$INSTDIR"
    SetOverwrite on
    File "${STAGE}\${PRODUCT_EXE}"
    ; 主程序只从自身目录找 rgx，所以它必须和 pyrenean-lily.exe 待在一起
    File "${STAGE}\rgx.exe"
    ; 两个 exe 的导入表里唯一的 MSVC 运行库项就是 VCRUNTIME140.dll
    File "${STAGE}\vcruntime140.dll"
    File "${STAGE}\vcruntime140_1.dll"

    WriteUninstaller "$INSTDIR\uninstall.exe"

    CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
    CreateShortCut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXE}" "" "$INSTDIR\${PRODUCT_EXE}" 0
    CreateShortCut "$SMPROGRAMS\${PRODUCT_NAME}\卸载 ${PRODUCT_NAME}.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\uninstall.exe" 0

    WriteRegStr HKCU "${PRODUCT_REG_KEY}" "InstallDir" "$INSTDIR"

    WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${PRODUCT_NAME}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
    WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${PRODUCT_EXE}"
    WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "创建桌面快捷方式" SecDesktop
    CreateShortCut "$DESKTOP\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXE}" "" "$INSTDIR\${PRODUCT_EXE}" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "程序文件、rgx 引擎、运行库，以及开始菜单快捷方式。"
    !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "在桌面放一个 Pyrenean Lily 快捷方式。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
    SetShellVarContext current

    Delete "$INSTDIR\${PRODUCT_EXE}"
    Delete "$INSTDIR\rgx.exe"
    Delete "$INSTDIR\vcruntime140.dll"
    Delete "$INSTDIR\vcruntime140_1.dll"
    Delete "$INSTDIR\uninstall.exe"

    Delete "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk"
    Delete "$SMPROGRAMS\${PRODUCT_NAME}\卸载 ${PRODUCT_NAME}.lnk"
    RMDir "$SMPROGRAMS\${PRODUCT_NAME}"
    Delete "$DESKTOP\${PRODUCT_NAME}.lnk"

    DeleteRegKey HKCU "${UNINST_KEY}"
    DeleteRegKey HKCU "${PRODUCT_REG_KEY}"

    ; 用户配置在 %APPDATA%\Rosmeowtis\pyrenean-lily\，卸载不动它
    RMDir "$INSTDIR"
SectionEnd
