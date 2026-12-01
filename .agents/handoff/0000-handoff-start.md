# Handoff — pyrenean-lily（rgx 的桌面 GUI）

写于 2026-12-01。给下一个会话接手用：读完这一份应当知道**已经定了什么、为什么、现在文件在哪、下一步做什么**，不需要重读上一轮的讨论。

---

## 0. 一句话现状

技术栈已定 **Slint**，项目名 **pyrenean-lily**，位置 `E:\rgx-projects\pyrenean-lily`（独立仓库，`git init` 过、`main` 尚无任何提交）。目录里目前只有脚手架空壳和一份 `rgx --serve` 协议规范文档，**界面代码、窗口设计稿都还没写**。`E:\rgx-projects\rgx` 未做任何修改，工作树干净。

---

## 1. 目标

`rgx` 是一个 ripgrep 兼容的搜索 CLI，特点是能读进文件内部（PDF、Office、压缩包、3D 模型、数据库、邮件、媒体元数据……），输出同样是 `path:line:text`，退出码同样 0/1/2。目标是给它做一个原生桌面 GUI。

界面形态沿用 rgy（同引擎的索引式搜索应用）的三栏模型：

1. **查询栏** —— 模式 + 路径 + 执行
2. **结果列表** —— 主要显示 `path:line:text` 形式的命中
3. **文件内命中预览** —— 选中某条命中后，看它所在的文件

原始计划里还有一步**前端设计**（确定需要几个窗口、几个标签页、每个界面长什么样），这一步**尚未产出**。当时的建议是：用**单个自包含 HTML 线框稿**（浏览器打开、几屏并排、假数据）+ 一页 IA 清单，不要上 Figma。这条建议仍然有效。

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
当前方案选 (a)：界面里有一个 About 入口，里面放 `AboutSlint`。**这条不能省。**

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
- 内置控件够用：`ListView`（虚拟列表）、`LineEdit`、`ScrollView`、`AboutSlint`、`HorizontalLayout/VerticalLayout`；`horizontal-stretch` 做比例分栏；**没有内置可拖动分隔条**，不要自造 splitter。

### 本机环境

- `rustc 1.97.1`；cargo 被 `~/.cargo/config.toml` 指向 **rsproxy.cn** 镜像（会偶发 504，**重试即可**，不要在构建失败时改仓库配置）。
- `github.com` 直连超时：git / curl / GitHub API 走 `HTTPS_PROXY=http://127.0.0.1:7897`。crates.io API 需要带 `User-Agent`（否则返回空）。

---

## 5. 现有文件状态

```
E:\rgx-projects\
├── handoff.md                     ← 本文件
├── rgx\                           ← 别人维护的引擎仓库，未改动，git status 干净
└── pyrenean-lily\                 ← 我们的项目，git init 过，main 无提交、无 remote
    ├── Cargo.toml                 ← name/version 0.1.0、edition 2024、[dependencies] 还是空的
    ├── src\main.rs                ← 仅 println!("Hello, world!")
    ├── docs\rgx-serve-protocol.md ← 17KB，rgx --serve 的权威客户端规范
    └── .gitignore                 ← /target
```

说明：上一轮曾在 `rgx/crates/rgx-gui` 写过 3 个草稿文件（Cargo.toml、build.rs、ui/app.slint），按"不要放进 rgx"的要求已删除，rgx 树恢复干净。

---

## 6. 下一步（建议顺序）

1. **前端设计产物**（尚未做）：一页 IA 清单 + 一个自包含 HTML 线框稿。建议覆盖三屏：主窗口（空态）/ 搜索中（结果流入）/ 选中命中（预览展开），外加 About 模态。先给你过一遍再写 Slint。
2. `pyrenean-lily/Cargo.toml` 加依赖：`slint = "1.19"`、`serde_json = "1"`、`[build-dependencies] slint-build = "1.19"`；补 `license = "MIT OR Apache-2.0"`、`readme`、`repository`、`description`。
3. 加 `build.rs`（`slint_build::compile("ui/app.slint")`）和 `ui/app.slint`（按 §7 草案）。
4. `src/main.rs`：窗口 + 模型 + 按 `docs/rgx-serve-protocol.md` 实现长驻 `rgx --serve` 客户端。查询串行；新查询 = 杀掉旧进程重开（协议没有取消消息）。跨线程回 UI 用 `std::sync::mpsc` + `slint::Timer` 定时（60ms）抽取入模型，避免 `Rc`/`Send` 的坑。
5. 验收四件事：10 万行虚拟列表滚动、中文输入法在查询栏可用、`SLINT_BACKEND=winit-software` 能起窗口、命中片段行内高亮。
6. `git add` + 首个 commit（工作区 `~/.dsh/AGENTS.md` 要求每轮改动一个 commit；子代理必须显式指定 provider + model）。

---

## 7. 界面草案（草稿文件已删，设计保留在这里）

布局（`VerticalLayout`）：

```
┌──────────────────────────────────────────────────────────────┐
│ [pattern            ] [path            ] [Search] [About]     │  查询栏
├───────────────────────────────┬──────────────────────────────┤
│ path:line: text               │ 预览标题（路径 + 行号）        │
│ path:line: text   ← 选中行     │ >   12  //! - Adapters ...    │  结果 3 : 预览 4
│ path:line: text               │     13  ...                   │
├───────────────────────────────┴──────────────────────────────┤
│ status：搜索中… / 命中 1234 条 / 无命中 / 出错信息             │  状态栏 24px
└──────────────────────────────────────────────────────────────┘
```

要点：

- 结果行文案直接是 `"{path}:{line}: {text}"`（与 CLI 输出同形），`font-family: "Consolas"`、13px、**固定行高 22px**、`overflow: elide`、选中底色 `#dbeafe`。
- `ListView` 只构建屏幕内的行，模型可放整块磁盘的命中。
- 窗口属性：`hits: [Hit]`、`query`、`scope`（默认 `"."`）、`status`、`preview-title`、`preview-text`、`show-about`、`selected`；`Hit { path: string, line: int, text: string }`。
- 回调：`run(string, string)`（模式 + 路径）、`selected(int)`。
- 预览逻辑：读文件前 ~512 KiB，取命中行 ±25 行，逐行加行号，命中行前面标 `>`；若 `path` 含 `!`（`container!member`，命中在容器内部），显示"容器成员暂不预览原始字节"而不是报错。
- 分栏比例 `horizontal-stretch: 3 / 4`（Slint 没有可拖动分隔条，先不做）。
- About 覆盖层里放 `AboutSlint`（许可义务）+ 一行说明：rgx 与界面 Apache-2.0，Slint 以 RF 2.0 使用。
- 界面文案目前草案是**英文**（rgx 仓库要求英文散文；本项目已独立，可自由选，想换中文是一处改动）。

---

## 8. 未决与风险

- **Slint 软件渲染待实测**：默认后端是 femtovg（OpenGL），无 GL 时用 `SLINT_BACKEND=winit-software` 起窗口这件事要真跑一次才算数。
- **中文输入法**：查询栏用 `LineEdit`，IME 在 Slint 里支持但要实测（候选窗位置、上屏）。
- **构建网络**：首次拉 Slint 依赖树较大，rsproxy 偶发 504，重试；不要改用户的 cargo 配置。
- **备选栈**：cpui（见 §3），切换点只在 UI crate 内部。
- **设计未定项**：是否需要多标签页（多查询并存）、设置窗口、图标与主题、结果按文件分组还是按行平铺（当前是按行平铺）。
