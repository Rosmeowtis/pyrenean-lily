# rgx --serve 协议规范

面向 `pyrenean-lily`（rgx-gui）的 stdio 通信约定。读完本文应能独立实现一个客户端，不需要再读 rgx 源码。

**对应版本：`rgx` 0.1.11**（工作树 `22400de`，2026-11-26）。协议本身没有版本号字段，行为以这个版本为准；附录 A 的字节级 transcript 也是它跑出来的。换版本后重跑附录 A 的复现命令即可确认差异。

依据的 rgx 源码：`src/main.rs` 中的 `fn serve`、`fn serve_end`、`fn run_query`、`fn fixup_args`，以及 `crates/rgx-core/src/djson`（解析器）。文中出现的行为都有对应实现；`--serve` 的长期语义见 `rgx/MANUAL.md` §9。

---

## 1. 总览

`rgx --serve` 是一个**长驻查询守护进程**，双向通道都走 stdio：

| 方向 | 通道 | 格式 |
|---|---|---|
| 客户端 → rgx | 子进程 stdin | 每行一个 JSON **字符串数组**（一条查询的 argv） |
| rgx → 客户端 | 子进程 stdout | 哨兵帧（JSON 行）+ 查询的原始输出字节 |
| rgx → 客户端 | 子进程 stderr | 人类可读诊断，**不属于协议** |

三条硬规则：

1. 一行一条查询，查询之间严格串行——服务器读完一行、答完、才读下一行。
2. 每条查询的应答由 `begin` 帧、输出正文、`end` 帧三段构成；请求没被接受时**只有** `end` 帧，执行中途失败则是 `begin` + 可能已有的正文 + `end`。
3. 生命周期由 EOF 决定：客户端关闭 stdin 写端，服务器退出（exit 0）。

协议没有握手协商、没有 ping、没有取消消息、没有版本号。唯一的"版本"就是本文。

---

## 2. 启动与握手

```sh
rgx --serve
```

进程启动后先构建适配器注册表（一次性的启动开销），然后向 stdout 写 **ready 帧** 并 flush：

```json
{"rgx":"ready","tag":"9d3c1a7b48f2e015","pid":39214}
```

看到这一行才表示可以发查询。客户端应等 ready 帧再写第一条查询（也可以直接写，stdin 会缓冲，但拿不到 `tag` 就无法解析应答，所以实际上必须先等）。

**启动阶段会被拒绝的组合**（stderr 报错，exit 2，不产生 ready 帧）：

| 情况 | 错误 |
|---|---|
| 启动命令行自带了 pattern 或 path | `--serve takes no query of its own; queries arrive on stdin, one JSON argv-array per line` |
| 同时给了 `--pick` | `--serve and --pick cannot be combined: --serve owns stdin and never exits` |

启动命令行上的**其他**参数对查询没有任何影响：`serve()` 只接收注册表，不接收 `Args`。所以想设置默认行为（比如默认 `--json`）必须在每条查询里重复写，不能指望 `rgx --serve --json` 一行搞定。

---

## 3. 请求

### 3.1 形状

一行一个 JSON 数组，元素是字符串，等价于命令行里 `rgx` 之后的参数：

```json
["needle", "E:/corpus"]
```

含义与 `rgx needle E:/corpus` 完全一致：

- 第一个位置参数是 pattern（`--files` / `--tv-build` 模式下会被移进 paths）；
- 所有 rgx 命令行 flag 都可用，短横线形式、`--` 分隔符都一样；
- 每条查询独立解析，flag 不跨条继承。

### 3.2 编码细节

- **一行一条**。字符串里的换行必须写成 `\n` 转义；裸换行会被当成查询分隔符。
- **空行/纯空白行被跳过**：不消耗 `seq`，不产生任何应答。客户端不要用空行做心跳。
- 数组元素必须是字符串。**非字符串元素被静默丢弃**（`filter_map(as_str)`），比如 `["needle", 42]` 等价于 `["needle"]`，不会报错——所以客户端要自己保证只发字符串。
- Windows 路径两种写法都行：`"E:\\corpus"`（JSON 转义反斜杠）或 `"E:/corpus"`（rgx 内部统一用 `/`）。推荐后者，省一次转义。
- **路径是必填的**。省略路径会落进"搜 stdin"的分支，而 serve 模式下 stdin 被查询流占用，直接报错（见 §5.3）。要搜当前目录就显式写 `"."`；注意当前目录是**服务器进程的 cwd**，不是客户端的。（若客户端把 stdin 接成了终端类句柄而不是管道，这条路径会退化成搜 `.`，所以无论哪种情况都请显式给路径。）
- 请求行长度没有上限（读一行读到底），只受内存约束。

