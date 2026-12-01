# Handoff — pyrenean-lily（rgx 的桌面 GUI）· 第二轮：设计已定稿

写于 2026-12-01，设计稿验收之后。给新会话：**读完这一份就能开工**。`0000-handoff-start.md` 保留作为第一轮的记录（备选框架的实测对比、rgx 的几个硬事实），现状和下一步都以本文为准。

---

## 0. 一句话现状

- 技术栈 **Slint 1.19**；项目 **pyrenean-lily**，独立仓库 `E:\rgx-projects\pyrenean-lily`，`HEAD = 8986296`，工作树干净。
- **界面设计稿已定稿**：`docs/ui/v2/`（主窗口 / 关于 / 帮助三屏 + `tokens.css` + `app.css`），浅色深色都跟随系统，已用设计工作台逐屏验收（0 问题，只剩右键菜单和弹层遮住内容——弹出层本身如此，用户明确说不用管）。
- **Rust 侧还是空壳**：`Cargo.toml` 只有包元数据、`[dependencies]` 为空；`src/main.rs` 只有 `println!("Hello, world!")`。**下一步就是照设计稿写 Slint 界面、接 `rgx --serve`**。
- `E:\rgx-projects\rgx`（引擎仓库，别人维护）未做任何改动。

---

## 1. 目标

给 `rgx` 做一个原生 Windows 桌面 GUI。rgx 是 ripgrep 兼容的搜索 CLI，特点是能读进文件内部（PDF、Office、压缩包、邮件、数据库……），输出仍是 `path:line:text`，退出码仍约定 0/1/2。

界面是**三个窗口**：

1. **主窗口**（1280×800，可缩放）—— 左侧配置栏（目标文件夹 + 候选文件类型场景）、顶部一次输入栏、右侧二次筛选栏 + 按文件分组的命中列表、底部状态栏。
2. **关于窗口** —— 版本、引擎/界面/协议/构建/许可/版权，以及 Slint 归属块（`AboutSlint`，许可义务）。
3. **帮助窗口** —— rgx 搜索语法、文件类型与场景、正则入门、常用示例。

关键取舍：**应用内不做文件预览**。双击命中用系统默认程序打开文件，右键菜单给「打开 / 在资源管理器中显示 / 复制路径」。

---

## 2. 已定决策（不要重新论证；理由与实测数据见 `0000` §2–§3）

本轮的设计决策另有 ADR 记述：`.agents/adr/0001-window-model.md`（三窗口、不做预览）、`0002-grouped-results.md`（分组两级列表、两种高亮色）、`0003-file-type-scenes.md`（场景与去重）、`0004-design-tokens.md`（一套变量、跟随系统）、`0005-design-artifacts.md`（设计稿是 HTML）。

| 决策 | 结论 |
|---|---|
| UI 框架 | **Slint 1.19**（1.19.1 已实测；自带 `renderer-software`，满足"无 GPU 必须可用"） |
| 是否用 WebView | **不用**（排除 Tauri / Wry） |
| 与引擎的边界 | **子进程 `rgx --serve`**，stdio 上的 JSON 帧；不链 `rgx-core`、不做 FFI |
| 代码位置 | 独立仓库 `pyrenean-lily`，**不往 rgx 树里加东西** |
| 许可 | 本仓库 `MIT OR Apache-2.0`；Slint 走 **Royalty-free 2.0**，因此**关于窗口必须放 `AboutSlint`**（RF 2.0 第 2 条硬义务，不能省） |
| 平台 | Windows 优先；无 GPU 环境必须能跑（`SLINT_BACKEND=winit-software`） |

Slint 已知限制：没有 TreeView（结果区自己扁平化）、没有可拖动分隔条（不要造 splitter）、有 `ListView`（虚拟化）、`LineEdit`、`ScrollView`、`CheckBox`、`AboutSlint`。

---

## 3. 与引擎的接口（照 `docs/rgx-serve-protocol.md` 实现，**不要自己发明**）

- **启动**：`rgx --serve`，先读一行 `{"rgx":"ready","tag":"<16 位十六进制>","pid":N}`，记下 `tag`；后续每一帧都要校验 `tag`。
- **请求**：stdin 每行一个 JSON 字符串数组 = 一条查询的完整 argv（`["--json","adapter","E:/rgx-projects/rgx"]`）。**路径一律给绝对路径**（cwd 是服务器进程的），不要依赖 `.rgxrc`。
- **应答**（一条查询）：
  - `begin` 帧 —— `{"rgx":"begin","seq":N,"tag":"…"}`，独占一行，以 `\n` 结尾；
  - **正文** —— 查询原样写往 stdout 的字节；可能是非 UTF-8，且**不保证以换行结尾**；
  - `end` 帧 —— `{"rgx":"end","seq":N,"tag":"…","status":0|1|2,"matched":bool[,"error":"…"]}`。
