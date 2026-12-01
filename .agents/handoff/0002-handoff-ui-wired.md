# Handoff — pyrenean-lily · 第三轮：界面已接上引擎

写于 2026-12-01，界面按 `docs/ui/v2/` 落地并接通 `rgx --serve` 之后。设计阶段的记录见
`0001-handoff-design-locked.md`，引擎协议见 `docs/rgx-serve-protocol.md`（权威）。

## 0. 一句话现状

- `HEAD = 10b5bd2`，工作树干净；`cargo test`（6 个单元测试）与 `cargo clippy --all-targets` 都干净。
- 三屏全部实现：主窗口、关于（含 `AboutSlint`）、帮助（5 节，左侧导航切换）。
- 主窗口能真的搜：起 `rgx --serve`、按 end 帧分帧、按 `--json` 分组、可展开折叠、可按文件名二次筛选、
  场景多选取后缀并集、自定义场景能增改删、状态栏显示真实扫描速度。
- 深浅色只跟随系统（`Palette.color-scheme`），无应用内开关。

## 1. 代码地图

| 文件 | 职责 |
|---|---|
| `Cargo.toml` / `build.rs` | Slint 1.19 + serde_json + rfd（选目录）+ arboard（剪贴板） |
| `ui/tokens.slint` | 设计变量，深浅两套值，`dark` 绑 `Palette.color-scheme` |
| `ui/icons.slint` | 24×24 描边图标：一份 path 数据 + `Glyph` 组件 |
| `ui/app-state.slint` | `App` global：模型、状态、全部交互回调 |
| `ui/widgets.slint` | 按钮、输入框、标签、分隔线 |
| `ui/main.slint` | 主窗口（标题栏 / 输入栏 / 配置栏 / 结果区 / 状态栏 / 场景编辑层） |
| `ui/about.slint` `ui/help.slint` | 两个小窗 |
| `src/serve.rs` | 子进程 + 协议分帧（字节流里搜 end 帧）、stderr 排空、线程会话 |
| `src/results.rs` | `--json` 记录 → 按文件分组 → 摊平成 ListView 行；含 3 个单元测试 |
| `src/scenes.rs` | 场景默认值、后缀解析、并集去重；含 3 个单元测试 |
| `src/shell.rs` | 打开 / 资源管理器定位 / 剪贴板 / 选目录 |
| `src/app.rs` | 接线：状态机、60ms 抽帧定时器、全部回调 |
| `src/windows.rs` | 关于 / 帮助窗口的按需创建与复用 |

## 2. 实测过的东西（本机，`SLINT_BACKEND=winit-software`）

- 搜索 148 个文件 / 1047 处命中，展开后高亮、行号、计数徽标都对。
- 190k 处命中的查询（497 个文件）：不崩，进程 162 MB，列表仍走虚拟化。
- 关于窗口的 `AboutSlint`、帮助窗口 5 节内容、场景编辑层、空态 / 无命中 / 引擎出错三种状态都渲染正常。
- 浅色与深色两套变量都截图核对过（浅色是临时改 `tokens.slint` 的 `dark` 绑定量出来的，已还原）。

## 3. 没实测过的（新会话先验这些）

1. **真机鼠标交互**：单击选中、双击打开、右键菜单三项。代码走 Slint 的 `ContextMenuArea`
   （右键菜单是原生的，样式与设计稿的 HTML 弹层不完全一样）；`TouchArea` 与它的上下层关系
   没能用自动化验证——这个会话里 `SendKeys` / `PostMessage` 都注入不进窗口，焦点被系统挡住。
2. **中文输入法**：输入框是原生 `TextInput`，IME 候选窗位置没验证。
3. **GPU 后端**（默认 femtovg）：窗口能起，但内容截不到图（`PrintWindow` 拿不到 GL 表面），
   只用软件渲染确认过像素。
4. **深色/浅色随系统切换的实时性**：`Palette.color-scheme` 是 Slint 自己的监听，没在运行中切系统主题验证。

## 4. 已知取舍（不要当成 bug 重新发现）

- 结果行统一 28px 高（设计稿是文件 30 / 命中 26）：`ListView` 的滚动位置按等高算，混排会出现跳位。
- 标题栏用系统标题栏，设计稿里那条 40px 行是应用自己的抬头（品牌 + 帮助/关于），
  因此没做「右上角 150px 留给系统按钮」那套自绘。
- 进度条拿不到真实进度时是「扫过动画」，不编造百分比；扫描速度取自 `--json` 的 `summary` 记录，
  一次查询结束后才有值，所以搜索过程中不显示速度。
- 场景只在内存里，退出不保存（设计稿没要求持久化）。
- `--glob *.ext` 走 rgx 的 glob，不在场景里的文件不会打开；`*` 表示所有类型（不加 glob）。
- 命令行：`pyrenean-lily [--query 关键词] <文件夹>…`，位置参数自动填进目标文件夹。

## 5. 下一步（按价值排序）

1. 补上面 §3 的四项验证，特别是鼠标交互。
2. 帮助窗口的「178 种格式」这类随引擎版本变化的文案目前写死在 `about` 的 engine-label 里
   （实际是 `rgx --version` 第二行数出来的，149 种），帮助正文里没有数字，如需动态化再说。
3. 场景持久化（写到 `%APPDATA%`），以及「停止搜索」（协议无取消消息，只能 kill 进程重启）。
4. 容器命中目前每个成员单独一个文件行，若要按外层文件聚合成一组，需要在 `results.rs` 里再合并一层。