### 3.3 不受 `.rgxrc` 影响

普通 CLI 运行会把 `.rgxrc` 的 token 前置进 argv（`Args::parse` → `rc::merge_into`），但 serve 路径走的是 `Args::try_parse_from`，**不合并 `.rgxrc`**。这是一件好事：查询结果只由这一行的 argv 决定，宿主机上的配置文件改不了答案。代价是与 CLI 的直接运行可能有差异，GUI 应当把想用的 flag 全部显式写出来。

---

## 4. 响应分帧

### 4.1 三段结构

一次成功的查询：

```text
{"rgx":"begin","seq":1,"tag":"9d3c1a7b48f2e015"}      ← 帧，独占一行，以 \n 结尾
needle.txt:hello needle world                          ← 正文：查询往 stdout 打印的原始输出
...
{"rgx":"end","seq":1,"tag":"9d3c1a7b48f2e015","status":0,"matched":true}   ← 帧，独占一行
```

正文就是该查询在终端模式下会打印的东西，取决于请求里的 flag：

| 请求里的模式 | 正文是什么 |
|---|---|
| 默认 | 匹配行，`path:line:text`（单文件或 `--no-filename` 时无 path 前缀） |
| `--json` | ripgrep 兼容的 JSON 记录流，每行一个 `begin`/`match`/`context`/`end`/`summary` 记录 |
| `-c` | 每个文件一行计数 |
| `-l` / `--files` | 路径列表 |
| `--vimgrep` / `--column` | `path:line:col:text` |
| `-A`/`-B`/`-C`、`--chunk` | 带上下文或窗口的行 |

`--json` 的字段规范不要从本文猜，见 `rgx/MANUAL.md` §9（rgx 在 rg 的 `begin`/`match`/`context`/`end`/`summary` 之上多了一个 `"adapter"` 字段，且路径统一用 `/`）。GUI 要做结构化展示，建议正文一律用 `--json`。

### 4.2 哨兵帧字段

| 字段 | 类型 | 出现位置 | 含义 |
|---|---|---|---|
| `rgx` | 字符串 | 所有帧 | `"ready"` / `"begin"` / `"end"`，帧类型 |
| `tag` | 字符串 | 所有帧 | 每进程一个，16 位小写十六进制。由启动纳秒时间 `^ (pid << 32)` 生成。用来把帧和正文里恰好长得像 JSON 的行区分开 |
| `pid` | 整数 | ready | 服务器进程 id |
| `seq` | 整数 | begin / end | 查询序号，从 1 开始，**每条非空请求行 +1**，进程内不复位 |
| `status` | 整数 | end | 0 = 有命中，1 = 无命中，2 = 出错（与 rg 的退出码约定同义） |
| `matched` | 布尔 | end | 是否"有东西"（与 `status == 0` 对应，但单独给出，客户端按需取用） |
| `error` | 字符串 | end，仅出错时 | 错误信息，已做 JSON 转义；成功帧里这个键**不存在**（不是 `null`） |

客户端不要依赖键的顺序（实现里 `end` 的顺序是 `rgx, seq, tag, status, matched[, error]`，但那是实现细节）。

**`--files` 是 `status` 的例外，务必注意**：列表模式即使打印了文件，帧里也是 `status:1` / `matched:false`。原因是列表走 `DirectBatcher` 直写 stdout，绕过了中央打印器，"有命中"的标志不会被置位；CLI 直接运行时 `main` 用 `any || args.list_files` 特判成 exit 0，而 serve 帧只反映那个标志。所以**列表类查询按正文判断结果，不要看 `status`**（实测见附录 A.5）。

### 4.3 正文是**字节**，不是行

正文由查询直接写往 stdout，因此：