- **分帧**：不要按行切。在字节流里找 `{"rgx":"end","seq":N,"tag":"TAG"` 这个子串，正文 = `begin` 行之后到子串起点之间的字节。`--json` 正文里也有 `"type":"begin"/"end"` 的记录，**按 `rgx` 键判断，不是按 `begin` 这个词**。
- **正文一律用 `--json`**：ripgrep 兼容的 JSON Lines（`begin` / `match` / `context` / `end` / `summary`），字段见 `rgx/MANUAL.md` §9；`match` 记录里有 `path.text`、`line_number`、`lines.text`、`submatches[].{match.text,start,end}`，rgx 另加 `adapter` 字段、路径统一用 `/`。**要按文件分组、按行取子串高亮，只能用这个。**
- **`status`**：0 = 有命中、1 = 无命中、2 = 出错。**`--files` 是例外（恒为 1）**，列表类查询看正文判断。
- **必须同时排空 stderr**：`--type-add` 警告、pack store 构建报告等都写 stderr，不读会把管道写满，表现为"查询卡死"。收进日志缓冲即可，别当协议。
- **没有取消消息**：停止 = 杀进程重启，`seq` 从 1 重来。
- 发一条收一条（或靠 `seq` 关联），不要 `-0`，不要发交互式 flag（`--pick`）。

---

## 4. 设计稿：`docs/ui/v2/`（唯一真源，别另画）

| 文件 | 用途 |
|---|---|
| `tokens.css` | 颜色 / 字号 / 间距 / 圆角 / 阴影 / 动效，**浅色在 `:root`、深色在 `@media (prefers-color-scheme: dark)`** |
| `app.css` | 窗口外壳、按钮、输入框、小窗口对话框 |
| `main.html` | 主窗口，7 个状态：`default` 有结果 / `empty` 未搜索 / `searching` 搜索中 / `filter` 二次筛选 / `menu` 右键菜单 / `scene` 编辑场景 / `error` rgx 异常（`main.html?state=…` 切状态看） |
| `about.html` | 关于窗口（560×520 的小窗） |
| `help.html` | 帮助窗口（980×700 的小窗） |
| `page-settings.json` | 设计工作台的画布设置，不用管、别删 |

**主窗口分区与尺寸常量**（Slint 里照抄成常量）：标题栏 40px（Windows 的窗口按钮由系统画在右上角 138×32，标题栏右侧留 150px 空位）→ 一次输入栏（输入框 + 普通/正则切换 + 搜索按钮）→ 主体两栏：左侧配置栏 **324px**（可滚动）+ 右侧（二次筛选栏 44px + 结果列表）→ 状态栏 **28px**。

- **配置栏**：① 目标文件夹（列表 + 移除 + 添加文件夹；只搜索这些目录及其子文件夹）；② 候选文件类型，三个场景卡片（Office / 编程 / 自定义），每个卡片列出后缀标签；自定义场景卡片右侧有**编辑（铅笔）+ 删除（垃圾桶）**两个按钮，内置场景没有；「添加自定义场景」；底部 **sticky 汇总行**「已选 N 个场景 · 合并去重后 M 种后缀」。场景多选，选中的场景按后缀**取并集去重**。
- **二次筛选栏**：按**文件名**过滤已有一级结果（不重新扫描），旁边「全部展开」「全部折叠」；空态 / 出错时整行隐藏。
- **结果列表**：**二级可折叠**。一级 = 文件绝对路径（目录暗、文件名亮）+ 命中数徽标，容器命中（路径含 `!`）另有「容器 · docx」标签；二级 = 命中行（等宽字体、行号右对齐、关键词用琥珀底 `<mark>` 强调）。
- **结果项三种操作（都必须做，不能只做一种）**：
  1. **单击** → 选中该行：整行主色浅染 + 左侧 2px 主色条，同时该行关键词换成**更深一档的琥珀色**。两处高亮**必须不同色**。
  2. **双击**（行内任意位置，文件名部分和命中行部分都算）→ 用**系统默认程序**打开文件。
  3. **右键** → 上下文菜单三项：用默认程序打开 / 在资源管理器中显示 / 复制路径。
- **状态栏**：左 = 进度条 + 命中文件数 + 扫描速度（MB/s）；右 = rgx 状态（正常 = 绿点 + `rgx 0.1.11 · 178 种格式`；异常 = 红点 + **红色报错原文**）。
- **主题**：只跟随系统，不做应用内开关。颜色全部来自 `tokens.css` 两组变量，页面里没有写死的色值——Slint 建议把两组值写成 `ui/tokens.slint` 的常量，不要手写魔法值。
- 字体：正文 `"Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI"`；路径与命中行 `"Cascadia Mono", Consolas`；正文 13px、行高 22–26px、圆角 6–8px。

