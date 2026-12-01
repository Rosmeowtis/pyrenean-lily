# Handoff — pyrenean-lily（rgx 的桌面 GUI）

> **已被 `0001-handoff-design-locked.md` 取代**：现状与下一步以那份为准。本文继续有效的部分是第一轮的记录——§2 决策、§3 备选框架的实测对比、§4 已验证事实。

写于 2026-12-01。给下一个会话接手用：读完这一份应当知道**已经定了什么、为什么、现在文件在哪、下一步做什么**，不需要重读上一轮的讨论。

---

## 0. 一句话现状

技术栈已定 **Slint**，项目名 **pyrenean-lily**，位置 `E:\rgx-projects\pyrenean-lily`（独立仓库）。已有内容：`docs/rgx-serve-protocol.md`（17KB 协议规范）、`docs/ui/v2/`（**三窗口界面设计稿，已定稿**）。**界面代码还没写**。`E:\rgx-projects\rgx` 未做任何修改，工作树干净。

---

## 1. 目标

`rgx` 是一个 ripgrep 兼容的搜索 CLI，特点是能读进文件内部（PDF、Office、压缩包、3D 模型、数据库、邮件、媒体元数据……），输出同样是 `path:line:text`，退出码同样 0/1/2。目标是给它做一个原生桌面 GUI。

界面形态：**三个窗口**（主窗口 1280×800，见 §7）：

1. **主窗口** —— 左侧「配置」栏（目标文件夹 + 候选文件类型场景），右侧二次筛选栏 + 按文件分组的命中列表；顶部一次输入栏，底部状态栏。
2. **关于窗口** —— 版本信息、许可（`MIT OR Apache-2.0`）、Slint 归属（`AboutSlint`）。
3. **帮助窗口** —— rgx 搜索语法、文件类型与场景说明、正则入门与常用示例。

早先 rgy 式的「查询栏 / 结果列表 / 文件内预览」三栏模型已作废（那一版的线框稿已删除）。关键变化：**应用内不做文件预览**，双击命中直接用系统默认程序打开文件。

---

## 2. 已定决策（不要重新论证）

| 决策 | 结论 | 依据 |
|---|---|---|
| 是否引入 Web 引擎 | **排除** Tauri / Wry 一类 | 要纯原生、不要 WebView 依赖 |
| UI 框架 | **Slint 1.19** | 自带 CPU 渲染器（`renderer-software`），满足"无 GPU 必须可用" |
| 代码位置 | **独立仓库** `pyrenean-lily`，**不放进 rgx 树** | rgx 由他人维护，不能往里加东西 |
| 许可证 | **`MIT OR Apache-2.0`**（dual） | 与 Slint 兼容的最宽松开源组合；Slint 走 RF 2.0 时应用代码可用任意许可 |
| Slint 的许可路径 | **Royalty-free 2.0**，不用 GPL 选项 | GPL 会把 copyleft 带到整个二进制；RF 允许本仓库继续 MIT/Apache |
| 与引擎的边界 | **子进程 `rgx --serve`**（stdio 上的 JSON 行） | 不链 `rgx-core`、不做 FFI、不绑定版本，引擎和界面各自升级 |
| 运行前提 | 必须能在**无 GPU** 环境跑（软件渲染兜底）；**Windows 优先** | 用户明确要求 |

**许可证附带的一项硬义务**：Slint Royalty-free 2.0 第 2 条要求归属——满足其一即可：
(a) 在可从顶级菜单打开的 About 对话框里放 `AboutSlint` 组件；或
(b) 在公开下载页放 "Made with Slint" 徽章。
当前方案选 (a)：**关于窗口**里留了 `AboutSlint` 的位置（设计稿 W2 的「界面由 Slint 构建」块）。**这条不能省。**

---

## 3. 备选为什么没选（含实测数据）

| 方案 | 版本 | 许可 | 无 GPU 可用 | 结论 |
|---|---|---|---|---|
| egui / eframe | 0.37.0 | MIT OR Apache-2.0 | 需 GL 3 或 Vulkan/DX12(WARP)，框架不自动降级 | 代码量最小，但软件兜底不保证 |
| **Slint** | **1.19.1** | GPL-3.0-only OR Slint-Royalty-free-2.0 OR Slint-Software-3.0 | **自带 CPU 渲染器** | **选用** |
| gpui | 0.2.2 | Apache-2.0 | 只有 blade→Vulkan/Metal，无软件路径 | 直接出局 |
| cpui | 0.1.2 | Apache-2.0 | 全 CPU 光栅化，正是它的设计前提 | 技术上更贴题，但项目 2026-11-28 才创建、crates.io 累计 62 次下载、0.1.x 允许破坏性升级；作为**备选**保留 |