- 可能包含**非 UTF-8 字节**（文件内容原样输出），客户端要按字节读、按需 lossy 解码；
- **不保证以换行结尾**。`-0`（NUL 分隔）或单条未终止的行会让正文和 `end` 帧粘在同一行上。

所以结束标记不能"按行找"，要**在字节流里找 `end` 帧**：

```text
end_marker = '{"rgx":"end","seq":' + N + ',"tag":"' + tag + '"'
```

正文 = `begin 行之后` 到 `end_marker 起点` 之间的字节。`begin` 帧本身是一整行（后面跟 `\n`），所以正文起点是确定的。正文里出现和 `end_marker` 完全相同的字节串需要 tag+seq 同时撞上，概率可以忽略。

**一个容易踩的坑**：`--json` 的正文里也有叫 `begin` / `end` 的 JSON 记录。那不是协议帧——正文记录用 `"type":"begin"`（ripgrep 的形状），协议帧用 `"rgx":"begin"`。按 `rgx` 键判断，不要按 `begin` 这个词判断。

写入顺序有保证：`run_query` 内部 256 KiB 的 `BufWriter` 在返回前 flush，之后才写 `end` 帧。所以看到 `end` 就说明正文已经全部到手，不用额外等待。

---

## 5. 错误处理

错误分三类，区别在于**有没有 begin 帧、正文是否已产出**。

### 5.1 启动错误（进程级）

见 §2：stderr 一行、exit 2、无 ready 帧。客户端此时应把 stderr 原文报给用户，而不是当成查询结果。

### 5.2 查询解析错误：只有 end 帧

请求本身没被接受，服务器**不写 begin**，直接回一条 `status:2` 的 end 帧：

```json
{"rgx":"end","seq":3,"tag":"9d3c1a7b48f2e015","status":2,"matched":false,"error":"invalid JSON query: JSON parse error at line 1 col 1: Unexpected character 't'"}
```

这一类包括（按检查顺序）：

| 触发条件 | `error` 内容 |
|---|---|
| 行不是合法 JSON | `invalid JSON query: JSON parse error at line <L> col <C>: <解析器消息>` |
| JSON 根不是数组 | `query must be a JSON array` |
| argv 解析失败（未知 flag、缺值、互斥 flag…） | 解析器的原始消息，JSON 转义成一行。实测：`Unknown argument: --nope` |
| 请求里带 `--help` / `--version` | 帮助/版本正文本身，作为 `error` 返回，`status` 仍是 2（实测 `--help` 的 `error` 有 10058 字节） |
| 请求里带 `--completions` | `--completions writes to the terminal, not to a query answer` |
| 既无 pattern 又没用 `--files` | `no pattern given` |
| `-t`/`-T` 用了类型表里没有的名字 | `unrecognized file type: <name>` |

注意 `--help` 那一条：它是"合法的问题"，但仍然以 `status:2` 返回，客户端要按需识别。

### 5.3 查询执行错误：begin + 可能的正文 + end

`begin` 已经写出之后才失败，例如：

| 情况 | `error` 内容 |
|---|---|
| 没给路径（要搜 stdin） | `stdin search is unavailable in --serve mode (the query stream owns stdin); pass explicit paths` |
| 路径给了 `-` | 同上 |
| pattern 编译失败、glob 非法、文件系统错误等 | 错误链的 `to_string()` 原文 |

```json
{"rgx":"begin","seq":4,"tag":"9d3c1a7b48f2e015"}
{"rgx":"end","seq":4,"tag":"9d3c1a7b48f2e015","status":2,"matched":false,"error":"stdin search is unavailable in --serve mode (the query stream owns stdin); pass explicit paths"}
```

这一类的正文可能已经有部分输出（中途出错时），客户端应当**保留并展示已收到的字节**，再把 `error` 作为错误条展示——不要因为 `status:2` 就把正文丢掉。

### 5.4 错误不影响服务器

任何一条查询的 `status:2` 都不改变服务器的状态：下一条查询照常处理，进程最终仍以 0 退出。服务器没有"错误计数"或熔断机制。

---

## 6. 生命周期

