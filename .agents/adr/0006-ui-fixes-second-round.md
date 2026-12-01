# 0006 — 第二轮界面与功能修复：图标对齐 / 模式开关 / 单项展开 / 打开路径

- **Status:** accepted
- **Date:** 2026-12-02

## Context

第三轮把界面接上引擎后，真机复验发现四类问题（图 1、图 2 的标注框）。逐项定位到代码后确认：前三项都是"实现与设计意图的偏差"，
第四项是平台调用用错了参数格式。已测试正常的鼠标交互、中文输入法、深浅色跟随系统不在本轮范围内。

四项的根因与证据如下，**均已定位到具体代码，不是猜测**。

### 1. 图标比文字高一截（主窗口 / 帮助 / 关于）

证据（按用户截图逐像素量）：

| 位置 | 行带 | 图标墨迹 | 文字墨迹 |
|---|---|---|---|
| 主窗口抬头（40px） | y 31–71 | mark 17px：y 33–45（贴着行顶） | pyrenean-lily 13px：y 49–58（行内居中） |
| 结果行（28px） | y 126–153 | 文件图标 14px：y 127–138（贴着行顶） | 路径文本：y 134–144（行内居中） |

根因：**Slint 布局的 cross-axis 对齐默认是 `stretch`**（`i-slint-compiler-1.19.1/passes/lower_layout.rs:1560`
的报错文案写着 "the default is 'stretch'"）。在 `HorizontalLayout` 里：

- `Text` 的 max-height 是无穷大 → 被撑满整行，再由自身的 `vertical-alignment: center` 把墨迹居中；
- `Glyph` 是固定 `size × size` 的 `Path`（`ui/icons.slint:21-36`）→ 撑不满，被 clamp 回自身尺寸并**摆在行首**（顶部）。

于是文字居中、图标顶到行首，两者差的就是行高与图标尺寸之差的一半。凡是"图标 + 文字"同在一条布局里的地方都中招：
`ui/main.slint:18`（抬头）、`ui/main.slint:173/467/524`、`ui/widgets.slint:106`（输入框）、`ui/about.slint:55`、
`ui/help.slint:241`；另有两处不在布局里、按 (0,0) 摆放的也偏：
`ui/widgets.slint:67`（IconBtn 里的图标）、`ui/main.slint:658`（结果行箭头）。这就是"帮助窗口和关于窗口同样的问题"。

### 2. 普通/正则 开关状态不明显、尺寸与输入框不一致

`ui/main.slint:160-196`：外框 25px 高、内部按钮 21px，而同一个描边盒子里的 `TextField` 是 32px（盒子 34px 含 1px 描边）；
选中项只是 `Tokens.surface` 底色 + 600 字重，在深色下几乎看不出。设计稿 `docs/ui/v2/main.html:22-27` 里
按钮 24px 内嵌在 32px 高的 `.field` 中——即设计稿本身也比输入框矮，但用户明确要求改成等高。

### 3. 结果行左侧箭头点不开，只有「全部展开/折叠」有效

`ui/main.slint:651-664` 的箭头 `TouchArea` 写在 14px 宽的 `Rectangle` 里，而整行的 `item-ta`
（`ui/main.slint:768-771`）在同级**更靠后**声明、且默认铺满整行——后声明的在上层，于是先把点击吃掉了，
箭头的点击回调永远收不到。行选中与双击打开正常，正是这个原因。

### 4. 用默认程序打开 / 在资源管理器中显示，永远打开「文档」

`src/shell.rs:7-21` 把界面里的路径原样交给 `explorer.exe`。而界面里的路径全部被规范化成 `/`
（`src/app.rs:493` 选目录时 `.replace('\\', "/")`，`src/results.rs` 直接取 `rgx --json` 的 `E:/...`），
`explorer.exe` 认不出正斜杠，解析失败后**打开 shell 的默认文件夹**（本机实测是 OneDrive\Desktop，用户机器上是文档）。

本机实测（用 Shell COM 枚举新开窗口的 LocationURL）：

| 传参 | 结果 |
|---|---|
| `explorer.exe E:/rgx-projects/rgx/` | 没有打开任何文件夹（失败） |
| `explorer.exe E:\rgx-projects\rgx\` | `file:///E:/rgx-projects/rgx` ✓ |
| `explorer.exe "/select,E:/rgx-projects/pyrenean-lily/Cargo.toml"` | `file:///D:/ros/OneDrive/Desktop`（默认文件夹）✗ |
| `explorer.exe "/select,\"E:\rgx-projects\pyrenean-lily\Cargo.toml\""` | `file:///E:/rgx-projects/pyrenean-lily` ✓（并选中文件） |

结论：路径本身是对的，**传参格式错**——需要反斜杠，`/select,` 还需要把路径加引号（否则带空格的路径会被
`Command` 的自动引用毁掉）。

### 5. 待确认：`cargo run --release` 是否走 GPU

走。`Cargo.toml` 没有关掉 slint 的默认 feature，而 `slint 1.19` 的 `default = ["std", "backend-default",
"renderer-femtovg", "renderer-software", …]`（`slint-1.19.1/Cargo.toml:123-131`），
`backend-default` 解析成 `backend-winit`（`i-slint-backend-selector-1.19.1/Cargo.toml:59`）。
即默认是 **winit + femtovg（OpenGL）**，真 GPU 渲染；`renderer-software` 只是 GL 上下文建不起来时的自动兜底。
本机环境变量 `SLINT_BACKEND` 为空，代码里也没有设置，所以 `cargo run --release` 走的就是这条路。
第三轮交接文档里用 `SLINT_BACKEND=winit-software` 是为了能截到图，不是默认行为。