cpui 已经在本机验证过能编译（`cargo build -p cpui --example hello`，rustc 1.97.1，52.9 秒）。如果 Slint 的软件渲染或中文输入法实测不过关，可以切回去——因为界面层很薄、数据通道是子进程协议，换栈成本被压在一个 crate 里。

---

## 4. 已验证的事实（可复现，不必再查）

### rgx 本身

- 本机装有 `rgx 0.1.11`：`%USERPROFILE%\.local\bin\rgx.exe`，`--version` 会列出 178 个格式。
- `--json` 输出是 **JSON Lines**，与 ripgrep 同形，三段记录：
  - `{"type":"begin","data":{"path":{"text":"..."}}}`
  - `{"type":"match","data":{"path":{"text":"E:/.../lib.rs"},"lines":{"text":"//! - Adapters are ...\r\n"},"line_number":9,"absolute_offset":272,"submatches":[{"match":{"text":"Adapter"},"start":6,"end":13}]}}`
  - `{"type":"end",...,"stats":...}`（含 `binary_offset`）
- `--serve` 是**长驻查询守护进程**：stdin 每行一个 JSON 字符串数组（一条查询的 argv），stdout 回 `begin` 帧 + 查询原始输出字节 + `end` 帧；**没有取消消息**，取消只能杀进程重开；客户端关 stdin 即 EOF 退出。
  → 客户端实现**以 `docs/rgx-serve-protocol.md` 为准**（17KB，已成文，覆盖分帧、错误、生命周期、完整示例）。
- rgx 仓库的硬纪律（**仅当我们再往 rgx 里写代码时才相关**）：每个 `.rs` 首行必须是 `// SPDX-License-Identifier: Apache-2.0`；`crates/` 下每个 crate 的 `license` 字段必须逐字等于 `license = "Apache-2.0"`（`tests/crate_licence.rs` 审计）；有源码的目录必须有 `EGM.md` 契约并被 `CONTRACTS.index` 收录。**这正是当初把 GPL crate 放进去会打挂 gate 的原因；现在项目已独立，这条不再约束我们。**

### Slint

- 版本 1.19.1，MSRV 1.95，edition 2024。
- 许可表达式：`GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`。
- RF 2.0 的边界（原文要点）：只授权用于 Desktop / Mobile / Web **Application**；不得单独分发 Slint 本身；不得用于嵌入式系统；不得让应用暴露 Slint 的 API；不得移除许可声明；**必须做第 2 条的归属**。
- 内置控件够用：`ListView`（虚拟列表）、`LineEdit`、`ScrollView`、`CheckBox`、`AboutSlint`、`HorizontalLayout/VerticalLayout`；`horizontal-stretch` 做比例分栏；**没有内置可拖动分隔条**，不要自造 splitter；**没有 TreeView**（结果区要自己扁平化，见 §7）。

### 本机环境

- `rustc 1.97.1`；cargo 被 `~/.cargo/config.toml` 指向 **rsproxy.cn** 镜像（会偶发 504，**重试即可**，不要在构建失败时改仓库配置）。
- `github.com` 直连超时：git / curl / GitHub API 走 `HTTPS_PROXY=http://127.0.0.1:7897`。crates.io API 需要带 `User-Agent`（否则返回空）。

---

## 5. 现有文件状态

```
E:\rgx-projects\
├── rgx\                           ← 别人维护的引擎仓库，未改动，git status 干净
└── pyrenean-lily\                 ← 我们的项目（独立仓库）
    ├── Cargo.toml                 ← name/version 0.1.0、edition 2024、[dependencies] 还是空的
    ├── src\main.rs                ← 仅 println!("Hello, world!")
    ├── docs\rgx-serve-protocol.md ← 17KB，rgx --serve 的权威客户端规范
    └── docs\ui\v2\                ← 三窗口界面设计稿（已定稿，见 §7）
        ├── tokens.css             ← 设计变量：颜色 / 字号 / 间距 / 圆角 / 阴影 / 动效
        ├── app.css                ← 窗口外壳、按钮、输入框、小窗口对话框
        ├── main.html              ← W1 主窗口，7 个状态（有结果 / 未搜索 / 搜索中 / 二次筛选 / 右键菜单 / 编辑场景 / 出错）
        ├── about.html             ← W2 关于窗口
        └── help.html              ← W3 帮助窗口
```

说明：上一轮曾在 `rgx/crates/rgx-gui` 写过 3 个草稿文件（Cargo.toml、build.rs、ui/app.slint），按"不要放进 rgx"的要求已删除，rgx 树恢复干净。

---