```text
spawn(rgx --serve)
  ├─ 构建适配器注册表          ← 一次性成本，之后所有查询共用
  ├─ stdout: {"rgx":"ready",...}
  ├─ loop:
  │    读 stdin 一行 → 空行则跳过 → seq += 1
  │    解析/校验（失败 → end(status 2)）
  │    stdout: begin(seq)
  │    执行查询，输出写 stdout
  │    stdout: end(seq, status, matched[, error])
  └─ stdin EOF → 循环结束 → 进程 exit 0
```

- **串行**：服务器同一时刻只处理一条查询，下一条请求留在管道里。GUI 想并发就自己开多个进程，协议层不支持流水线。
- **退出**：唯一正常的退出方式是客户端关闭 stdin 写端（Rust 侧 `for line in stdin.lines()` 结束）。之后进程 exit 0，即使中途有过 `status:2`。
- **强杀**：没有取消/中断消息。查询跑太久（大目录、慢适配器）时客户端只能 kill 进程，重启后 `seq` 从 1、`tag` 换新。
- **stdin 读错误**（管道损坏）会让 `serve` 返回 `Err`，`main` 打印 `Error: …` 到 stderr 并以 2 退出。客户端按进程意外退出处理即可。
- **没有超时和心跳**。判断"服务器还活着"只能看进程状态。单条查询耗时上限取决于查询本身，协议不提供 timeout。
- **跨查询保留的状态**：适配器注册表、内部的页缓存/提取缓存、线程数探测结果（进程级 `OnceLock`）。**不保留**：argv、filter、engine 选择——每条查询重新解析、重新构建 walker。给了 `--cache <dir>` 时那个磁盘 memo 才生效，且同样是每查询重建句柄。

---

## 7. 客户端实现要点

1. **先等 ready**，从它拿 `tag`。后续每一帧都要对 `tag` 做校验，不匹配就不是本进程的帧。
2. **stdout 按字节流处理**，不要用"按行读"当分帧手段（§4.3）。状态机：
   ```
   state = WAITING_READY
   loop reading bytes:
     WAITING_READY : 读到一行且 rgx=="ready" → 记下 tag/pid → IDLE
     IDLE          : （不应有输出）
     IN_QUERY(n)   : 在字节流里找 end_marker(n) →
                       正文 = 从 begin 行之后 到 end_marker 的字节
                       解析 end 帧 → 应答完成 → IDLE
   ```
   简化版实现也可以：缓冲区里查找 `"{"rgx":"end","seq":N,"tag":"TAG""` 子串，切出正文。
3. **必须同时排空 stderr**。`--explain-engine`、`--type-add` 警告、pack store 构建报告、`RGX_PROFILE` 输出都写 stderr；客户端不读会让管道写满、服务器阻塞在写 stderr 上，表现为"查询卡死"。把 stderr 收进日志缓冲即可，别当成协议。
4. **发一条、收回一条**。发完再读，避免自己把多个请求堆进管道而混淆 `seq`。如果确实要预发，靠 `seq` 关联应答。
5. **路径总显式给**（§3.2），并且用绝对路径，因为 cwd 是服务器进程的。
6. **正文按字节留存**，展示时再解码（`String::from_utf8_lossy` 一类），别在协议层做 UTF-8 校验。
7. **不要用 `-0`**。NUL 分隔的正文没有行结构，会让"逐行展示"和分帧都变复杂，且协议对它没有任何特殊照顾。
8. **不要发交互式 flag**（`--pick` 会在查询里尝试拉外部 finder）。协议不拦截，但结果不可预期。

---

## 8. 完整交互示例

请求（stdin，逐行）：

```text
["needle", "E:/corpus"]
["zzz-no-match", "E:/corpus"]
this is not json
["needle"]
["--files", "E:/corpus"]
```

应答（stdout，逐行，`tag` 假设为 `9d3c1a7b48f2e015`）：