## Decision

1. **图标对齐只改一处：`Glyph` 自己撑满行并居中绘制。**
   `ui/icons.slint` 里的 `Glyph` 从 `inherits Path` 改为 `inherits Rectangle`，`width: size; height: 100%;`，
   内部一个 `Path` 用 `x/y` 居中、`width/height = size`。
   理由：一个 `Rectangle` 撑满行高后，把路径画在它的几何中心，等价于"stretch + 居中"，
   而 `Text` 的行为正是这样——两者从此一致，且新增用法不会再犯同一个错。
   不采用"给每个布局补 `alignment: center`"：要改约十处、每处都要判断该 start 还是 center，
   而且 `ui/help.slint:157` 那处（图标配多行段落）本来就是 `alignment: start`，逐处改更容易改错。
   例外的横向：`IconBtn`（`ui/widgets.slint:67`）与结果行箭头列里 `Glyph` 的横向位置由调用方给 `x` 居中，
   这两处各加一行。

2. **模式开关：选中项用强调色，控件与输入框等高。**
   `ui/main.slint:160-196` 的外框改 32px（与 `TextField` 的 `box-height` 一致），内部按钮 28px；
   选中项 `background: Tokens.primary` + `color: Tokens.primary-ink`（深浅两套主题下都是最高对比），
   未选中项保持透明 + `Tokens.muted`，悬停给 `Tokens.surface-2`。
   这是对设计稿的有意偏离（设计稿是 surface 底 + 加粗），以用户这次的要求为准，验收时看这一点。

3. **单项展开：把行级点击区让开箭头列。**
   `ui/main.slint:768` 的 `item-ta` 改为 `x: item.is-file ? 22px : 0px; width: parent.width - self.x;`，
   箭头列的点击区扩到整列（含左侧 8px 内边距，宽 22px），避免让出一块死区。
   其余语义不变：点箭头 = 展开/折叠，点行 = 选中，双击 = 打开。

4. **打开 / 定位：在 `shell.rs` 里把路径翻译成 `explorer.exe` 认的形式。**
   加一个把 `/` 换成 `\` 的 `native_path`；`open_file` 用它 + 普通 `arg`（std 会自动给带空格的路径加引号）；
   `reveal_in_explorer` 用 `std::os::windows::process::CommandExt::raw_arg` 拼 `"/select,\"{path}\""`。
   抽一个纯函数并把这张实测表写成单元测试，免得以后又被"看起来一样"的路径骗一次。

## Consequences

- 图标对齐是"一改全改"：新增任何 `Glyph` 用法自动对齐；代价是 `Glyph` 从 `Path` 变成 `Rectangle`，
  少了一个可以当 `Path` 用的属性（`viewbox-*` 之类要在内部 `Path` 上设）。当前没有调用方依赖这些属性。
- `Glyph` 撑满行高后，`alignment: start` 的布局里图标会相对整行居中而不是与首行文字对齐
  （`ui/help.slint:157`）；那处是多行段落旁的提示图标，居中反而更稳，实现后按截图确认。
- 开关的强调色是新的视觉约定，帮助 / 关于窗口里若以后出现同类开关要跟上。
- `ShellExt::raw_arg` 是 Windows 专用 API，`shell.rs` 本来就只跑 `explorer.exe`，不引入跨平台负担。
- 路径翻译有单元测试兜底，但它保证的是"字符串被翻译成反斜杠"，不是"explorer 真的打开了"——
  真机复验仍要手点一次。

## Alternatives

- **逐个布局补 `alignment: center`**：改点分散、要逐个判断意图，漏一处就复发（见 Decision 1）。
- **把图标换成 SVG 资源 / 用 `Image`**：多一份资源要维护，且当前 24×24 path 数据是可复用资产，不必换。
- **打开文件改用 `ShellExecuteW`（`windows-sys`）**：语义上最正，但要新增依赖；`explorer.exe <文件>`
  走文件关联的效果相同，先不引。若以后要"以管理员身份打开"之类再换。
- **`cmd /c start "" <path>`**：`start` 的第一个参数会被当窗口标题，坑更多。
- **模式开关改成两个独立按钮 / 下拉**：改动更大，也偏离设计稿结构。

## Verification（本轮实现后照此逐项复验）

1. `cargo run --release` 起主窗口（GPU 后端）：抬头图标与「pyrenean-lily」文字中线一致；
   输入框放大镜、状态栏图标、结果行箭头与文件图标都居中；打开 帮助 / 关于 窗口看抬头与 `AboutSlint` 上方的大图标。
2. 点「正则」：选中项变主色底、白/深字，控件高度与输入框一致；再点「普通」切回。
3. 搜一次，点某一行的左侧箭头：该行单独展开/折叠，其他行不受影响；点行仍是选中，双击仍是打开。
4. 右键「用默认程序打开」/「在资源管理器中显示」：分别打开文件本身 / 定位到该文件（含带空格的路径各试一次）。
5. `cargo test` 与 `cargo clippy --all-targets` 干净（新增路径翻译的单元测试）。