## 6. 下一步（建议顺序）

1. **照设计稿写 Slint**（设计稿已完成，见 §7）：`pyrenean-lily/Cargo.toml` 加依赖 `slint = "1.19"`、`serde_json = "1"`、`[build-dependencies] slint-build = "1.19"`；补 `license = "MIT OR Apache-2.0"`、`readme`、`repository`、`description`。
2. 加 `build.rs`（`slint_build::compile("ui/app.slint")`）和 `ui/*.slint`：主窗口、关于窗口、帮助窗口（三个 `export component`，各自 `Window`）。
3. `src/main.rs`：按 `docs/rgx-serve-protocol.md` 实现长驻 `rgx --serve` 客户端。查询串行；新查询 = 杀掉旧进程重开（协议没有取消消息）。跨线程回 UI 用 `std::sync::mpsc` + `slint::Timer` 定时（60ms）抽取入模型，避免 `Rc`/`Send` 的坑。
4. 结果区按文件分组：模型里存扁平化的「可见行」数组（文件头行 / 命中行），展开折叠 = 重建数组，`ListView` 只渲染屏幕内的行。
5. 交互与系统集成：双击命中 → 默认程序打开（Windows `cmd /c start "" <path>` 或 `ShellExecuteW`）；右键菜单三项（打开 / 在资源管理器中显示 / 复制路径）；添加文件夹用 Slint 之外的系统对话框（如 `rfd`，需评估依赖）。
6. 验收：10 万行虚拟列表滚动、中文输入法在输入框可用、`SLINT_BACKEND=winit-software` 能起窗口、命中行内高亮、二次筛选即时生效。
7. `git add` + commit（工作区 `~/.dsh/AGENTS.md` 要求每轮改动一个 commit；子代理必须显式指定 provider + model）。

---

## 7. 界面设计（已定稿：`docs/ui/v2/`）

设计稿是静态 HTML，浏览器打开 `main.html` 就能看：顶栏「帮助 / 关于」可跳到另外两屏，`main.html?state=...` 切状态。风格是**专业科技**（冷灰蓝、信息密度高、数字用等宽），所有颜色 / 字号 / 圆角都来自 `tokens.css`。

### W1 主窗口（1280×800，可缩放）

| 区 | 内容 | 要点 |
|---|---|---|
| 标题栏 40px | 应用名 + `rgx 桌面搜索`；右侧「帮助 F1」「关于」 | Windows 的窗口按钮由系统画在右上角 138×32，标题栏右侧留 150px 空位 |
| 一次输入栏 | 输入框（按**文件内容**搜索）+「普通 / 正则」模式切换 + 「搜索」按钮 | 模式切换贴在输入框右端；回车即搜；模式切换不清空输入 |
| 配置栏 324px（左，可滚动） | **① 目标文件夹**：已添加目录列表（每行可移除）+「添加文件夹」；**② 候选文件类型**：场景卡片（Office / 编程 / 自定义），卡片内是后缀标签；自定义场景的卡片右侧有**编辑（铅笔）**和**删除（垃圾桶）**两个按钮，内置场景没有；「添加自定义场景」；底部 sticky 汇总「已选 N 个场景 · 合并去重后 M 种后缀」 | 只搜索已添加的文件夹及其子文件夹；场景可多选，选中后按后缀**取并集去重**；不在场景里的文件直接跳过；删除自定义场景立即生效（内置场景不可删） |
| 二次筛选栏 44px（右） | 按**文件名**筛选的输入框 + 结果计数 +「全部展开」「全部折叠」 | 只在已搜出的一级结果里过滤，不重新扫描磁盘；空态 / 出错时整行隐藏 |
| 结果列表（右，可滚动） | **二级可折叠列表**：一级 = 文件绝对路径（目录暗、文件名亮）+ 命中数徽标，容器命中另有「容器 · docx」标签；二级 = 命中行（等宽字体、行号右对齐、关键词琥珀色强调） | 交互见下 |
| 状态栏 28px | 左：进度条 + 命中文件数 + 扫描速度（MB/s）<br>右：rgx 状态 | 正常 = 绿点 + `rgx 0.1.11 · 178 种格式`；异常 = 红点 + **红色报错原文**。搜索中进度条走主色脉动，完成后整条绿色 |
| 场景编辑框（弹层） | 场景名称 + 筛选条件（后缀，逗号或空格分隔）+ 取消 / 保存场景 | 从「添加自定义场景」或场景卡片上的铅笔打开；`*` 表示所有类型 |

**结果项的三种操作（必须都实现）**：