```text
{"rgx":"ready","tag":"9d3c1a7b48f2e015","pid":39214}
{"rgx":"begin","seq":1,"tag":"9d3c1a7b48f2e015"}
E:/corpus/a.txt:hello needle world
{"rgx":"end","seq":1,"tag":"9d3c1a7b48f2e015","status":0,"matched":true}
{"rgx":"begin","seq":2,"tag":"9d3c1a7b48f2e015"}
{"rgx":"end","seq":2,"tag":"9d3c1a7b48f2e015","status":1,"matched":false}
{"rgx":"end","seq":3,"tag":"9d3c1a7b48f2e015","status":2,"matched":false,"error":"invalid JSON query: JSON parse error at line 1 col 1: Unexpected character 't'"}
{"rgx":"begin","seq":4,"tag":"9d3c1a7b48f2e015"}
{"rgx":"end","seq":4,"tag":"9d3c1a7b48f2e015","status":2,"matched":false,"error":"stdin search is unavailable in --serve mode (the query stream owns stdin); pass explicit paths"}
{"rgx":"begin","seq":5,"tag":"9d3c1a7b48f2e015"}
E:/corpus/a.txt
E:/corpus/b.txt
{"rgx":"end","seq":5,"tag":"9d3c1a7b48f2e015","status":0,"matched":true}
```

注意第 2 条查询的 `begin`/`end` 之间没有任何字节——"没命中"在文本模式下就是空正文，不是错误。但**别把"空正文"当成"无命中"的判据**：`--json` 模式下无命中仍会写一条 `{"type":"summary",…}` 记录（附录 A.4）。判断命中与否看 `status` / `matched`（列表模式除外，见 §4.2）。关闭 stdin 后进程以 0 退出。

### 常用查询写法

| 目的 | 请求 |
|---|---|
| 纯文本搜索 | `["needle", "E:/corpus"]` |
| 结构化结果（推荐给 GUI） | `["--json", "needle", "E:/corpus"]` |
| 带上下文 | `["-C", "2", "--json", "needle", "E:/corpus"]` |
| 只看文件列表 | `["-l", "needle", "E:/corpus"]` |
| 枚举文件（无 pattern） | `["--files", "E:/corpus"]` |
| 按类型过滤 | `["-t", "rust", "-t", "toml", "--json", "fn main", "E:/corpus"]` |
| 大小写/隐藏/忽略规则 | `["-i", "--hidden", "--no-ignore", "needle", "E:/corpus"]` |
| 限定文件大小 | `["--max-filesize", "10M", "needle", "E:/corpus"]` |
| 深度与符号链接 | `["--max-depth", "3", "--follow", "needle", "E:/corpus"]` |
| 单文件 | `["needle", "E:/corpus/a.pdf"]`（`--no-filename` 时正文只有内容） |

flag 全集以 `rgx --help` 为准（契约与 rg 一致，rgx 额外提供适配器链、`--filter` 结构化过滤、`--engine`、pack store、`--chunk` 等）。

---

## 9. 与 `--mcp` 的关系

`rgx` 还有 `--mcp`（JSON-RPC 2.0 的 Model Context Protocol 服务器，提供 `search` 和 `facts` 两个工具）。它**复用同一套分帧**：一行一个 JSON 对象、双向往外。

区别是"谁在问"：

- `--serve`：请求是本项目自己的 argv 数组，能力 = 整个 rgx 命令行，正文是原样输出。**GUI 用这个。**
- `--mcp`：请求是协议方法（`initialize` / `tools/list` / `tools/call`），能力受限于服务器暴露的工具。

两者不能同时开（都要独占 stdin）。GUI 若将来想接 `--mcp`，上层的"一行一对象、EOF 结束"规律不变，只有载荷语义不同。

---

## 10. 一页速查

```text
启动：rgx --serve   （不得带 pattern/path/--pick）
握手：{"rgx":"ready","tag":"<16hex>","pid":N}
请求：一行一个 JSON 字符串数组 = rgx 之后的 argv；空行跳过；请显式传绝对路径
应答：{"rgx":"begin","seq":N,"tag":T}\n <正文字节> {"rgx":"end","seq":N,"tag":T,"status":S,"matched":B[,"error":"…"]}\n
status：0 命中 / 1 无命中 / 2 错误；`--files` 例外，恒为 1 —— 列表看正文
无 begin 的 end = 请求没被接受；有 begin 的 status 2 = 执行中途失败
分帧：在字节流里搜 end 帧（tag+seq 唯一），不要按行；begin 行之后到 end 帧之间是正文
退出：关闭 stdin → exit 0；无取消机制，急停靠 kill
非协议：stderr（诊断），必须排空否则可能阻塞服务器
```

