# NekoOffice 交互、迁移与上游并入规范

日期：2026-12-22
状态：交互基线；Q1–Q5 与三平台范围/Wayland 优先路径已确认；派工/证据以主计划 §10 和[执行记录](NEKOFFICE-DELIVERY.md)为准，以下目标不代表已交付。
关联：[主计划](NEKOFFICE-0.1-PLAN.md)、[LaTeX 设计](NEKOFFICE-LATEX.md)、[参考源码登记](EXTERNAL-REFERENCES.md)

## 1. 当前决策与取舍原则

- **主 UI 已由用户亲自测试通过，包括同窗多标签和 Writer 三模式切换**。NSH 原生实现以 H5 的 Home、两层顶栏、导航、主题位置、新建/切签/关闭为基线，不再派工重审或重做 H5；保留原型增量。用户确认交互，不等于作者自动化、NSH 真窗口或格式门通过。
- 生产端由 NSH/native host 原生渲染，**无 WebView**。用户确认 Linux 以真实 Wayland 为主路径、X11 为兼容目标，并从架构起点纳入 Windows/macOS；现有 NSH/GTK4 本地证据只覆盖 Linux X11/Xvfb，Wayland、Windows、macOS 均未由此证明。各 OS 的宿主、输入法、文件/字体、IPC 与隔离实现按主计划 NKO-001/119/120 逐项验。H5 编辑器、公式和 Agent 卡不是设计或验收依据。正文交互和内核依 §§5–9 的现有实现、真实格式和操作样本；ACP 依 §10 的既有运行时、正式 SDK 与 Zed。原生 probe 旧占位布局不覆盖此规则。
- Writer 有 DOC、MD/MDX、LaTeX 三个版本；Sheets、Slides、PDF 是另外的工作区，不能用改扩展名伪造格式支持。
- 原 NekoWrite/NekoWite 是迁移资产，不是必须照搬的标准或体验上限。保住用户文件、内容语义和可靠行为，对不佳的交互可以重构和优化。
- 吸收 WPS Office、Microsoft Office、LibreOffice、ElyOffice 各自所长；交付一套一致的 NekoOffice，而不是并列四套菜单/快捷键/保存规则。
- **复用优先顺序**：直接并入成熟的 UI 无关模块 → 薄适配 → 不能薄适配时整体迁移并优化模块/引擎/交互 → 确无适用实现才自研。不得把“需要较厚适配”直接等同于放弃复用。
- 整体迁移不等于把整个上游应用塞入窗口：保留有价值的模型、命令、布局、渲染、格式、测试；把不符合 NSH 的宿主、控件和平台边界重构为原生实现。
- 选择已定、源码已 clone、代码已并入、构建通过、真实文件兼容分别记录。上游 README、自评覆盖率、合成测试和源码路径都不是 NekoOffice 的通过证据。
- 文档完成一次独立完整审计并闭环修订后，只解锁无争议、依赖满足的切片；有 finding 时重冻候选并由非作者对受影响契约做 targeted follow-up，不重复无关全量审计。**仅主计划 §10.1 登记的可撤销早期开发例外**允许在完整审计未通过前推进 NKO-102[格式身份]、NKO-102[保存绑定] 的已接线纯会话切片、NKO-106[提交策略] 的纯策略切片；保存绑定沿用现有 SaveTicket 并接通 Workspace/关闭门，unknown 只锁定且不清 dirty、不提供本切片内解锁，不代表真实提交。例外不解锁 NKO-101、主窗口、真实 IO、119 文件 adapter 或完整产品；不在参考目录构建、改写来源或顺带升级生产依赖。
- **2026-12-22 Q1–Q5 已确认**：完整发行包带齐入选生产引擎与离线 TeX 资源；NekoOffice 全身份改名和安全迁移；DOC/Slides 公式首批实现、原生 OMML 优先；默认随包 Noto CJK、可选系统字体。范围依主计划 §11.2，不把已确认方向继续列为等待答复，也不把“最好 OMML”扩成所有公式无损转换承诺。
- 统一改名只调整产品身份与有界兼容映射，不改已审 H5 来源、上游仓库历史、协议命令/文档/session 身份或用户文件正文；117/118/129 要在真实启动入口和迁移副本上证明，不能全库字符串替换。现有 `dev.nekooffice.bootstrap` 仍是已验收探针身份，正式身份迁移另验。

## 2. 本地上游源码与固定版本

本地目录为仓库根下的 `references/nekooffice/`，保留各自 `.git`，已由根 `.gitignore` 的 `/references/` 排除。它们是参考快照，不直接成为 workspace 成员、Cargo 路径依赖或发布包输入。