- **单击** —— 选中该命中：整行主色浅染 + 左侧 2px 主色条；同时该行内的关键词换成**更深一档的琥珀色**。两处高亮**必须不同色**（底座是蓝，关键词是琥珀），这是区分「你选了哪行」和「为什么这行命中」的唯一手段。
- **双击**（行内任意位置，文件名部分和命中行部分都算）—— 用**系统默认程序**打开对应文件。
- **右键** —— 上下文菜单，三项：用默认程序打开 / 在资源管理器中显示 / 复制路径。

### W2 关于窗口（560×520）

图标 + 名称 + 版本徽标；六行元信息：引擎（rgx 0.1.11 · 子进程）、界面（Slint 1.19.1）、协议（rgx-serve v1 · stdio JSON Lines）、构建（日期 · rustc · 目标三元组）、许可（MIT OR Apache-2.0）、版权。下面一块 **Slint 归属**（`AboutSlint` 的落点，许可义务，不能省），再下面三个链接（帮助 / rgx 协议文档 / 第三方许可）和「复制版本信息」「关闭」。

### W3 帮助窗口（980×700）

左侧导航（快速上手 / 搜索语法 / 文件类型与场景 / 正则入门 / 常用示例），右侧滚动文档：二次筛选、容器命中 `file!member`、场景合并去重规则、正则元字符表（`.` `\d` `\w` `[abc]` `*` `+` `?` `{2,4}` `^` `$` `( )` `|` `\b`）、常用示例（邮箱 / 日期 / TODO / 空行 / 中文 / 合同编号 / 金额）。

### 主窗口的状态（设计稿里都有，对应真实数据流）

`default` 有结果（含一条选中命中）· `empty` 尚未搜索（空态三步引导）· `searching` 搜索中（扫描行 + 脉动进度条）· `filter` 二次筛选（只剩匹配文件名）· `menu` 右键菜单 · `scene` 编辑场景（弹层）· `error` rgx 启动失败（红色报错原文 + 重新检测）。

### 主题：浅色 / 深色，跟随系统

三个窗口都**跟随系统设置**，应用内不做主题开关。`tokens.css` 里两组变量：`:root` 是浅色，`@media (prefers-color-scheme: dark)` 是深色，页面里没有写死的颜色（换主题只改这一个文件）。深色下「选中行」和「关键词强调」仍然是两种颜色：选中行用主色浅染 + 左侧主色条，关键词用更亮一档的琥珀底配深色字。

### 落地到 Slint 时注意

- 主题：先确认 Slint 1.19 是否自带 `Palette` / `color-scheme`（有就直接用）；没有就按 `tokens.css` 的两组值写两套 palette，用 `AppsUseLightTheme`（`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`）判断，并监听它的变化。

- 结果区是**二级可折叠树**，Slint 没有 TreeView：一个 `ListView` 放「扁平化的可见行」，行模型用 `struct Row { kind, path, line, text, count, expanded, selected }`，展开折叠 = 重建数组。10 万行仍只渲染屏幕内的行。
- 关键词高亮在 Slint 里靠 `Text` 的多个片段或 `styled-text` 拼，不能在单段字符串里加标记；选中态的强调色要跟着 `selected` 变。
- 右键菜单用 `PopupWindow` 或自绘浮层；文件夹选择要走系统对话框；复制路径用 `arboard` 或 `clipboard-win`（依赖要过一遍）。
- 字体：正文 `"Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI"`；路径与命中行 `"Cascadia Mono", Consolas`；正文 13px、行高 22–26px、圆角 6–8px。
- 扫描速度 / 进度：serve 协议的 `stats` 里有没有这些数要先对着协议确认；没有就只能按已读字节数估算，达不到就做成「已收 N 处命中」的不确定进度条。

---

## 8. 未决与风险

- **Slint 软件渲染待实测**：默认后端是 femtovg（OpenGL），无 GL 时用 `SLINT_BACKEND=winit-software` 起窗口这件事要真跑一次才算数。
- **中文输入法**：查询栏用 `LineEdit`，IME 在 Slint 里支持但要实测（候选窗位置、上屏）。
- **构建网络**：首次拉 Slint 依赖树较大，rsproxy 偶发 504，重试；不要改用户的 cargo 配置。
- **备选栈**：cpui（见 §3），切换点只在 UI crate 内部。
- **进度与扫描速度的数据来源**：协议是否提供实时统计未确认（见 §7 最后一条）。
- **停止搜索**：协议没有取消消息，只能杀进程重开；设计稿这一版没有「停止」按钮，要不要加待定。
- **多标签页（多查询并存）**：v1 不做。
- **帮助窗口的内容版本**：178 种格式、语法表是否随 rgx 版本动态生成，还是随应用发布静态带上，待定。