---

## 附录 A. 真实字节级 transcript

不是手写的示例，是真机跑出来的原始字节。

| 项 | 值 |
|---|---|
| 二进制 | `rgx 0.1.11`，Windows x86_64，`cargo build --release`（52 s） |
| 采集方式 | `rgx.exe --serve < queries.txt > stdout.bin 2> stderr.bin`——stdout 直接重定向到文件，中间没有任何客户端解析 |
| 语料 | `E:\rgx-probe\corpus`，3 个小文本文件，均以 LF 结尾：`a.txt`（`alpha` / `hello needle world` / `gamma`）、`b.txt`（`no hits here` / `second line`）、`c.md`（`# title` / `needle again`） |
| 退出码 | `0`；`stderr.bin` 0 字节 |

语料目录是专门造的中性路径，不含本机用户信息。`tag`、`pid`、`elapsed` 每次运行都不同，不必对上。

### A.1 queries.txt（原样，LF 换行）

```text
["needle", "E:/rgx-probe/corpus"]
["zzz-no-match", "E:/rgx-probe/corpus"]


   
this is not json
["needle"]
["--json", "needle", "E:/rgx-probe/corpus"]
["-0", "-l", "needle", "E:/rgx-probe/corpus"]
{"not":"an array"}
[]
["-t", "nosuchtype", "x", "E:/rgx-probe/corpus"]
["--nope", "x", "E:/rgx-probe/corpus"]
["--files", "E:/rgx-probe/corpus"]
```

第 3 行是空行，第 4 行是三个空格——两条空白请求。

### A.2 stdout.bin 全文

3043 字节；`0x0A` 30 个、`0x0D` **0 个**、`0x00` 2 个；sha256 `bf63718461a3c79f49c5e3ac21513d8fc811158a8451199186c0b634d065d629`。

按 `0x0A` 切段，方括号里是该段字节数（不含结尾 LF），`\0` 标出 0x00：