| 上游 | 本地目录 | 取证 baseline（2026-12-21；刷新后 HEAD 见 §2.3） | 用途 |
|---|---|---|---|
| [Wordcraft](https://github.com/storytold/wordcraft) | `wordcraft/` | `8edd3f0ab674fb7fdb51c5b3a73d3677ceaaa3cb` | DOC 模型、格式、分页、命令、校验和测试 |
| [Gridcraft](https://github.com/storytold/gridcraft) | `gridcraft/` | `867a1177457aedfc3b6d71f07bd3aa31df74fd3f` | 表格模型、计算、选区、填充、剪贴板、测试 |
| [Deckcraft](https://github.com/storytold/deckcraft) | `deckcraft/` | `3551bfe16af915d8dea1f86f8ebdd1f1e09be170` | 幻灯片模型、布局、渲染、动画、命令、格式 |
| [craft-libs](https://github.com/storytold/craft-libs) | `craft-libs/` | `1ae890335f453554f3c46e4f72fcb28c0ac8bb8e` | 三个 Craft 项目的共享格式与模型库；不是三者共同依赖版本 |
| [ElyOffice](https://github.com/ELY-Open-Source/ElyOffice) | `elyoffice/` | `eef0b4b407f655d63b34fad6d8bcbbb0d7e6af3a` | 原生办公组织、LOK worker、IPC、恢复与宿主解耦 |
| [LibreOffice core](https://github.com/LibreOffice/core) | `libreoffice-core/` | `4277e864976319fb1f82fb81f8a3e9a67022a798` | Writer/Calc/Impress/Draw/LOK **全部 core 源码** |
| [Zed](https://github.com/zed-industries/zed) | `zed/` | `424843ec7fd80495be12ed3d7daaa4f4dbc4dacf` | ACP 会话、能力/配置、工具、权限、原生 Agent 交互参考 |

完整源码树不等于完整 Git 历史：以上采用浅历史，不采用 sparse/partial/blob 省略。LibreOffice 还包括父提交固定的三个子模块：

| 子模块 | 固定提交 |
|---|---|
| `dictionaries` | `79195b017e6d70151337856c59e7d13d311d6630` |
| `helpcontent2` | `37b3938ef5fb4affcbdfdad779505882339af413` |
| `translations` | `da48e72c31464c0c6193df2502a680aedc086bcc` |

不因“源码齐备”而运行构建或下载构建期第三方包。WPS/Microsoft Office 是交互与兼容对照对象，没有公开产品源码可 clone，不寻找非官方源码镜像。

### 2.1 共享依赖版本不能混用

| 消费项目 | Cargo 固定的 craft-libs rev |
|---|---|
| Wordcraft | `823197fcff9ec689f6e09abca9d6976f64f06f84` |
| Gridcraft | `d525cf04982a102cd219b437c96f4823b831d436` |
| Deckcraft | `c7f3ca30aba60683533097983e3a3a18eace6348` |

本地 craft-libs 的最新 HEAD 不能冒充这些 pin。三组固定版本已无 filter 地取到同一 clone 的 `refs/nekooffice-pins/wordcraft`、`gridcraft`、`deckcraft`，保留当前工作树不变；可用 `git show <rev>:<path>` 离线读取对应源码。并入前按各消费方 rev 固定传递依赖并验证 API；如果要统一 rev，单独列迁移差异与回归结果，不能顺手升级。更新参考快照不得覆盖其中未提交工作；把来源、commit、选入模块及必要补丁记入移植台账。

LibreOffice 的参考 HEAD 是开发分支快照，不等于 ElyOffice 当前构建所固定的 LibreOffice 26.2.6.3。Draw/LOK 行为必须在**实际产品 engine 版本**复验，不能用本地 master 的源码分析冒充已打包引擎能力。

### 2.2 Agent 文件桥接的扩展对照源码

为避免重新发明转换器/文档工具，以下六个项目也已完整源码浅 clone 到同一目录；它们是**对照资产，不是已采用的生产依赖**。是否并入按桥接规范的能力与保真门决定，不因为已经 clone 就默认运行或集成。

| 上游 / 本地子目录 | 固定 HEAD |
|---|---|
| [Pandoc](https://github.com/jgm/pandoc) / `pandoc/` | `f96849c58e66ec5a768e012c3c2fea8be6b73873` |
| [MarkItDown](https://github.com/microsoft/markitdown) / `markitdown/` | `3ad018d01cdd2227f8e0942c18b199df547503b5` |
| [Docling](https://github.com/docling-project/docling) / `docling/` | `21103b7cee765d54e070a1d04af859c0f9337330` |
| [python-docx](https://github.com/python-openxml/python-docx) / `python-docx/` | `e45454602b53e8e572b179ccf1c91093ec9f4ed7` |
| [Open XML SDK](https://github.com/dotnet/Open-XML-SDK) / `open-xml-sdk/` | `431ab05cf160248cc3885a4a766026d4f8243792` |
| [Excel MCP Server](https://github.com/haris-musa/excel-mcp-server) / `excel-mcp-server/` | `f68a0c2a06a8cd7eb855a9aeff3b9208533a69b9` |

本轮合计 13 个顶层 Git clone，另含 LibreOffice 的 3 个已初始化子模块，约 5.9G。源码树完整、历史浅克隆，全部被外层忽略；未执行上游安装/构建。openpyxl 只核对官方文档和 Heptapod 源码站，不把非官方 GitHub 镜像当官方 clone，也没有为此安装 Mercurial。

### 2.3 更新制度与差异台账

**取证版本 ≠ 最新研究 checkout ≠ 消费方依赖 ≠ 产品锁定版本。** 2026-12-21 全部 13 仓检查过上游；除下表三项外，checkout 等于 §2/§2.2 取证 SHA（包括 Zed `424843ec`）。更新前均保留 `refs/nekooffice-audits/2026-12-21-<旧 SHA 前 8 位>`。可离线 `git -C references/nekooffice/gridcraft diff --stat 867a1177 1e663998`；其余仓同法，不依赖浅历史提交计数。

| 目录 | 取证基线 | 刷新后 HEAD | 影响与复验 |
|---|---|---|---|
| `elyoffice/` | `eef0b4b4` | `ff46e5a6d95f86fb361f9ff687e4ab5d0f4ef61f` | 仍固定 LO 26.2.6.3；新增 0254 CJK 行高补丁，重取排版对照，不推断 Draw 已改善 |
| `gridcraft/` | `867a1177` | `1e6639989f869477416dae8f30da9d7f84a0ae4f` | 增 `craft-pages` 与打印/PDF 页码范围，craft-libs rev 未变；补范围/页边界验证，不推出 ODS 可写 |
| `libreoffice-core/` | `4277e864` | `6f8af5099df1056b38568296dac2d7d3d0e863ed` | Writer 样式链处理；LOK/Draw 路径与三个子模块 pin 未变；§8 仍标原取证版本 |

1. 活跃开发周首个工作日、每次并入/升级评审和发布冻结前检查一次；上游修复相关兼容缺陷时加查。由参考维护 owner 在开发会话内执行，**包括 Zed** 的协议、能力、工具和 UI；没有后台定时器。记录日期、URL/分支、前后 SHA、结论、待复验证据和下一触发点。离线/未检查标上次成功日，不称最新。
2. 先核实 remote、所跟踪分支、`git status --short`（含子模块）、当前 HEAD 与消费方 rev。脏树、分叉、远端改写、历史不足以证明祖先关系或来源不符则暂停该仓；保留旧 ref，必要时定向加深，不 reset/强推/改用户工作。
3. 新建不可覆盖的旧 tip 审计 ref，fetch 已批准来源，核对 diff 后仅 fast-forward；LO 子模块跟父提交而不跟远端 tip，逐一校验。失败保留旧基线并登记部分更新；不得在移植或复验中途漂移 checkout。若从无本地副本开始，从 §2/§2.2 官方 URL 取指定 SHA 和固定子模块，检查 `rev-parse HEAD`、pin 与非 sparse/partial，再开始取证。
4. 按 manifest/ABI、过滤器、渲染/字体、格式丢失、协议/权限、fixtures 分类复验；含新旧样本和本地补丁重放。只有独立复核后才移取证基线。产品采纳另走设计变更与授权的依赖变更：记录引入的模块/commit、适配补丁、命令及回退版本；未通过保持旧产品 pin。旧任务结论须带 SHA，不能在页面刷新后自动改为已验证。

## 3. 各家取长：采用什么、不照搬什么

| 来源 | 优先吸收 | NekoOffice 的统一/优化 | 不照搬 |
|---|---|---|---|
| WPS Office | 同窗口文档标签、首页/模板入口、快捷动作、功能区组织、常用鼠标路径 | 所有格式共享标签、保存、搜索及 Agent；已审核双层顶栏保留 | 账号/会员/云端引导、重复入口、与本地优先冲突的服务 |
| Microsoft Office | Word 段落/样式语义，Excel 选区/编辑/公式栏，PowerPoint 对象与文本编辑/放映 | 用一致的模式状态、撤销组、快捷键与可访问名称表达 | 未验证的格式等价承诺、云端自动保存与本地保存混淆 |
| LibreOffice | ODF/Office 过滤器、Calc/Impress 的成熟模型、Draw PDF、可离线命令与恢复 | 通过 worker 与能力快照接入；保留格式损失与兼容差异提示 | 把整个桌面菜单和全部功能无差别堆到首版 |
| ElyOffice | 原生多模式办公、引擎隔离、共享文件/IPC/自动保存组织、UI 与业务分层 | 复用 UI 无关层，按 NSH 重写宿主；把崩溃隔离/恢复作为基础能力 | GPUI 宿主直接嵌入；其 MuPDF 方向不覆盖用户已选的 Draw/PDF |
| 原 NekoWrite | 写作、源码/渲染、往返、公式、文档身份与过期状态保护 | 保留成熟语义和测试，优化层级、选择/焦点、长文与错误恢复 | 为复刻旧版而保留低效交互、历史缺陷或 WebView 依赖 |
| Zed / ACP | 能力驱动 Agent、会话、工具卡、权限、取消/恢复、diff | 接既有 ACP 运行时与统一文档命令/撤销；NSH 原生 UI | 只复制聊天框外观、固定两项配置或另造一套私有 Agent 协议 |

采用步骤固定为：来源证据 → 目标用户流程 → 与现有行为的差异 → 复用/整体迁移边界 → 失败与取消 → 真窗口验收。优化可以改变旧操作，但不能默默损坏文件或撤销历史。

## 4. 所有工作区共享的交互契约

### 4.1 Shell 与文档标签

启动先按主计划 §2.3 确定数据根。升级确认页给出源、目标、影响及取消/重试/退出入口；文件关联或第二实例的打开请求等确认与校验完成再交给标签。迁移未决不能显示成空白新库，取消不写默认设置。


- 第一层：NekoOffice / 模板常驻页签 → 已打开文档标签 → 新建 `+` /下拉 → 窗口控件；第二层首页保留品牌、搜索、右侧 **Agent** 入口。
- 最左栏是首页、日历、待办；文件侧栏才是最近、星标、文件夹、回收站。**浅/深色切换留在最左下角**，不移回顶栏。
- 文档区在共享标签下显示本模式的快捷工具、功能分类/工具组、内容区与状态栏；不同格式不强行共用一套富文本工具。
- 新建文件加入当前窗口；同一文档按稳定身份去重。文件名变化或正文相同不等于更换/复用 session。
- 切签保留选区、滚动、当前页/工作表、编辑状态、撤销；标签可关闭，右键至少关闭当前/其他/右侧。关闭前保存/丢弃/取消，保存失败不关，批量关闭遇取消不得继续误关。
- 点击首页/模板不是关闭文档。新建入口不被横向溢出吞掉；多标签采用可键盘访问的滚动/溢出列表。
- `Primary+Tab` / `Primary+Shift+Tab` 切签、`Primary+N` 新建、`Primary+S` 保存、`Primary+W` 关文档是原生目标；`Primary` 在 Linux/Windows 为 Ctrl、macOS 为 Command，实际映射与系统保留键冲突由 NKO-123 按原生 runner 验证。H5 不承诺拦截浏览器保留键。拖出独立窗口、固定、恢复关闭标签另过 Gate。
- Esc 按层级退出：组合输入/单元格编辑 → 弹窗/菜单 → 放映/特殊视图；不能一次同时关弹窗与文档。

### 4.2 命令、保存与反馈

- 菜单、工具栏、快捷键和 Agent 走同一命令服务，参数携带 document/session/revision，不隐式读“当前激活标签”。
- 单会话一个可写后端、一个撤销 owner、一个保存 owner；可读快照不具有写回权限。切后端必须走显式转换/另存与损失提示。
- 保存用户文件、自动恢复点、导出副本三种状态独立。只有用户保存成功且当前版本仍与已提交版本相符才清 dirty；失败可重试/另存，取消保留原文件。
- 全局动作遵循统一焦点规则；格式专属工具按能力/选区启用，不显示能点击却永远无法完成的按钮。
- Agent 图标可以更灵动：清楚文字 + 原生矢量标记 + hover/active 反馈；动画可打断、无布局抖动，减少动效设置生效，运行状态不能只靠动效表达。

## 5. Writer 三模式与旧版迁移

| 模式 | 目标交互 | 数据/引擎边界 |
|---|---|---|
| DOC | Word/WPS 风格的段落、样式、纸张、表格、图片、查找与状态栏；Wordcraft 可用能力并入优化 | LOK 基线与 Wordcraft 通道明确分工；DOC/DOCX/ODT 支持分别验证 |
| MD/MDX | 在原 NekoWrite 的源码/渲染写作上优化；格式快捷键、粘贴、选区、历史、链接/表格/任务/公式可达 | 保留 Markdown/MDX 身份与源码；不执行 JSX/ESM/表达式，不把未知组件删掉或当可执行网页 |
| LaTeX | 独立 `.tex` 源码、项目文件、编译状态、日志定位、PDF 预览；继承旧版成熟的编辑和公式体验并优化 | 公式模型不等于完整 TeX 编译器；缺编译器仍可读写源码，预览/编译明确不可用，不伪造成功 |

### 5.1 已核实的迁移资产与回归基线

以下是当前源码入口，不代表新 NSH 端已经迁移：

| 当前入口 | 可迁移的语义/资产 | 原生迁移验收 |
|---|---|---|
| `packages/editor-core/src/editor.ts`、`held-document.ts` | 按文档身份 open/save、解析失败撤销持有关系、打开新文档隔离历史 | 空文档互切、失败后重开、延迟序列化不写错标签 |
| `document-envelope.ts`、`serialize.ts` | frontmatter/BOM/换行/空文档封套；有意的 Markdown 规范化与往返 | 对照 envelope/serialize/fuzz fixtures；不泛称每个 Markdown 字节都绝对不变 |
| `mdx/document.ts`、`mask.ts`、`node.ts` | `.mdx` 按语言解析、不可解析片段局部保留、raw 源和偏移保护 | `mdx/byte-fidelity.test.ts`、`parse-resilience.test.ts`、`roundtrip.test.ts` 的语料逐项移植 |
| `clipboard.ts`、`code-block-paste.test.ts`、`table-clipboard-guard.test.ts` | 代码/表格粘贴及结构保护 | Linux GTK clipboard adapter 及其他 native host adapter 逐目标回放；HTML/未知格式输入不能变活脚本 |
| `math/nodes.ts`、`math/feature.ts` | inline/display、源 LaTeX、含 `$` 时安全分隔；表格内不错误插入块公式 | 单元格/公式混合往返、取消/撤销、错误源可重新编辑 |
| `math/dialog.ts`、`math/dialog.test.ts`、`math/dialog-upgrade-window.test.ts` | 输入→预览→确认/取消及焦点、异步状态语义 | 迁移交互与样例，不复制 MathLive/Web Component；原生 RaTeX 与 NSH adapter 独立验收 |
| `apps/desktop/src/features/editor/model/document-session.ts` | vault/tab 身份、generation、旧序列化/外部同步丢弃 | 同内容不同 tab、另存不换身份、切签/外部修改不串会话 |
| `history-switch.test.ts`、`math-and-cell-round-trip.test.ts` | 历史隔离、数学与表格结构恢复 | 原生从主窗口操作，不能只通过转换函数测试 |

纯解析/策略/命令/fixtures 优先复用；遇到宿主或语言耦合可整体移植业务模块再优化，不能因迁移成本退回只做视觉壳。Vue/Milkdown/ProseMirror/DOM/MathLive 控件不直接进入 NSH；UI 和平台适配需要原生化。旧版存在公式管线不等于已存在可直接搬运的完整 `.tex` 项目编译器。

## 6. Sheets 实际交互规格

| 场景 | 统一行为 | 必测失败/边界 |
|---|---|---|
| 导航/选择 | 单击活动格，拖动/Shift 扩选，行列头选择；名称框/范围标识与选区一致 | 冻结/滚动/缩放后命中不漂移；多区域行为显式定义 |
| 进入编辑 | 双击/F2 进入格内编辑；公式栏与活动格共享编辑事务 | 切签/换格/失焦不能吞尚未提交的公式栏输入；IME 不被 Enter 提前提交 |
| 提交/取消 | Enter/Tab 提交并按策略移动，Esc 取消本次编辑；编辑态方向键与导航态分开 | 错误公式保留输入并报告，不能悄悄当常量或空值 |
| 公式 | 输入/引用高亮、错误值、依赖更新、重算状态清楚 | 一个公式事实源；日期系统、区域引用、循环/溢出/未知函数有样本 |
| 粘贴/填充 | 多单元格粘贴、复制公式相对引用、拖拽填充与撤销作为完整命令组 | 目标尺寸不符、只读/合并格、取消/部分失败不得留下半笔写入 |
| 工作表 | 新建/切换/重命名/排序，保留各表滚动和活动格 | 名称冲突、删除确认、公式跨表引用、切换后撤销归属 |
| 格式/保存 | 格式组随选择变化；保存原格式，CSV 作为单表导出并提示损失 | XLSX/ODS/CSV 区分；缺能力不允许用错误过滤器覆盖原文件 |

交互吸收 WPS/Excel/Calc 和 Gridcraft，目标是自然、可靠的表格编辑，而不是复制全部按钮。图表/透视/复杂填充等按能力矩阵逐项开放。

## 7. Slides 实际交互规格

| 场景 | 统一行为 | 必测失败/边界 |
|---|---|---|
| 缩略图 | 单选/多选、增删复制、拖拽排序；当前页状态与主画布一致 | 撤销恢复内容与顺序，切签保留当前页；空演示也有可恢复状态 |
| 选对象/编辑文字 | 单击选对象显示手柄，双击/命令进入文字编辑；Esc 逐层退回 | 对象快捷键不误删文字，文字输入不触发幻灯片级动作；IME 正常 |
| 几何 | 拖动/缩放/对齐/层级与多选按事务执行，反馈可见 | 缩放/页面偏移后命中准确；撤销恢复几何与文本 |
| 版式/母版 | 明确当前编辑的是 slide、layout 还是 master，显示继承来源 | 不为改一页误改全稿；缺失字体/占位符有回退提示 |
| 备注/状态 | 备注与正文分开，底部显示当前页/总页数和缩放/视图 | 备注保存重开保留，不当正文写回或在普通放映上误显示 |
| 放映 | 从首页/当前页启动，下一步/上一页/结束；退出恢复编辑页和焦点 | 0.1 由 NKO-301 经 119 验单屏全屏、隐藏页与 Esc 退出（E-08）；离线媒体播放和解码隔离按 E-69，未支持效果保留原件并提示。独立双屏演讲者视图另排 |
| 文件 | PPTX/ODP 保存与模板/旧 PPT 导入分开声明，导出不假装原格式写入 | 母版/字体/动画/备注往返；不支持时提示并保留原件 |

WPS/PowerPoint/Impress 提供操作惯例，Deckcraft 提供可研究并入的模型、命令、布局与动画。LOK 与 Deckcraft 的保存和放映来源不得在同一可写会话中混杂。

## 8. PDF：Draw 的真实能力边界

**选型已定为 LibreOffice Draw；下面的能力仍待产品构建实测。** 在参考 core `4277e86` 中，桌面 Draw PDF 导入与 LOK 默认 PDF 导入并不等价：

- 桌面导入可把页重建为文字框、路径、图片等对象；段落不是原始文字流，文本合并、字体、裁剪与透明都可能改变。
- 该版本 LOK 默认 `draw_pdf_import` 路径由 `SdPdfFilter` 处理，每页先形成一个 PDF Graphic；不能把能显示整页等同于能逐字/逐对象编辑。`sdpdffilter.cxx` 设置了移动与缩放保护。`sd/qa/unit/SdrPdfImportTest.cxx` 的 `testImportSimpleText` 在有 PDFium 时调用 `DoImportMarkedMtf()` 并断言单个文本对象，位置尺寸检查被禁用；这不是 worker 已能执行转换的证据。
- `documentLoadWithOptions` 的 options 不等于任意 `FilterName`；导出 `saveAs(url, "pdf", options)` 会依类型选择 `writer_pdf_Export`、`calc_pdf_Export`、`impress_pdf_Export` 或 `draw_pdf_Export`（仅 Draw），而不是直接传一个导出 filter 名。
- 普通 PDF、内嵌 ODF 的混合 PDF、已签名 PDF 的打开路径可能不同，不能按后缀统一假设。

目标流程：打开/输入密码 → 页面与缩略图 → 逐文件明示只读/页级/对象能力 → 允许的编辑/批注 → 提示保真或签名影响并显式另存副本 → 回读验证。011、903 均不覆盖原 PDF（同一文件的别名也拒绝）；用户可选其他目标，不把“另存”当原位覆盖授权。

903 从真实 NSH 窗口对可编辑样本分别修改文字与图形对象，核对重开后的文字、几何、未改内容及页面视觉差异，列明损失；页级 Graphic、只读样本、签名风险和导出失败另验能力提示、拒绝或降级、原件不变。只验只读导出、移动整页或仅在内存中看到修改不能通过 G-PDF。

若默认 LOK 路径达不到目标，**评估扩展或整体迁移 Draw 导入/对象操作/过滤器并优化 worker 适配**，不是把方案降级成“页图片可以拖动”并称完成，也不静默换成另一个只读引擎。

专项样本至少覆盖：多页/混合页尺寸、中英文/RTL/缺字体、扫描件、矢量/裁剪/透明、批注/回复/链接、AcroForm/XFA 表单、签名/加密/混合 PDF、分页导出与损坏页。OCR、表单可填写、原签名保持有效、所有注释类型和原位无损编辑都不能从“Draw 能打开”推导出来。

Office 导出 PDF、LaTeX 编译生成 PDF 和任意 PDF→Draw→再导出分别拥有内容源与保存语义；LaTeX 预览不得因为能用 Draw 打开而获得回写 `.tex` 的能力。

## 9. 三个 Craft 项目的实质并入

三个项目是 Rust 原生模型/引擎，不是 HTML 网格或 contenteditable demo；其 egui/eframe UI 也不等同 NSH 在任一已选 OS 上的原生控件。GTK4 仅是当前 Linux 探针使用的 host API，不预设 Windows/macOS 必须由 GTK 承载。不能只因 UI 框架不同就从并入清单中排除整个项目。

| 来源 | 已读到的可用资产 | 先行并入/迁移方向 | 已知缺口/验收条件 |
|---|---|---|---|
| Wordcraft | `crates/docx`、`formats`、`engine`、`layout`、`validate`；craft-libs 格式/wordmodel；合成往返 fixtures | 格式转换/校验、命令与测试先行；需要时整体迁移模型+编辑+分页，再原生化 UI | Wordcraft 应用层 DOC 仅导入；共享库的 DOC 写能力不等于应用已接线。DOCX 真实外部语料与 Word 逐页保真仍不足，不能以自有往返测试代替 |
| Gridcraft | `core/model/formula/functions/calc/xlsx/engine`；selection/稀疏存储、命令日志、粘贴/填充、键盘与模糊测试 | 复用交互策略/命令测试；评估完整表格内核原生通道，避免拆碎依赖后重造同一套模型 | ODS/XLSB 当前为数据导入，公式可能成为缓存值，无相应写回；XLSX 真实语料、密码保存/大文件与计算对照待验收。函数名数量不是正确性证明 |
| Deckcraft | `model/geom/color/fonts/text/render/anim/format/pptx/ppt/engine`；主题继承、几何、RGBA 渲染、放映状态机 | 按一套模型整体评估编辑/渲染/动画；命令/导入/回归资产先用，NSH 接管原生控件与输入 | 有 PPTX 通道，旧 PPT 只导入，未有 ODP 通道；外部 PowerPoint 布局/动画保真需样本。内部 `.deckcraft` 格式不自动成为产品默认格式 |

### 9.1 采用门与唯一事实源

1. **资产门**：固定 commit、依赖图、格式能力/缺口与测试来源；评估薄适配及整体迁移两种方案，记录覆盖、性能、维护成本与风险，不以包装厚度一票否决。
2. **原生门**：在 NSH 上验证布局/绘制、指针/键盘/IME、剪贴板、焦点、可访问性、高 DPI 与线程边界；纯 Rust 或“原生应用”都不自动通过本门。
3. **格式门**：真实 DOCX/ODT、XLSX/ODS、PPTX/ODP 往返，涵盖未建模内容/密码/字体/大文件/坏文件；输出能被目标应用重开，不让“我能读回自己的输出”成为唯一证据。
4. **一致性门**：LOK 基线会话与 Craft 原生会话分别选唯一 owner，禁止同一文档双模型双写、双计算或双撤销。切换走显式快照/转换/另存；只读投影按 revision 丢弃过期结果。
5. **发布门**：完整迁移方案也须从真实主窗口走完打开→编辑→撤销→保存→关闭→重开及失败/取消/恢复。未过门只保留隔离 spike/未启用适配，不伪报已经并入。

LOK 仍是当前兼容基线，不因参考源码已 clone 而自动替换；它也不是禁止未来整体迁移 Craft 的理由。后端调整必须明确改变的保证、回退入口和数据所有权；不能在模糊“融合”中同时维护两套可写状态。

## 10. Zed ACP 与统一 Agent

Office 与 Agent 的交互主通道、可选中间文件、提案/审批/应用协议另见 [Agent 文档桥接规范](NEKOFFICE-AGENT-DOCUMENT-BRIDGE.md)；该规范是后续实施设计，不代表桥接已经接通。

本地 Zed 入口：`crates/acp_thread`（含 compaction/config_options）、`crates/acp_tools`、`crates/agent_servers`、`crates/agent_ui` 与 `docs/src/ai/external-agents.md`。该参考提交使用 ACP SDK `5.9.0`，当前 NekoWite manifest 为 `2.1.0`；这是需要版本迁移/能力协商评估的差异，不是能直接复制 API 或本轮升级依赖的证据。

- 复用既有 NekoWite 的 ACP 运行时、正式协议/SDK及成熟权限路径，移除宿主耦合；不要重新发明一套 Agent 协议，也不把 Zed 只当聊天面板皮肤。
- 参考 Zed 的 session、新建/恢复/取消、流式更新、工具状态、权限、diff 与能力驱动配置；模型/模式/配置项按真实上报渲染，不固定成两只选择框，不支持的能力不显示可用。
- 所有文档模式共享 Agent，但上下文显式绑定文档 id、Writer subtype、revision、选区/区域/对象及资源权限；切标签不把旧会话的迟到工具结果落入新文档。
- 读操作返回受限快照；宿主文档写操作经同一文档命令服务，先展示 diff/影响范围、权限批准，再归入单文档批准批次的撤销组或快照恢复流程。拒绝或开始执行前取消不落笔，失败不谎报成功，已完成的部分如实呈现并可恢复。
- 表格工具操作 range/公式/格式，演示工具操作 slide/shape/text，DOC/Markdown/TeX 工具保留各自格式；不能用替换 HTML 统一写所有内容。
- ACP 权限请求/答复表达授权，不是 OS 隔离。宿主工具在实际读取、提交前复核范围与版本；外部 CLI 的文件访问由进程/路径权限约束，工作目录和 fs 回调不足以保证。隔离不可用时禁止启动需要该保证的操作。分别从真实协议入口和进程入口验证，协调原件编辑走桥接 §7，不承诺可在外部改写后靠一次 undo 回滚。
- NSH 原生实现 Agent UI、剪贴板与文档桥接；原生系统通知列为后续（0.1 无任务消费者）；不能引入 WebView 或直接挂 Zed/egui 的窗口替代本产品交互。

## 11. 分步任务与子代理并发

下表是若干验收场景，不是额外的前置条件或派工授权。主计划 §10 的 `NKO-###` 是唯一派工编号；跨任务的联调由主计划指定的集成任务验收。

| 主计划任务 | 单一可验收行为 | 交付/风险 |
|---|---|---|
| NKO-008 / 009 / 010 | 分别核定 Wordcraft / Gridcraft / Deckcraft 薄适配或整体迁移方案 | 固定来源、可用模块、真实缺口、单 owner、编译/格式/原生 Gate；不靠 UI 包装掩盖数据丢失 |
| NKO-011 | Draw/PDF 导入→实际可编辑能力→导出回读 spike | 明确桌面/LOK 路径差异，原文件不覆盖，签名/表单/扫描等负例有结果 |
| NKO-012 | 移植 Markdown 源封套 | 对照 §5.1 的旧源码与测试，区分无编辑的字节恒等与模型序列化；其他写作资产按 103、107、108 验收 |
| NKO-102 | 统一文档身份、后端 owner 与多标签生命周期 | 同文件去重、快速切签、保存失败/取消、旧结果不串文档 |
| NKO-103 / 107 / 108 | MD/MDX 迁移；LaTeX 源码会话；编译/预览与取消 | 不执行 MDX 脚本，保留源与旧格式；编译失败/超时不替换最后有效 PDF |
| NKO-104 / 105 | ACP 运行时/能力与 NSH 原生面板 | 复用正式 SDK；从主窗口进入会话到一次提案审查；不可信 CLI/MCP 进程需 120 按 OS 资格，应用与撤销另验 NKO-110，拒绝或提交前取消不写 |
| NKO-119 / 120 | Linux Wayland/X11、Windows、macOS native host ports 与 OS 子进程隔离 | 按目标 OS 实证窗口/IME/文件/font/IPC/sandbox；Linux bwrap 只算 Linux，缺任一 target 的真机证据仍标未验 |
| NKO-201 / 301 / 401 | Sheets / Slides / DOC 用户流程垂直切片 | 三条格式主线各自过往返与失败门，再扩大功能 |

并发上限 20（含嵌套），常态 7–8。**先复用具备合适上下文/职责的已有子代理**，仅缺少合适对象、任务确实独立或需要独立审查时新开；不擅自重启已取消任务。三个 Craft 分析/隔离模块可并行，session/协议/根 manifest/本规范只有一个 owner。主 session 负责任务、文档、审查与验收，执行交 Opus 子代理。约 500K 时自行压缩并继续，完成和验证后再交付；不是达到阈值就收工或提交半成品。实现完成且独立审查通过后再提交，不自动 push。

## 12. 验收矩阵与本轮验证边界

| 域 | 必测成功路径 | 失败/取消/并发与过期 |
|---|---|---|
| Shell/标签 | 首页→多模式新建→切签→关闭/重开 | 同内容不同文档、同文件去重、重命名、批量关闭取消、保存失败 |
| MD/MDX | 源码/渲染切换、输入/粘贴/公式→保存重开 | 未知/错误 MDX、原始片段保留、脚本不执行、旧代序列化不覆盖新文档 |
| LaTeX | 源码保存→编译→日志/预览，公式作为独立资产 | 缺引擎、坏输入、取消/超时、外部路径/网络、旧编译结果、最后有效 PDF |
| DOC | 段落/样式/表格/图片/公式→保存→目标应用重开 | 不支持特性/密码、字体替换、损坏输入、取消/保存失败、布局/批注修订差异 |
| Sheets | 选区→F2/公式栏→粘贴/填充→跨表→保存重开 | IME、Esc、引用/日期/循环/溢出、只读格/大范围、无双计算 |
| Slides | 选页/对象/文字→排序→单屏全屏放映→保存重开核对原有备注 | Esc 层级、对象/文字误操作、隐藏页/字体/媒体（E-69）、旧渲染帧、退出后恢复编辑焦点（E-08） |
| Draw/PDF | 普通多页/密码→能力提示→允许编辑→导出副本 | 混合PDF、签名/表单/扫描/字体/透明/批注、损坏页与导出失败 |
| ACP/Agent | 能力渲染→显式上下文→工具审批→写入/撤销 | 权限拒绝、取消/断连、迟到响应、陈旧选区/版本、跨文档/路径越界 |
| 原生体验 | Linux Wayland 主路径/X11 兼容、Windows 与 macOS 真窗口键鼠/IME/焦点/缩放/读屏 | X11/XWayland、真 Wayland compositor、Windows 与 macOS 分开留证；高 DPI、减少动效、窄窗/长标签、worker 崩溃恢复均按目标平台测 |

单次交付只按[执行记录](NEKOFFICE-DELIVERY.md)所列的实际命令、范围与结果认定；源码分析不是上游测试，历史 smoke 不证明新功能。

## 13. 来源与复核入口

- WPS：[标签栏](https://help.wps.cn/c/cjwt/2089974879076827138)、[功能区/状态栏](https://help.wps.cn/c/docs-ksrm/2104741989660086273)、[快速访问](https://help.wps.cn/c/docs-ksrm/2104741989408428034)。点击/右键/固定/拖动等以官方支持为参考；中键、默认双击行为不能无证据归到 WPS。
- Microsoft：[Excel 快捷键](https://support.microsoft.com/en-us/accessibility/excel/keyboard-shortcuts-in-excel)、[PowerPoint 编辑](https://support.microsoft.com/en-us/accessibility/powerpoint/use-keyboard-shortcuts-to-create-powerpoint-presentations)、[放映](https://support.microsoft.com/en-us/accessibility/powerpoint/use-keyboard-shortcuts-to-deliver-powerpoint-presentations)。
- LibreOffice：[Calc 快捷键](https://help.libreoffice.org/latest/en-US/text/scalc/04/01020000.html)、[幻灯片排序](https://help.libreoffice.org/latest/en-US/text/simpress/01/03100000.html)、[母版](https://help.libreoffice.org/latest/en-US/text/simpress/guide/masterpage.html)、[PDF 文字合并](https://help.libreoffice.org/latest/en-US/text/sdraw/01/consolidatetext.html)、[签署现有 PDF](https://help.libreoffice.org/latest/en-US/text/shared/01/signexistingpdf.html)。
- Wordcraft 固定版本：`docs/gaps.md`、`docs/file-format-parity.md`、`crates/docx/src/model_bridge.rs`、`crates/docx/tests/it/roundtrip.rs`；结合对应 craft-libs pin 阅读。
- Gridcraft 固定版本：`crates/model/src/store.rs`、`crates/calc/src/recalc.rs`、`crates/xlsx/src/ods.rs`、`crates/ui-egui/tests/it/clipboard.rs`、`docs/gaps.md`。
- Deckcraft 固定版本：`crates/model/src/resolve.rs`、`crates/render/src/lib.rs`、`crates/anim/src/show.rs`、`crates/engine/src/cmd/file.rs`、`crates/pptx/src/lib.rs`、`crates/ppt/src/lib.rs`。
- ElyOffice 固定版本：`README.zh-CN.md`、`crates/ely-lok/`、`crates/ely-ipc/`、`crates/ely-office/src/autosave.rs`；GPUI 与其 PDF 引擎不是本项目默认 UI/PDF 选择。
- LibreOffice 固定版本：`include/LibreOfficeKit/`、`desktop/source/lib/init.cxx`、`sd/source/filter/pdf/sdpdffilter.cxx`、`sdext/source/pdfimport/README.md`、`sd/qa/unit/SdrPdfImportTest.cxx`、`desktop/qa/desktop_lib/test_desktop_lib.cxx`。源码证据必须注明它对应的参考 commit，而不是泛指所有已发布版本。