---

## 5. 下一步（建议顺序；每步都能单独收尾并 commit）

1. **包元数据 + 依赖**：`Cargo.toml` 加 `license = "MIT OR Apache-2.0"`、`description`、`readme`、`repository`；依赖 `slint = "1.19"`、`serde_json = "1"`，`[build-dependencies] slint-build = "1.19"`。
2. **起窗口**：`build.rs`（`slint_build::compile("ui/main.slint")`）+ `ui/tokens.slint`（颜色常量）+ `ui/main.slint`，先用**假数据**把 §4 的分区摆出来，确认 1280×800 下的比例和字号。
3. **结果区**：扁平化「可见行」模型（`kind: File|Hit`、`path`、`line`、`text`、`submatch` 位置、`expanded`、`selected`、`count`）+ 一个 `ListView`；展开折叠 = 重建数组；10 万行只渲染屏幕内的行。关键词高亮用拆段 `Text` 或 `styled-text`，选中态换色。
4. **配置栏**：文件夹列表模型；场景模型（内置两组 + 自定义增删改，弹层用 `PopupWindow` 或自绘）；合并去重摘要实时算。
5. **serve 客户端**：后台线程起进程、按 §3 分帧，`std::sync::mpsc` 回主线程，`slint::Timer`（60ms）抽帧入模型；二次筛选在前端过滤。
6. **系统集成**：双击打开（Windows `cmd /c start "" <path>` 或 `ShellExecuteW`）、右键菜单、复制路径（依赖要过一遍许可）、添加文件夹走系统对话框（如 `rfd`，需评估）。
7. **关于 / 帮助窗口**：关于窗口放 `AboutSlint` + 元信息 + 许可；帮助窗口是静态内容，照 `help.html` 的文案。
8. **主题跟随系统**：先确认 Slint 1.19 有没有 `Palette` / `color-scheme`（有就直接用），没有就按 `tokens.css` 两套值 + `AppsUseLightTheme`（`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`）判断并监听。
9. **验收 + commit**（见 §6）。

工作区纪律（`~/.dsh/AGENTS.md`）：每完成一轮改动提交一次；commit message 参照现有 `docs: …` 风格。

---

## 6. 验收清单

- [ ] 10 万条命中滚动不卡（`ListView` 虚拟化生效）
- [ ] 中文输入法在输入框可用（候选窗位置正确、能上屏）
- [ ] `SLINT_BACKEND=winit-software` 能起窗口（无 GPU 兜底）
- [ ] 单击选中：整行浅染 + 关键词换色，两种颜色分明；双击能用默认程序打开；右键菜单三项都对
- [ ] 容器命中（路径含 `!`）正常展示，双击打开的是外层文件
- [ ] 场景多选取并集去重，摘要数字正确；自定义场景能增、能改、能删
- [ ] 二次筛选只过滤、不重新扫描
- [ ] 浅色 / 深色跟随系统切换即时生效
- [ ] 关于窗口里有 `AboutSlint`；帮助窗口三部分内容齐

---

## 7. 未决 / 风险

- **进度条与扫描速度的数据来源**：`--serve` 协议的帧里有没有实时统计还没确认。拿不到就退成「不确定进度 + 已收 N 处命中」，别伪造数字。
- **停止按钮**：协议没有取消消息，停止 = 杀进程重启；设计稿这一版没有停止按钮，要不要加待定。
- **帮助内容版本**：178 种格式、语法表是随 rgx 版本动态生成，还是随应用静态带上，待定。
- **Slint 未实测项**：软件渲染、中文 IME、`ListView` 里行内富文本高亮的性能。
- **新增依赖要过许可与体积**：`rfd`（文件夹对话框）、`arboard` / `clipboard-win`（复制路径）。
- **构建网络**：cargo 走 rsproxy.cn 镜像（偶发 504，重试即可，**不要改用户的 cargo 配置**）；github.com 直连超时会超时，git / API 走 `HTTPS_PROXY=http://127.0.0.1:7897`。
- **多标签页 / 深色以外主题**：v1 不做。

---

## 8. 新会话的起手动作

1. 读 `docs/ui/v2/main.html`（结构就照它）+ `docs/ui/v2/tokens.css`（颜色/字号就照它）——**设计稿是 HTML，只是设计，不是能直接用的源码**。
2. 读 `docs/rgx-serve-protocol.md` 的 §1–§4 和 §7（分帧、客户端要点），这是接引擎的唯一权威。
3. 本机有 `rgx 0.1.11`（`%USERPROFILE%\.local\bin\rgx.exe`）：先手动跑一次 `rgx --serve`，敲一行 `["--json","needle","E:/rgx-projects/rgx"]` 看真实帧，再写客户端。
4. 从 §5 第 1 步开始，每步一个 commit。
