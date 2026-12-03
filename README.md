# Pyrenean Lily

rgx 的原生 Windows 桌面搜索界面 · A native Windows desktop GUI for rgx

![screenshot](docs/screenshot.png)

## 项目简介

[rgx](https://github.com/danalec/rgx) 是 ripgrep 兼容的搜索工具，区别是它能读进文件内部 —— PDF、Office 文档、压缩包等容器都在扫描范围内，输出仍是 `path:line:text`。

Pyrenean Lily 给它套一层原生 Windows 界面：引擎以子进程 `rgx --serve` 接入，stdio 上走 JSON 帧；界面用 Rust + Slint 1.19 构建，支持无 GPU 的软件渲染。当前版本 `0.1.0`。

## 和 rgx、rgy 的关系

同一个作者下还有一个 [rgy](https://github.com/danalec/rgy)，很容易混在一起。三者是这样分工的：

- **rgx** —— 底下的引擎。`rg` 兼容的命令行，外加能把 PDF、Office、压缩包读进来的适配器层。本项目对它的依赖只有一份 `rgx.exe`：拉起来当 `rgx --serve` 子进程，stdin 发查询、stdout 收 JSON 帧，界面自己不开文件。
- **rgy** —— 「先找文件，再看里面」的整套应用：`searchctl`（CLI）、`searchd`（守护进程）和 `rgxy`（Alt+Space 唤起的小窗），把 rgx 的正则引擎 `rgx_core::regex::ByteRegex` 搬进去，名字走索引、按索引缩小内容查询范围。它的 `grep:` / `regex:` 目前只在文件自身的字节上确认，适配器层还没接进它的搜索路径——所以 PDF / Office / 压缩包内部的内容，它搜不到。
- **Pyrenean Lily** —— 只做事后者的界面：给 rgx 一个常驻的多文件夹搜索窗口，格式覆盖面完全取决于 `rgx.exe` 能读什么。它不装 rgy，也不用 rgy 的索引或守护进程；每次查询都让 rgx 重新扫盘。

| | rgy（`rgxy` 启动器） | Pyrenean Lily |
|---|---|---|
| 形态 | 快捷唤起的小窗，一问一答找文件 | 常驻窗口：多文件夹、类型场景、按文件分组的结果 |
| 名字怎么来 | 一次建好的索引，`--max-age` 决定多久重建 | 不建索引，每次都让 rgx 扫当前的盘 |
| 能不能读进 PDF / Office / 压缩包 | 还不能（适配器未进 rgy 的搜索路径） | 能，交给 `rgx --json` |
| 要装什么 | 自己带引擎和守护进程 | 一份 `rgx.exe` |

本项目是独立仓库，代码不在 rgx 和 rgy 里，也不属于它们的发布内容。

## 核心特性

- **一次搜索覆盖所有格式。** 候选文件一次性交给 `rgx --json` 查询，普通文本与 PDF、Office（doc / docx / xls / xlsx / ppt / pptx）、压缩包等 rgx 能读进的格式一同处理。容器内部的命中显示为 `外层文件!内层路径`，双击打开的是外层文件，行上带「容器 · 扩展名」标签。
- **字面量与正则双模式。** 默认按字面量匹配（`--fixed-strings`），切换到正则模式后按正则解释查询词。
- **结果按文件分组。** 一级是文件、二级是命中行（带行号与命中高亮），可全部展开 / 折叠；二次筛选只按文件名过滤已有结果，不重新扫描；双击用系统默认程序打开，右键菜单可「用默认程序打开 / 在资源管理器中显示 / 复制路径」。
- **候选文件类型场景化。** 内置「Office 场景」（doc、docx、xls、xlsx、ppt、pptx、pdf）与「编程场景」（rs、py、ts、js、go、java、md、markdown、log）两组，另带「合同台账」「日志归档」两个可直接编辑的示例场景；自定义场景能新增、编辑、删除，内置两组只能勾选。选中场景的后缀合并去重后作为 `--glob` 传给 rgx。
- **目标文件夹。** 点「添加文件夹」用系统对话框选目录，或从资源管理器把文件夹拖到「添加文件夹」按钮上；列表里悬停显示完整路径，每个文件夹可单独移除。可选的「忽略 ignore 规则」勾选后向 rgx 传 `--no-ignore`，`.gitignore` 等规则不再生效。
- **分批搜索、结果渐进呈现。** 候选文件按大小升序切批，每批不少于 100 MiB（不足的尾批并进前一批），小文件批先返回、命中先追加到面板；全部分批完成后结果统一按绝对路径字典序排列。状态栏显示候选数、已处理文件数、命中数与扫描速度。
- **配置自动持久化。** 目标文件夹、场景和 ignore 选项写入 `%APPDATA%\Rosmeowtis\pyrenean-lily\config.json`；读不出来或写不进去时静默退回默认值，不影响搜索。
- **跟随系统的深浅色。** 界面配色绑定 `Palette.color-scheme`，没有应用内开关；F1 打开帮助窗口，「关于」里显示 rgx 版本与它报告的格式数。

## 安装与使用

### Windows 安装包

发行包是 `dist\pyrenean-lily-0.1.0-setup.exe`（NSIS 编译）：

- **单用户安装，免管理员权限**（`RequestExecutionLevel user`），默认装到 `%LOCALAPPDATA%\Programs\Pyrenean Lily`，快捷方式落在当前用户的开始菜单，桌面快捷方式可选。
- 安装目录内自带 `rgx.exe` 与 MSVC 140 运行库（`vcruntime140.dll`、`vcruntime140_1.dll`），不要求系统另行安装 rgx 或 VC++ 运行库。程序启动时**优先使用与 `pyrenean-lily.exe` 同目录的 `rgx.exe`**，PATH 上的同名程序不会混进来。
- 卸载只删程序文件与注册表项，`%APPDATA%` 下的配置保留。

### 命令行启动

```sh
pyrenean-lily.exe [--query <关键词>] [<文件夹>...]
```

- 位置参数是已存在的目录，会被填进「目标文件夹」并覆盖上次保存的列表；一个都不给就沿用上次保存的文件夹。
- `--query` 指定启动后立刻执行一次的搜索词。
- 除 `--query` 外的开关都按目录判断，非目录参数（例如误传的选项）会被忽略。

无 GPU 或显卡驱动受限的机器，用 Slint 的软件渲染后端：

```sh
set SLINT_BACKEND=winit-software
```

## 从源码构建与打包

需要 Rust 工具链（`rust-version = 1.88`，edition 2024）；打包另外需要一份 `rgx.exe` 和 NSIS 3.x。

开发构建与测试：

```sh
cargo build
cargo build --release
cargo test
```

运行时的 `rgx.exe` 按顺序查找：程序自身目录 → 环境变量 `PYRENEAN_RGX` → `%USERPROFILE%\.local\bin\rgx.exe` → PATH。

构建 Windows 安装包（PowerShell 7）：

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1
```

脚本依次执行 `cargo build --release`、把 `pyrenean-lily.exe`、`rgx.exe` 与两个 MSVC 运行库备到 `dist\stage\`，最后调 `makensis` 生成 `dist\pyrenean-lily-<版本>-setup.exe`。版本号取自 `Cargo.toml`。

- `-RgxExe <路径>` 指定打包用的 `rgx.exe`；不指定时依次找 rgx 仓库的 `target\release\rgx.exe`、`%USERPROFILE%\.local\bin\rgx.exe`、PATH。
- `-Makensis <路径>` 覆盖默认的 `C:\Program Files (x86)\NSIS\makensis.exe`。

## 开源协议

MIT，全文见 [LICENSE](LICENSE)。界面框架 Slint 1.19 以 Royalty-free 2.0 授权使用，归属声明在「关于」窗口里。