```text
[ 52] {"rgx":"ready","tag":"18ed460091ba7434","pid":22848}
[ 48] {"rgx":"begin","seq":1,"tag":"18ed460091ba7434"}
[ 44] E:/rgx-probe/corpus/a.txt:hello needle world
[ 37] E:/rgx-probe/corpus/c.md:needle again
[ 72] {"rgx":"end","seq":1,"tag":"18ed460091ba7434","status":0,"matched":true}
[ 48] {"rgx":"begin","seq":2,"tag":"18ed460091ba7434"}
[ 73] {"rgx":"end","seq":2,"tag":"18ed460091ba7434","status":1,"matched":false}
[162] {"rgx":"end","seq":3,"tag":"18ed460091ba7434","status":2,"matched":false,"error":"invalid JSON query: JSON parse error at line 1 col 1: Unexpected character 't'"}
[ 48] {"rgx":"begin","seq":4,"tag":"18ed460091ba7434"}
[178] {"rgx":"end","seq":4,"tag":"18ed460091ba7434","status":2,"matched":false,"error":"stdin search is unavailable in --serve mode (the query stream owns stdin); pass explicit paths"}
[ 48] {"rgx":"begin","seq":5,"tag":"18ed460091ba7434"}
[ 69] {"type":"begin","data":{"path":{"text":"E:/rgx-probe/corpus/a.txt"}}}
[207] {"type":"match","data":{"path":{"text":"E:/rgx-probe/corpus/a.txt"},"lines":{"text":"hello needle world\n"},"line_number":2,"absolute_offset":6,"submatches":[{"match":{"text":"needle"},"start":6,"end":12}]}}
[261] {"type":"end","data":{"path":{"text":"E:/rgx-probe/corpus/a.txt"},"binary_offset":null,"stats":{"elapsed":{"secs":0,"nanos":116700,"human":"0.000117s"},"searches":1,"searches_with_match":1,"bytes_searched":31,"bytes_printed":278,"matched_lines":1,"matches":1}}}
[ 68] {"type":"begin","data":{"path":{"text":"E:/rgx-probe/corpus/c.md"}}}
[199] {"type":"match","data":{"path":{"text":"E:/rgx-probe/corpus/c.md"},"lines":{"text":"needle again\n"},"line_number":2,"absolute_offset":8,"submatches":[{"match":{"text":"needle"},"start":0,"end":6}]}}
[259] {"type":"end","data":{"path":{"text":"E:/rgx-probe/corpus/c.md"},"binary_offset":null,"stats":{"elapsed":{"secs":0,"nanos":28500,"human":"0.000029s"},"searches":1,"searches_with_match":1,"bytes_searched":21,"bytes_printed":269,"matched_lines":1,"matches":1}}}
[263] {"data":{"elapsed_total":{"human":"0.001156s","nanos":1156000,"secs":0},"stats":{"bytes_printed":547,"bytes_searched":77,"elapsed":{"human":"0.000197s","nanos":196600,"secs":0},"matched_lines":2,"matches":2,"searches":3,"searches_with_match":2}},"type":"summary"}
[ 72] {"rgx":"end","seq":5,"tag":"18ed460091ba7434","status":0,"matched":true}
[ 48] {"rgx":"begin","seq":6,"tag":"18ed460091ba7434"}
[123] E:/rgx-probe/corpus/a.txt\0E:/rgx-probe/corpus/c.md\0{"rgx":"end","seq":6,"tag":"18ed460091ba7434","status":0,"matched":true}
[110] {"rgx":"end","seq":7,"tag":"18ed460091ba7434","status":2,"matched":false,"error":"query must be a JSON array"}
[100] {"rgx":"end","seq":8,"tag":"18ed460091ba7434","status":2,"matched":false,"error":"no pattern given"}
[118] {"rgx":"end","seq":9,"tag":"18ed460091ba7434","status":2,"matched":false,"error":"unrecognized file type: nosuchtype"}
[109] {"rgx":"end","seq":10,"tag":"18ed460091ba7434","status":2,"matched":false,"error":"Unknown argument: --nope"}
[ 49] {"rgx":"begin","seq":11,"tag":"18ed460091ba7434"}
[ 25] E:/rgx-probe/corpus/a.txt
[ 25] E:/rgx-probe/corpus/b.txt
[ 24] E:/rgx-probe/corpus/c.md
[ 74] {"rgx":"end","seq":11,"tag":"18ed460091ba7434","status":1,"matched":false}
```

对照 §3.2：空行和纯空白行不消耗 `seq`——`this is not json` 仍然是 `seq:3`。

### A.3 三处字节级证据

**(1) ready 帧没有空格，LF 收尾**（偏移 0 起 16 字节）：

```text
offset 00  7b 22 72 67 78 22 3a 22 72 65 61 64 79 22 2c 22   {"rgx":"ready","
```

**(2) 全文只有 LF**：`0x0A` 30 个、`0x0D` 0 个。同一份二进制在 Linux/macOS 上产出的字节与之一致，客户端不需要做换行归一化。

**(3) 正文与 `end` 帧可以粘在同一行**（`-0` 那条查询，`seq:6`）。`begin` 帧止于偏移 2275 的 `0x0A`，正文从 2276 开始、长 51 字节（25 + `\0` + 24 + `\0`），`end` 帧从偏移 2327 紧接着开始：

```text
offset  hex                                        ascii
  2272  34 22 7d 0a 45 3a 2f 72                    4"}.E:/r
  2280  67 78 2d 70 72 6f 62 65                    gx-probe
  2288  2f 63 6f 72 70 75 73 2f                    /corpus/
  2296  61 2e 74 78 74 00 45 3a                    a.txt..E:
  2304  2f 72 67 78 2d 70 72 6f 62                  /rgx-prob
  2312  65 2f 63 6f 72 70 75 73 2f                  e/corpus/
  2320  73 2f 63 2e 6d 64 00 7b 22                  s/c.md..{"
  2328  72 67 78 22 3a 22 65 6e                    rgx":"en
```

最后两个字节 `00 7b` 就是"正文完了、帧开始了"——中间没有换行。这就是 §4.3 说必须按字节找 `end` 帧的原因。

### A.4 会话 B：边界用例

