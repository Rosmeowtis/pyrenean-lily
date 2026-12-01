#Requires -Version 7.0
<#
.SYNOPSIS
    构建 Pyrenean Lily 的 release 程序和 NSIS 安装包。
.DESCRIPTION
    1. cargo build --release
    2. 把 pyrenean-lily.exe、rgx.exe 和 MSVC 140 运行库 staging 到 dist\stage\
    3. makensis 编译 installer\pyrenean-lily.nsi -> dist\pyrenean-lily-<版本>-setup.exe
#>
[CmdletBinding()]
param(
    # 发行用的 rgx.exe：默认取 rgx 仓库的 release 产物，找不到再退到 ~\.local\bin
    [string]$RgxExe,
    [string]$Makensis = 'C:\Program Files (x86)\NSIS\makensis.exe'
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
$stage = Join-Path $root 'dist\stage'
$dist = Join-Path $root 'dist'

function Resolve-Rgx {
    param([string]$Override)
    if ($Override) {
        if (-not (Test-Path -LiteralPath $Override -PathType Leaf)) {
            throw "指定的 rgx.exe 不存在：$Override"
        }
        return (Resolve-Path -LiteralPath $Override).Path
    }
    $candidates = @(
        'E:\rgx-projects\rgx\target\release\rgx.exe'
        (Join-Path $env:USERPROFILE '.local\bin\rgx.exe')
        (Get-Command rgx -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    throw '找不到 rgx.exe，用 -RgxExe 指定它的路径。'
}

Write-Host '==> cargo build --release'
Push-Location $root
try {
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build 失败（$LASTEXITCODE）" }
} finally {
    Pop-Location
}

$mainExe = Join-Path $root 'target\release\pyrenean-lily.exe'
if (-not (Test-Path -LiteralPath $mainExe -PathType Leaf)) {
    throw "没有构建出 $mainExe"
}
$rgx = Resolve-Rgx -Override $RgxExe

Write-Host "==> staging -> $stage"
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null

Copy-Item -LiteralPath $mainExe -Destination $stage
Copy-Item -LiteralPath $rgx -Destination (Join-Path $stage 'rgx.exe')

# pyrenean-lily.exe 与 rgx.exe 的导入表里唯一的 MSVC 运行库项是 VCRUNTIME140.dll（其余是随系统走的
# UCRT api-ms-win-crt-*）。VCRUNTIME140_1.dll 只是同族的 EH4 助手，带上它防将来的重编，代价 50 KB。
# MSVCP140.dll 是 C++ 标准库，两个 Rust 程序都不导入，不打。
foreach ($dll in 'vcruntime140.dll', 'vcruntime140_1.dll') {
    $source = Join-Path $env:SystemRoot "System32\$dll"
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "缺少 64 位运行库 $source"
    }
    Copy-Item -LiteralPath $source -Destination $stage
}

Write-Host '==> staging 内容'
Get-ChildItem -LiteralPath $stage | ForEach-Object { '    {0,-24} {1,12:N0} bytes' -f $_.Name, $_.Length }

if (-not (Test-Path -LiteralPath $Makensis -PathType Leaf)) {
    throw "找不到 makensis.exe：$Makensis"
}

$version = (Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' |
        Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw '读不出 Cargo.toml 里的 version' }

Write-Host "==> makensis (Pyrenean Lily $version)"
# NSIS 只有见到 BOM 才认 UTF-8；脚本文件不带 BOM，所以这里明说输入是 UTF-8
& $Makensis /V2 /INPUTCHARSET UTF8 "/DPRODUCT_VERSION=$version" (Join-Path $root 'installer\pyrenean-lily.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis 失败（$LASTEXITCODE）" }

$setup = Join-Path $dist "pyrenean-lily-$version-setup.exe"
$file = Get-Item -LiteralPath $setup
'{0}  {1:N0} bytes  ({2:N1} MiB)' -f $file.FullName, $file.Length, ($file.Length / 1MB)
