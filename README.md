# pyrenean-lily

[rgx](https://github.com/) 的原生 Windows 桌面界面。rgx 是 ripgrep 兼容的搜索工具，区别是它能读进文件内部 —— PDF、Office、压缩包、邮件、数据库 —— 输出仍是 `path:line:text`。

界面用 Slint 写，引擎以子进程 `rgx --serve` 接入，stdio 上走 JSON 帧。

## 构建与运行

```sh
cargo build --release
```

需要本机有 `rgx.exe`：按顺序查找 `PYRENEAN_RGX` 环境变量、程序同目录、`%USERPROFILE%\.local\bin`、`PATH`。

```sh
pyrenean-lily.exe                          # 空界面，在左侧「添加文件夹」选目录
pyrenean-lily.exe E:/rgx-projects/rgx      # 直接把目录填进目标文件夹
pyrenean-lily.exe --query adapter E:/rgx-projects/rgx   # 启动即搜索
```

无 GPU 的机器：

```sh
set SLINT_BACKEND=winit-software
```

## 界面

三个窗口：主窗口（配置栏 + 一次输入 + 分组结果 + 状态栏）、帮助（F1）、关于。

- 单击命中行选中，双击用系统默认程序打开，右键有「用默认程序打开 / 在资源管理器中显示 / 复制路径」。
- 结果按文件分组，一级可折叠；容器内部的命中（路径含 `!`）带「容器」标签，打开的是外层文件。
- 二次筛选只按文件名过滤已有结果，不重新扫描。
- 深浅色跟随系统（`Palette.color-scheme`），没有应用内开关。

## 文档

- `docs/rgx-serve-protocol.md` —— 与引擎的 stdio 协议（分帧、错误、生命周期）。
- `docs/ui/v2/` —— 界面设计稿（HTML + tokens，唯一真源）。
- `.agents/adr/` —— 本项目的架构决策记录。
- `.agents/handoff/` —— 每一轮的交接说明。

## 许可

MIT OR Apache-2.0。界面框架 Slint 以 Royalty-free 2.0 授权使用，归属声明在「关于」窗口里。