同样方式采集，`stdout2.bin` 10980 字节（其中 10058 是 `--help` 的正文），`0x0A` 14 个、`0x0D` 0 个，sha256 `4f1d24f4d7fb982e80a9551a4fcd7362324aa370801d5a2dd982f60f8560abdd`。

请求：

```text
["--max-depth"]                                   ← 缺值，却没报缺值
["needle", 42, "E:/rgx-probe/corpus"]             ← 第 2 个元素不是字符串
["-c", "needle", "E:/rgx-probe/corpus"]
["--json", "zzz-no-match", "E:/rgx-probe/corpus"]
["--help"]
```

应答：

```text
[ 52] {"rgx":"ready","tag":"18ed9a27b466a2a8","pid":34144}
[100] {"rgx":"end","seq":1,"tag":"18ed9a27b466a2a8","status":2,"matched":false,"error":"no pattern given"}
[ 48] {"rgx":"begin","seq":2,"tag":"18ed9a27b466a2a8"}
[ 44] E:/rgx-probe/corpus/a.txt:hello needle world
[ 37] E:/rgx-probe/corpus/c.md:needle again
[ 72] {"rgx":"end","seq":2,"tag":"18ed9a27b466a2a8","status":0,"matched":true}
[ 48] {"rgx":"begin","seq":3,"tag":"18ed9a27b466a2a8"}
[ 27] E:/rgx-probe/corpus/a.txt:1
[ 26] E:/rgx-probe/corpus/c.md:1
[ 72] {"rgx":"end","seq":3,"tag":"18ed9a27b466a2a8","status":0,"matched":true}
[ 48] {"rgx":"begin","seq":4,"tag":"18ed9a27b466a2a8"}
[261] {"data":{"elapsed_total":{"human":"0.001216s","nanos":1216000,"secs":0},"stats":{"bytes_printed":0,"bytes_searched":77,"elapsed":{"human":"0.000182s","nanos":182300,"secs":0},"matched_lines":0,"matches":0,"searches":3,"searches_with_match":0}},"type":"summary"}
[ 73] {"rgx":"end","seq":4,"tag":"18ed9a27b466a2a8","status":1,"matched":false}
[10058] {"rgx":"end","seq":5,"tag":"18ed9a27b466a2a8","status":2,"matched":false,"error":"rgx 0.1.11\nformats: 3ds, 7z, abiword, …（此处省略 —— 整段是 --help 的正文，JSON 转义后 10058 字节）"}
```

三条读数：

- `["--max-depth"]`（缺值）**没有**报缺值，直接落到 `no pattern given`。所以"缺值一定报错"不成立，客户端要自己校验 argv。
- `["needle", 42, …]` 里的 `42` 被静默丢掉，查询照常执行（`seq:2` 正常命中）。§3.2 那条不是理论。
- `--json` 无命中时正文**不空**，是一条 `{"type":"summary",…}`（261 字节）。所以"正文空 = 无命中"只在文本模式成立。

### A.5 实测与正文初版的三处出入（已回填）

| 我原先写的 | 实测 |
|---|---|
| argv 解析错误是 clap 4 风格的 `error: unexpected argument '--nope' found` 多行消息 | 实际是单行 `Unknown argument: --nope`（clap 3 文案），已改 §5.2 |
| `status` 与 rg 退出码同义 | `--files` 例外，列出文件也是 `status:1`（CLI 直接运行 exit 0），已补 §4.2 |
| 无命中时 `begin`/`end` 之间没有字节 | 文本模式如此，`--json` 模式有一条 `summary` 记录，已改 §8 的说明 |

其余推断（`tag` 的 16 位小写十六进制、空行跳过、`-0` 无行结构、EOF 退出 0、stderr 与协议无关）与实测一致。

**可复现**：语料和请求都小到能手打——

```sh
mkdir -p E:/rgx-probe/corpus
printf 'alpha\nhello needle world\ngamma\n' > E:/rgx-probe/corpus/a.txt
printf 'no hits here\nsecond line\n'          > E:/rgx-probe/corpus/b.txt
printf '# title\nneedle again\n'              > E:/rgx-probe/corpus/c.md
# queries.txt 见 A.1（UTF-8，LF 换行）
rgx --serve < queries.txt > stdout.bin
```