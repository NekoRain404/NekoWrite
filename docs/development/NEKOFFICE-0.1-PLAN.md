# NekoOffice 0.1 开发计划 · 0.9

2026-12-22 · Linux/Windows/macOS 桌面兼容目标，Linux 以 Wayland 为主路径 · 开发与验收基线，不是已发布能力表。

## 从这里开始

1. **用户已实测通过主 UI（包括同窗多标签和 Writer 三模式切换）。** §6 与附录 L 固定外壳交互参照，正式端用 NSH 原生实现、无 WebView。Linux 的 Wayland 是主运行目标，X11 保留为兼容目标；Windows/macOS 从 crate 边界、应用入口和进程/存储适配起点纳入相同产品目标，不能先做 Linux-only 核心后再字符串式移植。三平台实现和原生验收都仍未通过。
2. 按[交互、迁移与上游并入](NEKOFFICE-INTERACTION-AND-INTEGRATION.md)、[Agent 文档桥接](NEKOFFICE-AGENT-DOCUMENT-BRIDGE.md)、[LaTeX](NEKOFFICE-LATEX.md)、[个性化](NEKOFFICE-PERSONALIZATION.md)细化对应行为。上游来源见[参考登记](EXTERNAL-REFERENCES.md)，checkout 与取证版本分列。
3. §10 是唯一任务依赖表，§11.2 记录 Q1–Q5 与后续平台基线等已确认方向；看[执行记录](NEKOFFICE-DELIVERY.md)确认当前可派工项、文件边界、负责人、验证与偏差。2026-12-22 用户已确认完整引擎随包、统一改名、公式首批并优先原生 OMML、默认 Noto CJK 且可选系统字体；随后确认 Linux Wayland 主路径/X11 兼容及 Windows/macOS 从架构起点纳入。不再把已确认项列为等待答复，也不把方向确认当作实现通过。
4. 规划起点：`apps/desktop/` 与 `packages/` 是旧 NekoWite。`spikes/nekooffice-nsh-shell/`（含 adapter）与 `spikes/nekooffice-ratex/` 是历史 Linux GTK4 探针，当前真实窗口证据只走 X11/Xvfb。它们不代表 Wayland、Windows 或 macOS 适配。现有 NKO-100 入口也有非 Linux `compile_error!`；该代码只证明 Linux bootstrap，最终跨平台主线必须由 NKO-001 取证、NKO-119 提供 OS 端口、NKO-100 在 app 逐 target 接入。Shell/编辑器/ACP/LOK/格式往返均不得从截图、clone 或 X11 结果外推；下文新 app/crate/包目标仍为 planned，除非执行记录列出对应 OS 的真实证据。

## 0. 决策摘要

| ID | 决策 | 状态 |
|---|---|---|
| D1 | 生产端以 NSH 跨平台原生宿主实现，**Linux 主路径为真实 Wayland 会话，X11 为兼容目标；Windows 和 macOS 也是首批受支持桌面目标**。所有目标均不使用 WebView；各平台构建/真机验收未通过前不得称已支持 | 用户已定平台方向；NSH API、原生集成与三平台构建待验证 |
| D2 | Office 格式先以 **LibreOfficeKit（LOK）独立 worker** 为权威路径；Wordcraft/Gridcraft/Deckcraft 按功能层评估实质并入，变更后端前必须另过兼容/性能 Gate，不允许双写或双重计算 | LOK 基线已定；并入边界待验证 |
| D3 | 优先复用 ElyOffice 的 `ely-lok` 非视图路径与 `ely-ipc`，通过公开接口适配；需要时连同内部依赖整体移植，去掉 GPUI 宿主 | 方向已定；版本和接口待验 |
| D4 | Writer、Sheets、Slides + Draw/PDF 工作区；同窗共享 Home、Agent 入口和文档会话 | 已定 |
| D5 | Writer 有 **DOC、Markdown（MD/MDX）、LaTeX（`.tex`）** 三种模式；分别走 LOK、原生文本/富文本、TeX 路线，内部 `Note` kind 仍归 Writer 产品入口 | 用户已定；实现待验证 |
| D6 | 正式发行包默认带齐生产所需引擎：LOK/worker/filters 与受控 TeX worker/provider/bundle 随主包交付；不把引擎拆成用户必须另装的可选前置。精简包若未来存在，另行决策，不是当前基线 | 用户已定；包体、许可证、安装与真实引擎仍待验证 |
| D7 | Agent 复用 NekoWite 现有 Rust ACP 运行时；面板用 NSH 原生重写 | 已定 |
| D8 | Agent 交互借鉴 Zed 的线程/工具卡/权限/diff/MCP；界面原生重写并与文档命令、撤销和会话身份统一 | 已定 |
| D9 | NekoOffice 统一改名与身份迁移：显示名、identifier、crate/package、二进制、desktop/MIME/autostart/单实例/插件 ID 和数据目录全部切换到 NekoOffice 命名空间；采用版本化复制、校验、回退的迁移，不原位盲改旧数据。规范 canonical identifier 为 `dev.nekooffice.app` | 用户已定；迁移脚本、升级兼容和打包元数据仍待验证 |
| D10 | 支持 Linux（Wayland 主路径/X11 兼容）、Windows 和 macOS 桌面发行；移动端、云协作与宏仍非目标 | 用户已定平台范围；桌面/IME/沙箱/安装包的支持状态按各平台 Gate 逐一证明 |
| D11 | MD/MDX 公式继续优先 RaTeX；Slides 与 DOC 公式纳入首批，DOCX 优先以原生 OMML 实现。gtk4-rs 0.9 控件与 NSH 所用 0.11 不能直接同图链接，走适配器；“最好原生 OMML”是实现优先级，不是所有 LaTeX/格式已可无损转换的承诺，禁止静默栅格化 | 公式范围与优先级已定；Slides、DOC OMML 及显式兼容表示仍待真实往返验收 |
| D12 | 完整 `.tex` 是 Writer 的第三种模式；正式发行包默认带受控的嵌入式 Tectonic/TeX provider 与离线 bundle，系统 TeX 仅作为用户可选的额外 provider；源码编辑不以编译结果替代，编译/预览/错误定位独立验证 | 产品模式与交付方向已定；引擎实现、安全和真实文件仍待验证 |
| D13 | 实际交互：原 NekoWrite/NekoWite 是可优化的迁移资产而非必须照搬的标准；吸收 WPS / Microsoft Office / LibreOffice / ElyOffice 各自所长，按统一规则整合而非拼贴 | 用户已定 |
| D14 | DOC、Sheets、Slides 分别以 **Wordcraft、Gridcraft、Deckcraft** 为源码并入与优化对象；先固定版本、分离可复用内核与 NSH UI，再做 Gate；不等于整个上游 UI 可直接嵌入 | 用户指定；未合入 |
| D15 | PDF 引入 **LibreOffice Draw**；与 Office 导出 PDF、完整 `.tex` 编译 PDF 分开建模；编辑/导出/保真能力须逐项验证 | 用户已定；Draw/LOK 能力待验证 |
| D16 | 参考项目完整源码克隆到 `references/nekooffice/`，保留独立 `.git`、固定 commit；不参加 workspace、依赖安装或发布包；LibreOffice 不使用 sparse/partial checkout | 用户已定 |
| D17 | 主 UI 包括多标签与三模式已通过用户实测；文档完成一次独立完整审计并闭环修订后，启动依赖满足的无争议模块（§10.1 登记的可撤销早期开发例外除外） | 已定 |
| D18 | **能复用/并入则不重复造轮子**：先成熟模块 + 薄适配；不能薄适配时评估**整体迁移、重构和优化**，而不是直接放弃或只看外观；只有无合适实现才自研。旧 NekoWrite 也可优化，结果以数据保真、稳定性、性能与统一体验验收 | 用户已定 |
| D19 | **Zed ACP 不降级为 UI 参考**：复用既有 NekoWite ACP 运行时与正式协议/SDK，借鉴 Zed 的会话、能力驱动 UI、工具/权限/取消/恢复；把所有文档模式接入同一权限和撤销边界，UI 用 NSH 原生实现 | 用户强调；迁移待实施 |
| D20 | 多主题、多语言、多字体，优先运行时热切换；UI/源码显示设置与文档内容格式分离，不丢选区/撤销/未保存内容；默认随包提供 Noto CJK，用户可选择系统字体；引擎不能热刷时诚实提示并安全重载 | 用户已定；热切换与字体缓存能力待实施验证 |
| D21 | **设计来源分层**：主 UI/Shell/Home/导航/顶栏参考已审 H5 并由 NSH 实现；编辑器与 ACP **不以 H5 mock 为设计/验收依据**，按既有 NekoWrite、三 Craft、LOK/Draw/ElyOffice、Zed ACP 等现成项目并入优化、取长补短 | 用户明确 |
| D22 | **平台从开始就兼容**：业务状态/文档身份与 NSH 视图、OS API 解耦；Linux Wayland 主路径、X11 兼容；Windows/macOS 为受支持目标，路径/IPC/IME/字体/隔离/包各自验证，不允许 Linux 证据外推 | 用户已定平台范围；当前仅有 Linux GTK4/X11 探针，Wayland与Windows/macOS 未通过 |

> 状态词：**已定** = 用户确认的方向；**实现待验证** = 方向已冻结但代码、样本、包体或真实文件证据尚未通过。未拿到证据前，不把实现待验证项写成已完成。

### 阅读导航

| 需要什么 | 看哪里 |
|---|---|
| 产品范围/用户流程 | §1 |
| 进程与模块边界 | §2 |
| LOK 协议/tile/IME/保存/沙箱 | §3、附录 C |
| 文档/标签/存储/搜索 | §4、附录 F |
| Writer/Sheets/Slides 功能 | §5；最新实际交互/源码并入见 `NEKOFFICE-INTERACTION-AND-INTEGRATION.md` |
| LaTeX 文档与公式 | §5.5、`NEKOFFICE-LATEX.md` |
| 上游本地 clone 与固定版本 | `NEKOFFICE-INTERACTION-AND-INTEGRATION.md`、`EXTERNAL-REFERENCES.md` |
| Home/视觉/快捷键 | §6、附录 G；多主题/语言/字体与热切换见 `NEKOFFICE-PERSONALIZATION.md` |
| Agent 运行时/工具/权限 | §7、附录 H；可编辑中间文件与直接 Office 路径见 `NEKOFFICE-AGENT-DOCUMENT-BRIDGE.md` |
| 构建/CI/打包/更新 | §8、附录 I |
| 测试/门禁/兼容 | §9、附录 E |
| 阶段、依赖、任务验收、风险与决策 | §10、§11、附录 C/D、[执行记录](NEKOFFICE-DELIVERY.md) |
| 性能测量方法 | 附录 J |

> `Phase` 是实施阶段，`G` 是能力门；只用 `NKO-###` 派工。表格是目标范围而不是能力声明；专项规范负责行为细节、主计划负责范围和排序。出现冲突时冻结相关任务，主审修订并复核后再启用。

---

## 1. 产品需求

### 1.1 定位

NekoOffice 是**本地优先、Agent 原生的桌面办公套件**：

- 普通文件夹和通用格式（DOCX/ODT、MD/MDX、TeX、XLSX/ODS/CSV、PPTX/ODP、PDF）；不通过私有格式锁定用户。
- Linux（Wayland 主路径，X11 兼容）、Windows 与 macOS 为桌面兼容目标；目标 API、打包方式、CPU 架构/OS 最低版本由 NKO-001 依据 NSH 和依赖实际支持冻结，未经逐平台构建/运行 Gate 不宣称兼容。
- 无账号、无云同步、无遥测；断网可启动、编辑、保存、导出。
- 从 Agent 入口按明确目标和权限辅助编辑，提供可审查差异、撤销或可验证恢复路径；不以外部工具的自报结果为准。

### 1.2 用户与场景

| 用户 | 场景 | 完成条件 |
|---|---|---|
| 个人知识工作者 | 写报告、整理数据、做汇报 | 新建/打开/编辑/保存/导出 PDF；无需登录 |
| 开发者/小团队 | 本地文档 + Agent 辅助 | Agent 读当前文档、改选区/单元格/幻灯片；权限可控 |
| 从 NekoWite 迁移的用户 | Markdown/MDX 写作 | Markdown Note 仍可打开；引用/公式不丢 |

### 1.3 功能范围（按目标版本）

| 领域 | 0.1 目标（带 Gate 项不承诺批次） | 0.2 | 后续（0.3+） |
|---|---|---|---|
| Home | Writer 三模式 / Sheets / Slides / PDF 入口、最近/星标/模板/搜索/回收站、保存历史与恢复副本；同窗文档标签为基础交互 | 收藏夹、最近跨 vault | 自定义工作区 |
| Writer · DOC | DOCX/ODT 打开/编辑/保存、基础格式、查找、打印/PDF 导出；Wordcraft 并入边界单独验收 | 表格、图片、页眉页脚、批注/修订只读 | 修订编辑、邮件合并 |
| Writer · MD/MDX（内部 Note） | 迁移原 NekoWite 的实际写作、源码/渲染切换、往返保护与公式交互；不执行 JSX | MDX 扩展与引用逐项迁移 | 插件生态 |
| Writer · LaTeX | 默认随发行包提供受控编译引擎；源码、项目/编译/预览/日志按独立 Gate 与发布批次落地，不能用公式插入代替完整 `.tex` | 编号/交叉引用与项目体验完善 | 完整 TeX IDE 能力另排 |
| Sheets | XLSX/ODS 打开、编辑、原格式保存，公式、格式、查找、打印/PDF 导出；CSV 限单表导入导出并提示损失；WPS/Excel/Calc 交互与 Gridcraft 源码并入需单独过 Gate | 图表、筛选、冻结、透视只读 | 透视编辑、R 宏 |
| Slides | PPTX/ODP 打开/编辑/保存、文本/图片、缩略图、单屏全屏放映（含 E-69 离线媒体播放）、打印/PDF 导出；WPS/PowerPoint/Impress 交互与 Deckcraft 源码并入需单独过 Gate | 备注、母版、切换动画 | 双屏演讲者视图、复杂动画/媒体编辑 |
| Agent | 原生面板、会话、流式、工具卡、权限，分格式提案/审批与 Office 工作副本；原件外编须独占资格 | 文档工具全量、MCP、多模型 | 多 Agent 编排 |
| 公式 | MD/MDX 公式源保留与原生编辑；Slides 公式纳入首批；DOC 以原生 OMML 为默认目标，三者都要经过真实保存重开和兼容回读 | 编号、交叉引用 | OMML/MathML 互操作与损失另过对应 Gate |
| PDF · Draw | Draw 导入、按能力批注/对象编辑、导出副本与打印；保真、拒写和实际回读须过 G-PDF | 页面/对象操作按验证逐项开放 | 签名、表单、扫描/OCR 等未验证能力不承诺 |
| 设置 | 多主题/浅深/跟系统、多语言、多字体，优先热切换；作用域与回退见个性化规范 | 快捷键自定义、资源包扩展 | 插件管理 |
| 更新 | 手动检查、签名校验，自管组件试运行与失败回退；系统托管只提示 | 自动检查（默认关） | 增量更新 |

### 1.4 非目标

- 不承诺任意 OS/发行版版本、CPU 架构或 100% Microsoft Office 兼容；NKO-001 只在 Linux/Windows/macOS 三个已确定目标内冻结具体 OS minimum、CPU architecture、工具链和包格式，不得用技术未验为由静默删除某 OS。若某目标缺 NSH/引擎可行路径，应作为发布阻塞报告并取得新的明确产品决定。
- 不做云文档、账号、实时协作、应用商店、计费、移动端或宏/VBA。
- 生产端在 Linux、Windows、macOS 均不嵌入 WebView；H5 原型不进入任何平台发布包。
- 不承诺首版具备完整 TeX IDE；DOC 原生 OMML、Slides 公式和嵌入式编译引擎已经进入目标范围，但在真实文件往返、沙箱和安装包门通过前不得宣称完成。编译须禁用 shell escape，并用 OS 沙箱限制网络、路径和资源；任何失败只能停用未通过能力，不能静默以图片公式或系统环境替代已承诺的默认表示。

### 1.5 用户流程

**F1 首次启动**

1. 启动 NSH app → 先过 §2.3 数据根检查（升级时在原生窗口确认迁移）→ 校验随包引擎清单、完整性和版本握手；缺件或不匹配时对应能力禁用并给修复路径，Home/源码仍可用，但该包不能通过完整发行验收；不把系统 PATH 当默认引擎来源。
2. 恢复上次 vault；无 vault 显示 Home 的“打开文件夹/新建”。
3. 显示最近文件（本地记录）；无网络也可用。
4. 退出时保存窗口状态与最近列表。

**F2 新建文档**

1. Home → 新建 → Writer（DOC / Markdown〔MD、MDX〕 / LaTeX）、Sheets、Slides；PDF 是打开/处理入口，模板必须说明将创建的模式。
2. 新建独立未命名会话，首次保存选择目录并检查重名；Document / Note / Tex 在同一 Writer 入口下，不能改后缀强转。模板来源不作为保存目标。
3. 在同一窗口加入文档标签；常驻首页/模板仍可切换，重复打开按文档身份激活已有标签，首次输入进入 dirty。
4. 手动保存文档、自动写恢复点是两件事；成功更新保存状态/最近记录，失败保留编辑态并提供重试/另存，不能误报已保存。

**F3 打开现有文件**

1. Home 最近/文件树/系统打开方式 → 扩展名提供候选，实际解析器验证类型；歧义或不匹配提示，不按错误过滤器覆盖。
2. 缺失引擎只禁用依赖它的能力，Home、源码和设置仍可用。
3. 文本路径读入源并恢复视图；Office 由 worker 打开，等能力与首帧确认才开放编辑；Draw 另验页级/对象能力。
4. 外部修改 → watcher 触发冲突提示：重载/保留本地/另存。

**F4 Agent 编辑表格**

1. 用户在 Sheets 选中 `B4:D9`，Agent 面板 输入“把差额列标红，并汇总到合计”。
2. Agent 请求 `sheet.readRange`（只读，已授权）→ 读取值/公式。
3. Agent 请求 `sheet.writeRange`/`sheet.setFormat`（写，需授权）→ 显示预览 diff。
4. 审核影响范围，宿主重新校验文档/版本/权限，再按批准批次执行；默认仅本次，后端支持时形成单次撤销组。
5. 拒绝或提交前失败不写入；中断后对账并可恢复，记录真实结果。结构化工具与文件两种路线见 §7。

**F5 保存/崩溃恢复**

1. 输入 → 脏标记；自动保存间隔（默认 30s）只写恢复点，不覆盖用户文件，除非用户保存。
2. 手动保存 → 按 §3.7 由目标 OS 文件适配器验证候选、执行持久化屏障、安全原子提交与回读；保留原格式过滤器。无法证明安全替换时要求另存，提交结果不明先对账。
3. worker 崩溃 → 停止新写入，显示最后可恢复版本和可能缺失的时间段；重建 worker 后由用户确认恢复，不把恢复点静默覆盖到原件。
4. app 崩溃 → 下次启动由 101 在 129 选定数据根后、重开同一文档前显示恢复选择。106 只枚举并校验该根的恢复点；锁定内容先解锁，不可读不能当成没有恢复点。
5. 两种故障共用 101 的原生恢复面板。显示文档、时间及可恢复版本；恢复时经 102 核对文档、打开身份与恢复点版本，按格式端口读入未保存的独立副本，不覆盖原件；明确丢弃并由 106 持久化确认后才不再提示。稍后处理、对账未决、恢复或记录失败均保留恢复点和可重试入口。过期答复不得作用于新会话。worker 断连由 116 上报，130 负责隔离重启和重新握手，未就绪前保留提示并阻止依赖该 worker 的恢复写入。

**F6 导出/打印**

1. DOC/Sheets/Slides 由对应 owner 导出 PDF 副本；PDF 会话经 126 按 Draw 能力另存 PDF 副本，拒绝原件及别名。Markdown、TeX 预览与任意 PDF 导入各自独立。各格式导出与跨格式入口由 NKO-125 接线，失败路径见 E-67。
2. 打印 → 通过目标 OS 原生打印对话框/print service，或先导出 PDF 副本再打印；Linux `lp` 是候选 adapter 之一，Windows/macOS 路径按 NKO-119 验证；纸张按文档设置。导出与打印由 NKO-125 负责产品调用，平台能力由 NKO-119 提供，失败路径见 E-68。
3. 导出失败不替换已有文件；打印失败保留已成功导出的副本，提示阶段与路径。

**F7 更新**

1. 手动检查 → NKO-124 读取独立签名 manifest（app + engine 分开）。
2. 下载 → 校验签名/哈希与目标版本兼容性 → 提示重启；自管版本由独立启动器试运行并确认，激活失败按 §8.5 回退；包管理器持有的组件只提示。
3. 引擎版本不匹配 → 拒绝启动该引擎，提示更新引擎；更新失败不破坏当前 app/engine。

### 1.6 UX 规则

- **键盘**：所有主要操作可达；`Primary+K` 搜索、`Primary+N` 新建、`Primary+S` 保存、`Primary+W` 关闭标签、`Primary+Shift+P` 命令面板、`Esc` 关闭浮层。`Primary` 在 Linux/Windows 映射为 Ctrl，在 macOS 映射为 Command（`Alt` 映射为 Option）；按平台系统保留键进行冲突检查。NKO-123 负责真实原生映射与跨平台验收。
- **动效**：只用现有 motion token；面板淡入淡出 + 轻微位移；对话框 1.5% scale；减少动效只跟随系统，不提供应用内反向覆盖；正文不在动画容器内缩放。
- **无障碍**：焦点可见、对话框焦点陷阱、原生平台可访问树与角色/状态；屏幕阅读器朗读工具卡状态；表格/幻灯片有可访问名称。Linux GTK/AT-SPI 是 Linux adapter 细节，不替代 Windows/macOS 各自的 native accessibility 验收。
- **i18n**：en / zh-CN / zh-TW / ja / ko / es 为目标；内置完整包缺键 CI 失败，运行时逐键回退，损坏候选不发布。界面日期/数字按 locale，文档语义不变。
- **本地优先**：不请求网络即可启动；不加载 CDN；默认随包 Noto CJK，用户可选系统字体，系统未装 CJK 字体也须可用。

### 1.7 成功指标（0.1 验收；暂定目标）

> 以下数值为**暂定目标**，除“测试中无静默丢失/未授权写入 0”这类安全底线外，均须由 NKO-017 在真机实测后校准；未测前不构成产品承诺。兼容样本的“≥95%”需先定义样本集与判据。

| 指标 | 目标 | 测量方式 |
|---|---|---|
| 首次可操作 | 冷启动 ≤10s；热启动 ≤2s 到 Home | 真机计时（NKO-017 校准） |
| 打开到可编辑 | 样本 ≤2s（10k 行表 ≤1s 首屏） | 首 tile/光标 |
| 数据安全 | 无静默丢失；故障恢复到最后验证点并报告差额 | 故障注入 |
| 保存成功 | 正常/只读/磁盘满路径均有明确结果 | 测试矩阵 |
| 兼容样本 | ≥95% 通过；无“修复”提示（样本集待定） | 兼容矩阵 |
| Agent 安全 | 宿主与隔离进程未授权写入 0；批准批次可撤销或可恢复 | 审计/测试 |
| 稳定性 | beta 自愿诊断中 crash-free ≥99.5%（暂定） | 可选诊断 |
| 包体 | 核心 ≤80MB（暂定）；引擎记录 | `du` |
| 可访问性 | 键盘全流程；对比度达标 | 手动/工具 |

> 无遥测：稳定性数据只来自 beta 用户显式开启的诊断或本地测试，不默认上传。

---

## 2. 架构

### 2.1 进程/线程模型

```
┌────────────────────────────── NekoOffice（NSH app，主进程） ────────────────────────────────┐
│ UI 线程：NSH native view；Linux Wayland 主路径/X11 兼容、Windows、macOS host 原生接入         │
│ 共同业务层：Home / 标签 / 命令 / Agent UI / 文档视图状态；不直接依赖 OS API                │
│ Rust 后台任务：文档队列、文件事务、watch、索引、ACP runtime、字体/更新资源                 │
│ 平台 adapter：文件选择/原子替换/权限路径/字体/可访问树/IPC/子进程监督与系统 sandbox │
│ ACP 子进程：Agent CLI；安全隔离按各已验证 OS backend 实现，不把 bwrap 当通用方案             │
│ TeX worker：随包受控 provider/离线 bundle，按 OS adapter 启动与监督                         │
└──────────────────────────────────────┬─────────────────────────────────────────────────────┘
                                       │ per-platform authenticated local endpoint
                                       │ POSIX local endpoint candidate; Windows IPC/auth via NKO-119
                                       ▼
┌────────────────────────────── nekooffice-lok-worker（独立进程） ─────────────────────────────┐
│ 单线程 LOK 循环；文件/动态库/临时目录经 OS adapter，worker 仅持有本任务所需最小权限          │
│ 每文档一个渲染上下文；tile 缓存；字体代际；崩溃隔离、取消与可对账恢复                      │
└──────────────────────────────────────┬─────────────────────────────────────────────────────┘
                                       ▼
                  LibreOfficeKit（固定版本/补丁，按选定 OS target 构建并随包）
```

- 共同服务只依赖 OS-neutral ports；只有平台 adapter 触碰目标选择的 native UI/OS APIs（例如 Linux GTK 或经取证选定的 Windows/macOS host）、路径与 ACL、原生文件对话框、字体枚举、IPC endpoint、打印和进程控制。OS-specific glue 不得渗入文档状态机或改写文件语义。
- Linux 以真实 Wayland compositor 为主路径；X11/XWayland 兼容性另列。Xvfb、AT-SPI 或 X11 ClientMessage 只能证明对应 X11 流程。
- Windows/macOS 共享同一产品 API，但各自打开/保存、IME/文本服务、快捷键、剪贴板、HiDPI、字体、单实例、worker 与 sandbox 均需本机验证；NKO-119 实现平台 adapter ports，NKO-123 接入真实控件并对 native runner 取证，不能由 Linux GTK 结果外推。NKO-001 先实测 NSH target/API、OS/toolchain 下限与 CPU 架构；不可从当前 `nsh-platform-linux` 已通过推断另外两平台可编译。
- LOK 单线程和 wire 语义保持不变。Unix socket 的私有目录权限仅适用于 POSIX；Windows transport/endpoint ACL/进程身份在 NKO-119 验证，禁止把 IPC 迁到不带身份与权限检查的普通 TCP。

### 2.2 Crate / 模块

| crate | 职责 | 依赖 | 来源 |
|---|---|---|---|
| `nekooffice-app` | NSH 入口、窗口、Home、菜单、托盘、更新、设置与 composition root | `nekooffice-docs`, `nekooffice-storage`, `nekooffice-migration`, `nekooffice-agent`, `nekooffice-agent-ui`, `nekooffice-agent-documents`, `nekooffice-note`, `nekooffice-writer`, `nekooffice-sheets`, `nekooffice-slides`, `nekooffice-pdf`, `nekooffice-tex`, `nekooffice-math-ui`, `nekooffice-lok-view`, `nekooffice-platform`, `nekooffice-engine-pack` | 新写 |
| `nekooffice-docs` | 文档身份、会话状态机、命令/保存/撤销端口 | 不依赖具体引擎、存储、UI | 迁移 NekoWite tabs/session 规则 |
| `nekooffice-lok` | worker 客户端、IPC、命令、tile 协议、输入转发；transport 经平台端口注入 | `ely-lok` 核心（MIT） | 复用/改写 |
| `nekooffice-lok-view` | NSH 原生 tile 视图与平台输入适配；Linux GTK4 仅为当前已探测路径 | `nekooffice-lok`、`nekooffice-platform` | 新写，参考 `crates/ely-lok/src/view.rs`；Wayland/Windows/macOS 逐平台验收 |
| `nekooffice-lok-protocol` | NKO-120 资格/生产 supervisor 共享纯协议 DTO 层（frame/identity/lifecycle/timeouts/host envelope/leftover 脱敏、`Sha256Digest`）；无 UI/localization/platform 依赖 | std、`sha2`（固定 feature） | 新写；NKO-120 冻结卡 rev5（2026-12-26），实现前按卡 HOLD 登记 workspace；实现 owner = lok-protocol 实现 owner；Cargo.lock 串行 owner = integration owner（primary agent）；卡序：protocol → supervisor |
| `nekooffice-lok-supervisor` | 独立 LOK worker supervisor 进程（userns/mountns/seccomp/limits/进程树 stop/清理；自有 lints 与 `namespace.rs` 单一 unsafe 例外） | `nekooffice-lok-protocol`、`rustix`（固定 features） | 新写；NKO-120 冻结卡 rev5（2026-12-26），实现前按卡 HOLD；实现 owner = lok-supervisor 实现 owner（`namespace.rs` 单一 unsafe 须先过非作者安全审查）；Cargo.lock 串行 owner = integration owner（primary agent）；卡序：protocol → supervisor |
| `nekooffice-platform` | OS ports/adapters for native window lifecycle, accessible tree/roles, file dialogs, atomic replacement/permissions, system appearance/locale/reduced-motion preferences, fonts, authenticated local IPC, process supervision/sandbox, print services, media playback/decoder lifecycle, update staging/trial supervision/atomic replacement and formula rendering surface; native system notifications are deferred beyond 0.1 with no 0.1 task/E consumer | Per-target NSH host/backend APIs, gated by 001/119 | New; only explicit OS behavior here |
| `nekooffice-agent` | ACP 会话、权限、工具、事件、恢复 | `agent-client-protocol`、platform process ports | 迁移 NekoWite `agent_runtime` |
| `nekooffice-agent-ui` | NSH 原生 Agent 面板、工具卡、diff、权限 | `nekooffice-agent` | 新写，参考 Zed `agent_ui` |
| `nekooffice-agent-documents` | 受限快照、文件包、提案、外编协调 | docs 端口 | 复用会话及引擎命令，见桥接规范 |
| `nekooffice-note` | MD/MDX 封套、源码与渲染映射 | docs、math | editor-core 语义与语料 |
| `nekooffice-writer`、`nekooffice-sheets`、`nekooffice-slides` | 各格式命令和视图状态 | docs、选定引擎适配器 | LOK 基线，三 Craft 逐域并入 |
| `nekooffice-math` | 公式模型、RaTeX 渲染/缓存、SVG/PNG、错误 | `ratex-*`（MIT） | 新写 |
| `nekooffice-math-ui` | 公式对话框、目标平台原生绘制控件适配、插入/更新 | `nekooffice-math`、`nekooffice-platform` | 新写；Linux GTK 探针不等于其他 OS 已接通 |
| `nekooffice-tex` | `.tex` 项目、`TexCompiler`、日志解析 | app 注入的 compiler ports | 新写 |
| `nekooffice-tex-worker` | 独立 TeX 编译进程，随完整发行包交付 | Tectonic/经验证系统 TeX，platform process ports | 新写 |
| `nekooffice-storage` | vault、路径策略、Stronghold、恢复点、SQLite（如需） | — | 迁移 NekoWite `storage`/`domain` |
| `nekooffice-migration` | 版本化旧数据副本迁移、校验/切换、幂等与回退；只读旧根 | storage 端口与注入的身份映射值；不反向依赖 app、UI 或具体全局路径 | 118 实施，129 从原生启动入口调用 |
| `nekooffice-providers` | optional network-provider integration, explicitly deferred beyond 0.1; do not create or link this crate until a product task and security/data policy are approved | No 0.1 consumer | Deferred; ACP CLI support remains in `nekooffice-agent` |
| `nekooffice-pdf` | Draw/PDF 文档会话、能力提示、编辑/批注与导出 | LOK/Draw；按 NKO-011 验证 | 新写/复用引擎 |
| `nekooffice-engine-pack` | 引擎包 manifest、发现、资源与 ABI 兼容性校验；不负责下载安装 | — | 127 定义，130 启动自检、124 更新和 501 打包消费 |
| `nekooffice-platform-fs` | host-free Linux engine-pack 安全文件原语共享层（relative-file/stat_signature/重解析 + `LinuxPackageRoot`）；`nekooffice-platform` re-export 同一实现 | `nekooffice-engine-pack`、`rustix`（fs）、`sha2`、std | 新写；NKO-119 扩展 / NKO-124 前置冻结卡 v4（2026-12-26）；卡 A（先，卡 B 前置）；实现 owner = platform-fs 实现 owner；Cargo.lock 串行 owner = integration owner（primary agent） |
| `nekooffice-update` | 引擎更新清单内容完整性验证 CLI（`update_launcher verify-engine-pack` 技术前置）：Ed25519 验签、canonical/兼容性/资源校验；不激活/不写槽位；无 app/NSH/GTK 依赖 | `nekooffice-platform-fs`、`nekooffice-engine-pack`、`ring`、std | 新写；NKO-124 前置冻结卡 v4 卡 B（2026-12-26）；卡 B（后，卡 A 合并后）；实现 owner = update CLI 实现 owner；Cargo.lock 串行 owner = integration owner（primary agent） |

> **依赖方向**：app 只作 composition root，组装上述 feature/service crates 与具体平台 adapter；服务面向 docs/storage 领域端口，adapter 实现端口。UI 发意图、订阅不可变快照，不持有第二份文档；存储管策略与事务，worker 管引擎，platform adapter 封装 OS/native-host API。只有 adapter 可触碰经 NKO-001/119 取证选定的 target-native UI/API；后端不能反向读取窗口状态。`nekooffice-providers` 在 0.1 不建、不链接，直到有批准的产品任务。每个已纳入计划的 crate 都必须有 §10.2 的生产消费者和非作者 reviewer。

### 2.3 启动/关闭序列

**启动**

自管更新的试运行先过 §8.5 启动器检查；试运行只在隔离副本完成步骤 1–5 与原生首帧自检，不消费真实打开请求、不替用户确认迁移、不进入正常服务。以下为普通启动；普通启动的引擎降级不能作为试运行通过依据。

1. 解析命令行和文件关联（0.1 不开放独立多窗口，收到 `--new-window` 明示不支持，可改用同窗打开）；由单实例主进程暂存打开意图，尚不打开文件、不建默认空库。其他实例只转交，不并发迁移。
2. **先确定唯一可用数据根（NKO-129 → NKO-118，附录 I-5）**。用随包默认资源显示原生启动窗口；只读探测已发布根、迁移日志与已登记旧根的存在性。无任何数据且无待对账状态才可新建；已完成迁移直接复核并复用新根，不能因保留旧副本反复询问。无法判定不是“无数据”。
3. 若需迁移，展示来源、目标和影响；确认后才由 118 读取源内容、复制、校验与切换。取消、冲突、不可读、解锁失败或提交不明均停在可重试/恢复/退出的启动页，保留两侧数据，不写默认设置、不记迁移成功。重启先对账，再决定是否重试；旧实例仍可写时禁止切换。
4. 只有取得已验证根，才加载设置（主题、语言、最近 vault、窗口状态），接通正常服务；后续所有窗口复用该选择。未通过启动页退出不执行通常的会话持久化。
5. **NKO-130 启动自检**：数据根就绪后由 app 通过 127 校验包内清单、资源、目标和版本。校验通过且隔离合格才经 116/108 对 Office/TeX worker 分别握手。后台检查期间对应命令默认禁用，按引擎及本次启动代次接收结果；缺件、损坏、握手失败或超时只禁相关能力，给出修复路径。Home 与无需 worker 的源码模式独立就绪；恢复时未就绪的标签保留占位，禁止绕过检查打开文件。
6. 恢复 vault、最近文件、标签 session（按 kind）；恢复失败的标签保留占位。129 在根已验证且 Home 就绪后才按接收顺序交付请求；123 只转交、不再开第二条处理路径。按请求 ID 去重，同一文档按稳定身份激活已有标签；待引擎就绪的请求只绑定原占位签，失败须可见，已关闭或被替换的占位签不接受迟到结果。
7. 启动 ACP runtime、watch、搜索索引（后台）；显示 Home 或目标标签。冷/热启动基线与需用户确认的迁移耗时分开报告。

**待开请求与占位签（E-01–03、26、59）**：129 生成或转交稳定 `requestId`，101 把恢复、文件关联和命令行入口合并到同一打开流程。已有文档只激活；新请求由 102 分配占位签的 `openId` 和尝试代次，状态为等待、加载、成功或失败，成功前不可编辑/保存。130 收到引擎结果后经 101 调用同一格式打开端口；失败保留原因及重试/关闭。102 在队列内核对 `(requestId, openId, attempt)`，130 另核引擎代次；重试更新尝试，关闭或替换立即作废旧票据，迟到成功只释放旧句柄，迟到失败不污染新签。切签不取消原请求，也不因后台完成抢焦点。格式 owner 提供打开/释放端口，不承担启动队列。

**关闭**

1. 冻结关闭目标，先结清输入和进行中的写入/外编，对每个 dirty 目标询问保存、丢弃或取消。
2. 保存失败、用户取消、新输入或版本变化则中止关闭，仍存活会话恢复服务。丢弃不触发保存。
3. 只有明确处理完成才取消余下请求、停止恢复任务并关闭对应文档，最后退出 worker。提交结果不明先对账，不能强杀后声称成功。
4. 保存可恢复的窗口/会话元数据；持久化失败可见，明确放弃的草稿不复活。

### 2.4 错误与恢复

- **错误类型**：`EngineMissing`、`EngineVersionMismatch`、`WorkerCrashed`、`OpenFailed`、`SaveFailed`、`PermissionDenied`、`PathOutsideVault`、`Busy`、`Unsupported`。
- 每个错误有用户可读文案 + 可选操作（修复安装/重试/另存/复制详情）。
- worker 崩溃：目标 3 秒内重启一次（暂定）；按 F5 提供恢复选择；连续两次失败则停用引擎并提示。
- 保存失败：保留内存编辑、提供另存路径、写日志；不丢内容。

### 2.5 性能预算（暂定目标，NKO-017 实测后校准）

> 下表不是已验证结果，也不是发布承诺。NKO-017 按 Linux X11、Linux Wayland、Windows、macOS 分别记录基线和设备/OS/compositor（Wayland/X11、Release、原生窗口），G0 再按实测把“暂定”改为“验收目标”或修订；未测前不得引用为达标证据。性能数字与 §1.7 保持一致。

| 指标 | 暂定目标（NKO-017 实测后校准） | 测量 |
|---|---|---|
| 冷启动到 Home | ≤ 10s（首帧）；热启动 ≤ 2s | Linux Wayland/X11、Windows、macOS 原生窗口分别实测，Release，中位数 |
| 打开 10k 行 XLSX 首屏 | ≤ 1s | 首 tile 可见 |
| tile 首帧 | ≤ 300ms | 当前 OS adapter transport → 原生绘制 |
| 输入回显 | ≤ 50ms p95 | 平台 IME/key event → tile 更新 |
| 滚动/拖拽 | ≥ 30fps（目标 60，待测） | 按每个 OS/compositor 采帧；只比同类设备/缩放 |
| 空闲 CPU | < 1% | 无动画/无 Agent |
| 主进程内存 | ≤ 300MB（无引擎，暂定） | RSS per target |
| worker 内存 | 先记录基线；不预设上限 | RSS per target |
| 核心包 | ≤ 80MB（暂定） | 各 OS artifact 分列，不与 engine bundle 混记 |
| 引擎包 | 记录实际；暂定目标 ≤ 450MB（压缩后） | 每个 OS 完整 package 的实际 bundled resources 分列 |

---

## 3. LOK 内核

### 3.1 版本与构建

- 取证基线和最新 checkout 见交互规范 §2。ElyOffice 0.1.22 最新研究快照 `ff46e5a6` 仍固定 LibreOffice 26.2.6.3（`8221e31b3ac356a1623c672912a3d2b492f7e3d1`，补丁编号到 0254，实际 246 个）；不是 `libreoffice-core` 开发分支。NKO-015 先锁定候选二进制、源码和补丁清单，未验证不作产品 pin。
- `crates/ely-lok/src/ffi.rs` 用 `repr(C)` 映射 LOK C ABI 函数表；按对应头文件、结构大小与槽位复核，版本不匹配拒绝加载。FFI 只留在 worker 适配边界。
- 旧 glibc 容器构建只作对照；Linux GTK 和 LOK 各自基线需在真实发行版复验，不能从 AlmaLinux 8 推出宿主可用。Windows/macOS 的 LOK/worker 构建与 ABI/动态库布局须由目标构建证明。清单记录 worker、LOK、过滤器、字体、ABI、补丁与完整性信息；Q1 已确认完整引擎默认随包，实际内部路径与装载仍由 501 验收。

### 3.2 Worker IPC

**先复用再扩展**。`elyoffice@ff46e5a6` 的 `crates/ely-ipc/src/lib.rs` 已有小端 `payload_len:u32, tag:u8, request_id:u64, payload`，有效载荷上限 64 MiB，`0` 为无请求事件。`crates/ely-lok/src/ipc.rs` 定义 `WIRE=13`；握手逻辑见 `crates/ely-lok/src/handshake.rs`。复用非 view 客户端和 worker 配对，不将内部模块当公共 crate；**不另造 JSON 线协议**。

1. Endpoint 由 `nekooffice-platform` 的 `AuthenticatedLocalEndpoint` port 提供。Linux 的 `XDG_RUNTIME_DIR` 私有目录（0700）仅为当前 POSIX/Linux 候选实现；macOS IPC path/identity checks 与 Windows transport/ACL 由 NKO-119 取证并定案。三者均须核实双方进程身份、端点权限、版本和握手；不允许把本地 IPC 降为普通 TCP 或无 ACL/身份检查的 named pipe/socket。
2. 宿主请求表绑定非零 id、worker 世代、session、文档句柄、revision、截止时间；复用 `EXPECT/REVISION` 前验证该操作是否真的支持条件写。解析前限制帧和像素尺寸、拒绝坏标签/截断/错配响应；限制并发 tile（初值 8），优先输入与保存。普通请求 30s、开存 120s 为初始预算。
3. 取消未发送请求，已发送的读丢弃过期结果；已发送写不能只凭超时推断未落地，进入对账。worker 死亡使整代失效，重启不能沿用旧句柄。wire 语义可跨平台复用，transport 和 OS 身份/权限为 adapter 责任；新增 wire 能力必须成对升级、旧版拒绝并可回退，先证明原接口不足。

`ely-ipc` 提供分帧；端点传输属于 `ely-lok`。POSIX 和 Windows 分别对照 `crates/ely-lok/src/endpoint/unix.rs` 与 `crates/ely-lok/src/endpoint/windows.rs`。参考实现不是产品运行证据，不能由 Linux 路径推断 Windows 可用或 macOS 进程身份与端点权限已达标。NKO-119 先对照每个目标平台的真实 API 与 NSH target；NKO-120 验证 worker、ACP/TeX 子进程在目标 OS 上的实际限制和终止语义。未通过的平台保持相应不可信操作禁用。

**下面是宿主语义操作与参数，不是 wire tag/JSON 标准**；每项须映射到上述公开 API 并验证支持，否则返回 `Unsupported`，不能直接把表中名称发给上游。


| op | 方向 | payload | 说明 |
|---|---|---|---|
| 连接并探测 | 双向 | 版本、内核身份、探针结果 | 能力交集，不支持即禁用 |
| `OPEN` | app→worker | `{path, format?, read_only?, password?}` | 打开文档；返回 `{doc, kind, parts}` |
| `CLOSE` | app→worker | `{doc}` | 关闭 |
| `SIZE` | app→worker | `{doc}` | 文档/当前 part 尺寸（twips） |
| `PARTS` / `PART_INFO` | app→worker | `{doc}` | 工作表/幻灯片列表 |
| `SET_PART` | app→worker | `{doc, part}` | 切换 sheet/slide |
| `PAINT_RECT` | app→worker | `{doc, x, y, w, h, px_w, px_h, generation}` | 返回 BGRA tile(s) |
| `PAINT_PART` | app→worker | `{doc, part, px_w, px_h}` | 缩略图/整页 |
| `SET_ZOOM` / `SET_VISIBLE_AREA` | app→worker | `{doc, zoom, x, y, w, h}` | 缩放/可视区 |
| `POST_MOUSE` | app→worker | `{doc, type, x, y, count, buttons, mods}` | 指针 |
| `POST_KEY` | app→worker | `{doc, type, char, key, mods}` | 键盘 |
| `POST_TEXT` | app→worker | `{doc, type, text}` | IME composing/commit |
| `POST_UNO` | app→worker | `{doc, command, args?, notify?}` | 白名单 UNO 命令 |
| `SET_SELECTION` | app→worker | `{doc, kind, x, y}` | 图形/文本选区 |
| `COPY` / `PASTE` | app→worker | `{doc, mime?}` | 剪贴板 |
| `SAVE` / `SAVE_AS` | app→worker | `{doc, path?, format?, options?}` | 仅序列化至授权临时目标；宿主提交 |
| `EXPORT_PDF` | app→worker | `{doc, path, options}` | PDF |
| `FONTS_MISSING` | worker→app | `{doc, missing[], substituted[]}` | 字体 |
| `EVENT` | worker→app | `{kind: tile / status / command / crash, ...}` | 异步 |
| `PING` / `SHUTDOWN` | 双向 | — | 健康/退出 |

**宿主错误**：`BadRequest`、`NotFound`、`Busy`、`Unsupported`、`Io`、`Password`、`VersionMismatch`、`Crashed`、`Timeout`、`Permission`、`Stale`、`OutcomeUnknown`。错误带阶段与重试策略，UI 按 message id 格式化，不记录内容或密码。

### 3.3 Tile 管线

- tile 尺寸：`3840 twips`（与 `ely-lok` 的 `TILE_TWIPS` 一致），在 96dpi/100% 下约 256px；实际像素由 `zoom × dpi` 决定。
- 像素格式：**BGRA8888，premultiplied alpha**（与 Cairo ARGB32 对齐；以 `ely-lok` 实测校验）；协议固定 `format=BGRA8888`，未来可协商。
- 宿主为每个任务绑定 `(workerGeneration, sessionId, doc, revision, part, zoom, dpi, fontGeneration, tile, viewportGeneration)`；复用像素必须匹配内容、位置、缩放和资源版本。只发布当前视口请求，尊重 worker 脏区通知；LRU 初值每文档 64 MiB，另设全局上限。
- 滚动/缩放：app 计算可视 tile 集合，发 `PAINT_RECT`；worker 返回；app 不重绘未变 tile。
- 缩略图：`PAINT_PART` 渲染整页到较小尺寸；用于 Home/缩略图条；限流（首批每文档最多 4 次/秒，滚动合并）。

### 3.4 原生 tile 组件（nshm）

> NKO-005 对比两种方案。NSH 0.10.1 已有 `NativeComponent` 公式适配探针，但不证明原始 tile、输入或跟随滚动已可用。

**为什么优先评估方案 A**：若按当前假设 NSH Canvas 不能接收原始像素或逐帧 PNG 编码开销过大，则需原生 tile 组件。NKO-005 比较两条：

- **A（首选方案，须按平台验证）**：NSH 原生组件；共同交互端口不暴露 UI 类型，当前 Linux spike 用 GTK4 `DrawingArea` + `GdkMemoryTexture`/Cairo 绘制可见 tile：
  - `struct LokTileView { worker, doc, viewport, tiles: HashMap<TileKey, NativeTile>, generation }` 是跨 adapter 的逻辑形状，不是既有生产 API。
  - Linux GTK adapter 可复用 native texture 绘制并让滚动只移动纹理；Windows/macOS 表面/纹理 API 要等 NKO-119 取证后实现，不把 GTK widget 编进共同模型。
  - 平台输入/IME/选区分别走 adapter 与稳定文档输入端口，不把 Linux GTK event/controller 类型放入共同模型。
- **B**：给 NSH 上游补原始像素 Canvas 支持并复用 NSH Canvas；在每个平台对编译、性能、输入法和维护边界独立取证。

NKO-005 同机比较 tile 延迟、输入延迟、内存、维护量，并按 Linux Wayland、Linux X11、Windows、macOS 分列。不可用的路线给 API 或编译证据，不为对比而维护第二套产品画布。Xvfb 只能作为 X11 证据，不能替代 Wayland compositor 或 Windows/macOS 真机。

### 3.5 输入/IME/选区

- **指针**：platform view 把物理坐标归一为共同的逻辑像素坐标，再扣页原点并加视口偏移，按当前缩放转 twips；反向映射共用变换。Wayland、X11、Windows/macOS 的 scale、滚动、冻结窗格均分别回归。
- **键盘**：各 OS adapter 映射平台 key/modifier 到稳定宿主命令；快捷键和系统保留组合在该平台实测，不把 GTK keyval 当共同协议。
- **IME**：平台原生文本输入 API 负责 preedit/commit/cancel；共同层只接收带 session/control generation 的文本事件并按安全点提交。NKO-006 覆盖 Linux Wayland、Linux X11、Windows 与 macOS 的输入法/文本服务；X11 测试不代表 Wayland，单纯键盘合成也不代表中文 IME。
- **选区**：worker 返回 selection（文本/图形/单元格）逻辑坐标；平台 view 绘制选区/手柄/光标；拖动发 `SET_SELECTION`。
- **剪贴板**：OS adapter 负责 MIME/bytes 与权限；LOK `COPY`/`PASTE` 仍经唯一文档 owner，HTML/RTF/图片按实际支持矩阵。
- **滚动**：platform view 将原生滚动/触控板事件转可视区更新 + tile 请求；动量与缩放分别验，不假设 GTK 行为适用于所有系统。
- **触摸板/触屏**：属于各 OS 的后续能力；首批仍须在每个目标通过其键鼠/IME主路径。

### 3.6 命令白名单

以下为候选映射而非可用性声明；UI 与 Agent 通过文档命令服务调用，LOK 适配器对照实际 `commands` 和内核逐项验证命令、参数、状态与结果。不可直发任意 UNO。

| 组 | 示例命令 | 参数 |
|---|---|---|
| 文本 | `.uno:Bold`, `.uno:Italic`, `.uno:Underline`, `.uno:FontHeight` | 布尔/点数 |
| 段落 | `.uno:LeftPara`, `.uno:CenterPara`, `.uno:DefaultPara` | — |
| 列表 | `.uno:NumberingStart`, `.uno:Bullet` | 级别/样式 |
| 表格 | `.uno:InsertTable`, `.uno:DeleteTable`, `.uno:TableMergeCells` | 行列/范围 |
| 单元格 | `.uno:SetCellFormula`, `.uno:NumberFormat` | A1/格式 |
| 幻灯片 | `.uno:InsertPage`, `.uno:DeletePage`, `.uno:ChangePageLayout` | 索引/布局 |
| 保存/导出 | 不暴露原始 UNO 文件命令 | 只走宿主保存端口，临时目标和 filter 受控 |

- 每个命令有 `Arg` 类型与校验（参考 `ely_lok::commands::Arg`）。
- 执行后校验成功（`Result`/`History`/`Undoable`/`Changed`/`Reports`），失败回滚或提示。
- Agent 只能调用暴露的子集；写操作前生成预览。

### 3.7 保存/导出/恢复

- 同文档串行：通过 OS file adapter 取得可验证版本 → owner 生成候选 → 宿主在同目录写独占临时目标（保持过滤器、ACL/metadata）→ 验证内容并执行平台实际支持的 flush/durable barrier → 重核身份/外部基线与租约 → 原子提交或明确拒绝安全原子替换 → 按 OS 语义同步/确认 → 回读对账。新目标不得覆盖；现有目标无法安全协调时要求另存。不能把 POSIX `fsync + rename` 直接照搬当作 Windows/macOS 已证明的 durability；不安全或无法验证时要求另存。提交前失败保留内存和可恢复版本；提交后同步失败标结果不明，重读对账，不盲重试。避免清理其他任务的临时文件。
- `crates/ely-lok/src/client/doc.rs` 区分 `save_as`、可被输入中断的 `snapshot`、改变归属的 `save_owned` 及提交格内输入的 `save_closing`；工作副本、恢复点、临时输出不得改变原件归属或悄悄提交格内编辑。worker 只写私有输出，宿主复制到同目录临时目标后提交。
- 自动保存：默认 30s 写**恢复点**（`<data>/recovery/<doc-id>/`），不覆盖用户文件；用户保存才覆盖。
- 加密文档仅在能证明原加密保持且恢复点同等保护时开放对应写入；否则只读或明确另存，不隐式落明文缓存、索引或日志。
- 锁文件：检测 LibreOffice 锁文件；只读/提示；不静默覆盖他人编辑。
- 外部修改：watcher 检测 mtime/hash；冲突提示：重载/保留本地/另存；保存前再检查。
- 崩溃恢复：worker/app 崩溃后，下次启动扫描恢复点，提示恢复/丢弃；恢复点有 TTL/大小上限。

### 3.8 字体

- 默认随包提供 Noto CJK（按发行清单覆盖声明的简繁中/日/韩字形与字重），作为 UI、新文档 CJK 默认与缺字回退；设置可选系统字体。Office 度量兼容字族和数学字体各自按实测配置，不把 Noto CJK 当数学符号全集。
- 已有文件保留原声明字族；缺字体由 worker 报 `FONTS_MISSING`，app 显示“缺失 → 替代”；显示回退不反写文档，显式改字族才是可撤销格式命令。
- 字体安装/刷新按 OS 使用明确的 adapter：Linux 发现/枚举可复用 Fontconfig；Windows/macOS 走各自已验证的系统字体 API。内置字体只在应用私有作用域注册，不全局安装；系统来源仅用户选择后启用，新增/删除后的热刷新能力分平台、分引擎实测。
- 字体缓存/注册：后台准备并在首个需要的视图就绪前注册；NSH native host、LOK、TeX/RaTeX 使用可核实的资源版本和独立字体代际，不依赖本机恰好已安装 Noto；平台 adapter 不把显示 fallback 写回文档。

### 3.9 沙箱

- worker 独立进程：最小只读资源、禁网、仅可接触本任务输入及私有输出，整库/vault 不可写。宿主负责最终提交。由 platform process/sandbox adapter 实现，并按 Linux、Windows、macOS 分别证明文件/network/process limits、撤权/取消与后代退出语义；NKO-019 的 Linux bwrap fixture 仅算 Linux 证据。隔离不成立时拒绝不可信文件处理，不把进程分离当隔离。
- 宏：默认禁用；含宏文档进风险模式，只能另存副本；不执行。
- 外链只显示已有值；离线 worker 不自动访问外部资源。另行授权、宿主受控获取后才能更新。
- 文件路径：只允许 vault 内 + 显式选择的文件；拒绝 `..`/符号链接越界，并由目标 OS 的 ACL/权限语义复核实际句柄不逃逸。

### 3.10 兼容矩阵

| 类别 | 样本 | 格式门（NKO-003 仅最小往返，完整矩阵后验） |
|---|---|---|
| DOCX | 合同、带表格/图片/页眉页脚、中文 | 打开/编辑/保存/重开；文字与结构不丢 |
| XLSX | 公式、日期、错误值、中文表名 | 公式文本与缓存值；保存后 Office 可打开 |
| PPTX | 文本/图片/备注、中文 | 幻灯片/备注保留；放映 |
| 大文件 | 100 页 DOCX、10 万行 XLSX、200 页 PPTX | 首屏/滚动/保存不崩；记录性能 |
| 怪文件 | 嵌套表、加密、宏 | 打开/拒绝/只读；不执行宏 |
| ODF 与 CSV | ODT/ODS/ODP 对应上述三组，CSV 覆盖编码/引号/换行 | 分过滤器保存与回读；CSV 明说单表值损失 |
| 往返 | 打开→编辑→保存→重开 | 独立读取器（OOXML 解析）校验关键值 |
| 交叉 | 本地独立目标应用；不上传用户文件 | 打开不报修复，核对排版与值；未测试的应用标未知 |

---

## 4. 文档与存储

### 4.1 DocumentKind 与 Session

```rust
pub enum DocumentKind { Document, Note, Tex, Sheet, Slide, Pdf }
// Logical interface. IO runs behind the session queue, never on the native UI thread.

pub trait DocumentSession: Send {
    fn kind(&self) -> DocumentKind;
    fn path(&self) -> Option<&Path>;
    fn is_dirty(&self) -> bool;
    fn load(&mut self) -> Result<(), DocError>;
    fn save(&mut self, opts: SaveOptions) -> Result<SaveResult, DocError>;
    fn save_recovery(&mut self) -> Result<(), DocError>;
    fn close(&mut self) -> Result<(), DocError>;
    fn snapshot(&self) -> Result<Snapshot, DocError>;
}
```

- `Document`/`Sheet`/`Slide` 的基线 session 持有 LOK `doc_id` 与 view 状态；`Note` 迁移原 NekoWite 文档模型及写作行为，UI 原生重写。
- `Tex` 独立持有源码、项目根、编译任务与只读 PDF 预览；不能与 DOC 内嵌公式对象共用一个 kind。
- `Pdf` 单独记录原件、Draw 导入路径、页级 Graphic 或实测对象能力、导出目标与损失提示。不能把 PDFium 页图或 Break 动作当逐对象可编辑的证明。
- 标签 store 持有 `OpenTab { id, session, title, dirty, last_focus }`；会话显式记录后端 owner/能力。若未来接入 Craft 原生通道，与 LOK 通道互斥，UI 只读快照。

### 4.2 标签/保存状态

- `dirty` 与 `Saving / Conflict / Recovering / Error` 正交。编辑立即递增 revision；保存请求绑定 documentId、每次打开唯一 sessionId、owner 世代、目标与 revision。只结算对应在途票据；成功仅更新其已保存版本，写入时有新编辑则仍 dirty。失败/取消不清 dirty，恢复点和导出不等于已保存。
- **输入安全点**：`inputPending` 独立于 dirty（IME preedit、尚未发布的源码变更、格内/公式栏草稿、未决公式对话框）。输入绑定打开身份和控件代次；预编辑不是正文，不猜选词、不合成 commit。切签/新建/回首页/失焦/保存/关闭前先让原输入 owner 结算。原生 commit 只经正文 change 更新一次并立即 revision++、置 dirty，再结束组合；Esc 或输入法取消只清预编辑。未能结算或校验失败保留原会话并提示完成/取消后重试；不得自动丢弃或把迟到事件转给新签。
- 源码编辑的防抖发布必须先 flush；普通切签如能完整保留独立格内草稿可仅挂起，不能销毁。用户要求保存时对格内/公式草稿先明确提交或取消；已提交带新 revision 重新取快照。Agent 读取/导出、审批执行和自动恢复不得暗中代用户提交；未决即 `Busy`，仅恢复服务可明确沿用已知旧恢复点并提示，不无限等待。关闭窗口在最后一次确认后复查全体打开身份和 revision，期间新建/变脏的标签不得随窗口消失。
- 文件事务状态 `Local → Preparing → ExternalEditing(leaseId,identity,expiry) → Reconciling → Local` 独立于 dirty。原件移交前结算输入，用户先保存或改用副本；准备态冻结用户写、废止提案、排空在途请求，复核 clean、磁盘身份与版本。按桥接 §7 验证备份并落账租约与恢复点，关闭 LOK 文档（废止旧 `doc_id`）或对应 Craft 句柄，确认文件锁已释放、无本地写 owner，再核对目标才移交。失败不启动外编；仅能证明本地归属完整且未移交时可直接返回 Local，否则对账。
- 取消、到期、断连、崩溃重启一律对账，不按时间解锁；禁止宿主普通保存与自动回写。确认外部进程树已停、验证文件后由用户决定重载或恢复；仅对账事务可按本次授权复核后原子恢复并回读，另存不自动解锁原件。重新取得唯一归属，用新句柄重建模型、基线和 dirty 状态；同一次打开递增 owner 世代、revision 与选区版本，重新打开则分配新 sessionId。旧回执、历史和批准一律失效；保留受保护快照并事先说明历史边界。重建、校验和落账全部成功才回到 Local，任何不确定保持禁写。
- 首页/模板为常驻页签，文档标签有格式图标、标题、dirty 标记与关闭键；新建 `+` /下拉位于文档标签之后。新建、打开均进入同一窗口，不用全屏遮罩盖掉标签栏。
- 切签保存各会话的选区、滚动、撤销和当前页/工作表，不结束文档；同文件激活已有标签；重命名不改变稳定 session 身份。
- 关闭标签：未保存 → 保存/丢弃/取消；保存失败不关闭；关闭其他/右侧逐个守住该规则，取消后未处理的标签仍保留。
- 关闭活动标签优先右邻，再左邻，无文档回首页；关后台标签不抢焦点，首页/模板期间关闭后台标签仍停在原页。批量操作冻结目标顺序，异步返回复核目标与版本，遇失败、取消或保存期间有新编辑立即停止。
- 标签右键提供关闭当前/其他/右侧；拖拽排序、固定、恢复已关标签分阶段验收，不伪造为既有功能。原生端支持 `Primary+Tab` / `Primary+Shift+Tab` / `Primary+W`；H5 的浏览器保留键限制单列。
- 多窗口不是首版必需；同一文件只允许一个可写 session（锁/提示）。二次启动走单实例转交，已有标签即使 dirty 也只激活，不能从磁盘覆盖内存；另有可写 owner 时只读或拒绝写入。关闭编辑器内弹窗、退出放映、关闭文档三者的 Esc/关闭语义必须分层。
- 会话恢复：启动时按路径重开；失败保留占位并显示原因；旧序列化/编译/渲染结果不得落到新标签。

### 4.3 Vault 与路径

- vault 根由用户选择；所有路径经 `nekooffice-storage::paths` 与 NKO-119 提供的 OS file adapter 规范化；按目标 OS 拒绝 `..`、symlink/junction/reparse-point escape，不能只做字符串前缀检查。
- 排除目录：`.git`、`node_modules`、`target`、`.nekooffice`、系统回收站；不索引二进制大文件。
- 文件关联：`.md/.mdx` 继续；`.docx/.xlsx/.pptx` 仅“打开方式”可选，不抢默认。
- 最近/星标/回收站存 app data（不在 vault 内）；vault 删除不影响记录（路径失效标记）。

### 4.4 Stronghold

- 受保护数据沿用已验证的旧版格式作为迁移输入；Q2 已确认统一迁移，实施仍需版本化副本、可解锁性与兼容测试，复制验证前不切换数据根，不直接修改真实用户保险库。
- 主密码解锁后才允许打开 vault/AI key；锁定状态显示。
- 迁移测试：用现有 snapshot 打开；失败则保留旧文件并提示。

### 4.5 最近/星标/搜索/模板

- 最近：按 `opened_at` 排序；上限 100；路径失效标记。
- 星标：布尔；支持文件夹视图。
- 搜索：文本类走索引（标题/正文）；Office 文件 在有可用适配器后 用 LOK 文本提取（限流）；结果标注 kind/位置。
- 模板：本地目录 `templates/`（DOCX/XLSX/PPTX/MD）；Home 展示；新建时复制到 vault。

### 4.6 历史/回收站/快照

- 保存历史：106 在替换前为同一文档暂存旧版本，文本类保留全文，Office 存快照。默认单份上限 20 MB，每文档最多 10 份普通历史；唯一可恢复版本、未对账记录独立保护，不因数量或 TTL 清除。沿用旧端 `storage/history_snapshot.rs` 的时序：确认发布后才淘汰普通旧版本；未提交清理本次暂存，对账前不淘汰。超限或历史不可写要提示，不能伪报已有备份；无法同等保护加密内容或缺必需恢复点按 §3.7 拒绝危险替换。
- 恢复入口：101 的文件菜单“保存历史”按文档身份列版本，选定后通过 106 校验归属、授权和内容，**恢复为新副本**；禁止原位覆盖或改变当前 dirty/撤销。目标已存在、版本过期、校验失败或用户取消均不发布；恢复后从同窗入口重开副本核对内容。不要把保存历史、撤销与崩溃恢复点混作一套记录。
- 回收站：移动到 app data 的 trash（不直接删）；恢复回原路径；永久删除需确认。
- 快照：worker 崩溃/自动保存用；不替代用户文件；普通快照 TTL 7 天，未对账或唯一恢复点不得按 TTL 清除。

### 4.7 文件监视

- 监视：用目标 OS notification adapter（Linux 可 `notify`/PollWatcher fallback；Windows/macOS 单独验证句柄、原子替换事件与网络文件系统 fallback），忽略自身写入并去抖；任何漏报/歧义由保存前重读与 revision/hash 对账兜底，不按 watcher 事件直接覆盖。
- 外编期间 watcher 只记录变化，不自动重载、弹普通冲突或假定全部来自已授权进程。可归因的变化随外编对账；无归因、身份变化、第三方写入与缺失事件均须复读，不能靠 watcher 静默确认成功。强制覆盖授权只针对用户刚核对过的磁盘版本，再变则需另审。
- 外部修改 → 冲突状态；保存前二次检查；另存/重载路径。

### 4.8 Git/远程（旧端迁移候选，批次待确认）

保留旧端 Git CLI（状态/提交/拉取/推送）、SSHFS 与 rsync 的迁移需求和实现资产。是否列入 0.1 见 §11.2；未确认前不纳入默认包、不暴露不可用入口，不影响本地读写。若纳入，先补各 OS 工具可用性和进程授权、凭据保护、远端冲突与离线取消的独立任务、接口和验收，重审后再派工。已有挂载卷仍须满足 §3.7 文件保证，否则只读或另存到安全位置。

---

## 5. 工作区与编辑器（功能全集目标，批次按 §1.3、§10–11）

### 5.1 Writer

Writer 是统一产品入口，下分三种模式；新建入口、文档标签与编辑工具须明确对应格式，切换不能把内容静默转换成另一模式。

| 模式 | 格式 | 编辑/引擎边界 |
|---|---|---|
| DOC | DOC/DOCX/ODT | 原生端由 LOK 处理 Office 文档；支持程度按样本验证 |
| Markdown | MD/MDX | 原生编辑；MDX 源码读写不执行 JSX/脚本 |
| LaTeX | `.tex` | 完整文档源码模式；编译 provider 与预览另行验证，不等同于插入公式 |

**DOC（内部 Document kind；LOK）**

- 打开/保存：DOCX、ODT；另存默认 DOCX；导入 DOC 只读/另存（后续）。
- 编辑：文字、段落、样式、字体、颜色、对齐、列表、缩进、行距、页边距/纸张、分页、页眉页脚、表格、图片、查找替换。
- 打印/导出 PDF：LOK filter；纸张按文档；页码范围。
- 工具栏（按真实命令开放）：撤销/重做、字体、字号、B/I/U、颜色、对齐、列表、缩进、插入表格/图片/链接、查找、页面设置、导出/打印。
- 菜单：文件/编辑/插入/格式/视图/帮助；快捷键与系统一致。
- 状态栏：字数、页数、当前语言、保存状态。
- Wordcraft 是本模式的指定并入来源：先复用/移植格式转换、文档命令、校验和回归样本；其自研分页/模型与 egui UI 不等于可直接嵌入 NSH，整引擎替换必须另过真实 Office 往返及布局对照门。具体模块/缺口见交互与并入规范。

**Markdown（MD/MDX，内部 Note kind；NSH RichEditor；基础切片在 Phase 1，控件能力待验）**

- 打开/保存 `.md/.mdx`（0.1 至少无损读写 `.mdx` 源，不执行 JSX；完整 MDX 语义属 0.2）；Markdown 往返保真；GFM 表格/任务列表。
- 复用 NekoWite 能力：Callout/FloatBox、公式（RaTeX 原生显示/编辑，**不嵌入 MathLive**；迁移见 `NEKOFFICE-LATEX.md`）、引用/CSL（0.2）、Wikilink、图谱（后续）。
- RichEditor 扩展：自定义节点（callout/floatbox/math/citation）、输入规则、粘贴 Markdown/HTML、历史、查找。
- 迁移策略：原 NekoWrite/NekoWite 是已知行为、文档和测试的迁移输入，**不是必须照搬的体验上限**。优先保留/复用文档身份、往返保护、选区/历史、命令和公式等成熟资产，对不佳的交互可基于竞品与真实流程优化；数据/格式兼容必须守住，UX 变化要给出前后对照和可逆迁移。DOM/ProseMirror/CodeMirror/MathLive 视图不原样装入 NSH；先复用 UI 无关层，只有没有合适原生适配时再按测试语义重写。

**LaTeX（内部 Tex kind）**

- 独立 `.tex` 文档的源码编辑、编译状态、PDF 预览与错误定位，归入同一 Writer 标签体系；编译与沙箱边界见 §5.5 和 `NEKOFFICE-LATEX.md`。
- 原 NekoWite 作为源码编辑、公式输入/错误恢复和文档会话行为的迁移基线；完整项目编译流水线须另行实现及验证，不能把原有公式能力写成旧版已有完整 TeX IDE。
- H5 占位编译不构成验收；打开 `.tex` 无需 Office worker。

### 5.2 Sheets

- 实际交互对照 WPS 表格、Excel、Calc；吸收 Gridcraft 的 selection/命令/填充/剪贴板/测试与可复用 Rust 层，不照搬其 egui UI。当前其 ODS 只有数据导入等缺口必须显式登记，不能因此削弱原格式保存保证。
- 单文档只能有一份值/公式/依赖图事实源；LOK 基线路径不同时启动 Gridcraft 重算与写回。独立原生通道只有在兼容/原生交互 Gate 通过后才能批准。

- 打开/保存：XLSX、ODS；CSV 导入（编码/分隔符/引号/列类型）与导出（当前表显示值）。
- 网格：大范围虚拟化；列宽/行高；合并；冻结；隐藏；网格线。
- 编辑：单元格输入、公式栏、名称框、区域选择、填充/复制粘贴、撤销/重做、查找替换。
- 公式：由 LOK 计算；未知函数显示缓存值并提示；不支持的函数标黄。
- 格式：数字/日期/货币/百分比、字体/颜色/边框/对齐/换行、条件格式（后续）、行/列样式。
- 图表/筛选/排序：后续；透视只读另验。
- 工具栏/快捷键：Enter 下移、Tab 右移、F2 编辑、`Primary+C` / `Primary+V` / `Primary+X`、`Primary+Z` / `Primary+Y`、`Primary+F`。
- 保存：原格式；CSV 只导出当前表；保存前提示丢失项（多表/格式）。

### 5.3 Slides

- 实际交互对照 WPS 演示、PowerPoint、Impress；并入 Deckcraft 时区分可链接的 model/布局/render/anim/engine 层与必须原生重写的 egui 画布、控件和放映窗口。
- Deckcraft 的 PPTX/旧 PPT 通道不等于 ODP 支持；LOK/Impress 与 Deckcraft 不能对同一会话双写、双撤销或分别保存。只读投影也须有 revision/字体/动画保真验证，不能默认启用。

- 打开/保存：PPTX、ODP；另存默认 PPTX。
- 缩略图/大纲；幻灯片增删/复制/排序；版式/母版；文本/图片/形状/表格/图表（后续）。
- 备注：0.1 验证保存重开不丢原有备注，普通放映不向观众显示。备注编辑和格式工具按 §1.3 后续批次验收。
- 放映：0.1 在单个目标屏幕全屏显示幻灯片，支持键盘/点击翻页、Esc 退出并恢复编辑页与焦点。激光笔、计时器、独立双屏演讲者视图另排，不属于首版放映验收。
- 媒体：不内嵌媒体编辑。Slides 通过 `nekooffice-platform` 的 native media playback port 播放；Linux GStreamer 仅是 NKO-001/119 待验证的候选，不作为跨平台依赖。NKO-001/119 冻结各 OS 支持的嵌入音视频 profile、离线 runtime/codec 资源和播放/解码隔离方式；任何目标无可验证 adapter 即阻塞该 target 的完整 Slides/G3/G5，不在主进程静默执行不可信 decoder。验收见 E-69。
- 动画/切换：后续 基础；文件自带效果保留显示，编辑能力按 LOK 支持范围。
- 保存：原格式；加密 PPTX 只写副本（候选保守策略，仍需验证同等加密）。

### 5.4 PDF（LibreOffice Draw 路线）

- 用户指定 PDF 引入 LibreOffice Draw；不再沿用 MuPDF/pdfium 只读 reader 作为本模块的默认实施方案，也不直接照搬 ElyOffice 的 MuPDF 路线。
- 设计目标：打开 PDF → Draw 页面/对象视图 → 选取及支持范围内的文本/图形编辑 → 显式导出 PDF 副本；LOK 导入/命令/导出过滤器、分页、字体和往返保真均须先做专项验证。
- 011、903 仅显式另存副本，警示保真与签名影响，拒绝同一文件及别名；原位覆盖不在本批。失败/取消保留编辑态与原 PDF。签名、加密、表单、注释、扫描/OCR 等不按“Draw 能打开”推定支持，按样本矩阵逐项决定只读、降级或拒绝。
- Office 导出 PDF、LaTeX 编译预览 PDF、打开任意 PDF 编辑是三条不同流程，保存目标和能力提示不得混用。具体引擎证据与验收见交互与并入规范。

### 5.5 LaTeX 与公式

**MD/MDX、Slides 与 DOC 公式（首批目标；分别过 NKO-002、304、902/402）**

- 渲染：目标是纯 RaTeX 数学模型接入各 target 的 native view adapter，不直接把 `ratex-gtk4` 0.1.16 的 gtk4-rs 0.9 依赖图当跨平台宿主。Linux 独立验证使用 `RatexFormula`（GTK4/Cairo，纯 Rust，crates MIT；无 WebView）；它不是 Wayland 或其他 OS 已通过证明。`ratex-svg`/`ratex-render` 用于显示、导出和明确选择的兼容回退（SVG 自包含需开启 `embed_glyphs`/`embed-fonts`，默认库行为会依赖外部字体）。详细 API 与来源见 `NEKOFFICE-LATEX.md` §2。
- Note：复用现有 `math_inline`/`math_display` 的 `latex` 属性；`$...$`/`$$...$$` 往返；公式内含 `$` 时用 `$$...$$` 包裹（`packages/editor-core/src/math/nodes.ts` 的 `mathToMarkdown` 规则）。
- Slides：公式纳入首批，优先评估可编辑 OOXML/ODF 数学对象；按 NKO-304 验收插入、双击修改、撤销、放映清晰度、保存重开和源/对象身份。原生路径不支持的构造，只能在用户明确选择兼容表示后生成保源矢量/图片，并标明限制，不把截图当原生对象。
- DOC：原生 OMML（DOCX）是优先实现目标；ODT 则验证其原生数学对象与 OMML 之间的语义映射，不把 OMML 直接当 ODT 存储格式。LaTeX→数学模型→DOCX/ODT、真实保存重开、Word/LibreOffice/WPS 回读和损失报告由 NKO-902/402 验收。“最好”不扩大为全部 TeX 无损承诺；不支持的语法保源并拒绝有损写，图片+源仅是用户明确选择的兼容路径，不得默认静默替代。
- 对话框：LaTeX 输入 + 实时预览 + 行内/独立 + 错误；`Primary+Alt+E`；双击编辑；公式源、表示类型与目标格式能力必须在提交前可见。
- 缓存：按 LaTeX §5.2 的 `FormulaKey` 维护 LRU（默认 512 项/32 MB，先到者为限；NKO-103 实现、NKO-121 接线并实测）；按实际数学字体与绘制参数失效，UI/源码字体切换不清数学排版。
- 安全：公式输入按数据解析，不执行宏/脚本；沿用现有 `stripLatexHtmlCommands` 的过滤清单并做迁移语料。

**完整 `.tex`（Writer 模式；编译交付批次待 Gate，不再是可省略的产品模式）**

- `DocumentKind::Tex`；单文件或项目 `main.tex` + 可选 `nekooffice.toml`；编译 PDF/日志/错误跳转。
- `TexCompiler` provider：默认使用随发行包提供的受控嵌入式 Tectonic/离线 bundle；系统 Tectonic/LaTeX 只作为用户主动选择、通过同等隔离验证的额外 provider。缺少系统工具不能使默认引擎缺失，也不能阻断 `.tex` 源码读写。
- 编译在独立进程与 OS 沙箱内（网络/路径/资源限制，须验证）；Tectonic 使用 `--untrusted` 与 `--only-cached`（官方 0.17.0 文档语义见 LATEX 文档）；仅当前代成功才发布私有预览，用户导出须另确认。
- 原生 OMML 与 Slides 公式是首批目标，不能用“图片可显示”替代其真实对象/往返验收。完整 TeX IDE 仍不承诺一次性覆盖全部生态。

> 详细选型、API、数据模型、Writer 三种方案、测试与任务见 `docs/development/NEKOFFICE-LATEX.md`。

---

## 6. Home 与 Shell

### 6.1 布局（NSH 原生）

- Home 与主 UI 的**两层顶栏、多标签和三模式切换已由用户实测通过**，NSH 实现沿此基线，不重复待审或另起交互。第一层为首页/模板常驻页签、文档标签、新建 `+` /下拉、窗口控件；首页第二层为品牌、搜索与右侧 Agent 入口。文档工作区在共享标签下接入现成编辑器/ACP 设计，不从 H5 mock 推导其工具、模型或功能上限。
- 最左 rail：**首页 / 日历 / 待办**，底部为设置、帮助、浅/深色切换；不重复第二列的文件分类。主题保持左下角，不移回顶栏。
- 二级文件侧栏：新建/打开、最近、星标、文件夹、回收站与存储信息；模板从常驻页签进入。
- 主区：沿已审核的间距、浅深色与配色；Writer 卡/新建菜单细分 DOC、MD/MDX、LaTeX，Sheets/Slides/PDF 的工作区按交互规范规划。
- 首页右侧辅助卡与实际 Agent 会话面板分开定义；顶栏入口有明确 Agent 文字及更灵动的原生矢量标记，hover/active 动画不能造成布局跳动，减少动效设置必须生效。
- 窄屏：辅助栏/文件侧栏可收起；文档标签采用可访问滚动或溢出列表，保留新建、关闭、搜索与左下主题操作。应用级多窗口及拖出独立窗口另过 Gate。

### 6.2 Home 组件与状态

| 组件 | 数据 | 状态 |
|---|---|---|
| 新建卡片 | kind 元数据 | hover/focus/pressed |
| 最近列表 | files | 空/加载/错误/搜索无结果 |
| 模板条/网格 | templates | 分类筛选/空 |
| 回收站 | deleted files | 空/恢复中/清空确认 |
| Agent 卡片 | runtime 状态 | 未连接/就绪/运行中/错误 |
| 存储条 | data usage | 正常/接近上限 |

### 6.3 H5 原型（评审用）

- 路径：`prototypes/nekooffice-home/`；纯 HTML/CSS/ES modules，**仅为参考 Demo，前期 UI 已经用户审核通过**。
- 用户实测已通过多标签与 Writer 三模式。原型停止迭代，保留其现有增量；不以历史 Chromium/WebKit 检查替代原生交互、IME、格式或引擎验收。
- 正式端用 NSH/native host 原生适配；GTK4 是现有 Linux X11 probe 的实现证据，不是 Wayland 或 Windows/macOS 产品适配证明。参考代码不进入生产发布包，实际验收从各目标真实 native window 操作。

### 6.4 设计 token 与多主题/语言/字体

[个性化与热切换规范](NEKOFFICE-PERSONALIZATION.md) 定义 themeId/colorScheme、locale、UI/源码/文档字体作用域、原生资源快照、加载校验/过期丢弃/失败回退与跨引擎字体刷新。默认沿用下表，不因新增主题替换已审核配色；目标无须重启应用，但不能把需安全重载的引擎也声称全部热更新。

| token | Light | Dark |
|---|---|---|
| canvas | `#fbfaf6` | `#171714` |
| panel | `#f5f3ee` | `#1d1d1a` |
| elevated | `#fffefb` | `#24241f` |
| border | `#e7e3db` | `#37362f` |
| text | `#292a27` | `#f0eee8` |
| muted | `#706d68` | `#a5a198` |
| accent | `#343532` | `#efede7` |
| Writer | `#3d6fa8` | `#8fb8dd` |
| Sheets | `#3f7d5c` | `#8fc4a8` |
| Slides | `#b4622d` | `#e0a37a` |
| PDF | `#b0473f` | `#e08a82` |
| radius | 14/10/8/6 | 同 |
| motion | 90/140/240/380ms | 同 |

### 6.5 重命名与身份迁移（Q2 已确认）

- 552 个文件含 `NekoWite/nekowite`；本产品不保留“两阶段只改显示名”的长期方案。显示名、About/i18n、窗口标题、截图 alt、identifier、crate/package、二进制、desktop/MIME/autostart/单实例/插件 ID 和数据目录统一迁移到 NekoOffice 命名空间。
- 新产品 canonical identifier 为 `dev.nekooffice.app`；新数据目录、缓存、日志、Stronghold、最近列表、窗口状态和文件关联使用 `nekooffice` 命名。旧 `nekowite` 仅作为版本化迁移输入和升级兼容别名，不能出现在新安装的默认身份中。
- 迁移采用“复制到新根 → 校验版本/权限/摘要 → 原子切换 → 可回滚”的流程；旧根始终只读。所有包（包括无安装脚本的 AppImage）均由 NKO-129 在应用启动时调用 NKO-118，不让安装器代用户确认。deb 的 `Replaces`、rpm 的 `Obsoletes` 分别按包管理器验证。所有适用入口都测 desktop/MIME/autostart 清理、单实例冲突和升级失败回退；Arch 是 AppImage 宿主，不要求原生 Arch 包。
- 文件关联：`.md/.mdx` 默认；Office 格式只做显式“打开方式”。

---

## 7. Agent

### 7.1 面板布局

```
┌ Agent ──────────────────────────────┐
│ [会话标题] [历史] [新会话] [会话配置] │
├─────────────────────────────────────┤
│ 线程消息（流式 Markdown / 工具卡）     │
│  · 用户消息                          │
│  · 助手消息（TextView）               │
│  · 工具调用卡（状态/参数/输出/耗时）   │
│  · 权限卡（按实际选项与宿主策略） │
│  · 编辑 diff（接受/拒绝/逐块）         │
├─────────────────────────────────────┤
│ 输入框：@文档 @选区 @单元格 @幻灯片     │
│ [附件] [发送/停止] [队列]             │
├─────────────────────────────────────┤
│ 状态：模型 · token · 权限 · 错误       │
└─────────────────────────────────────┘
```

### 7.2 运行时

| 模块（沿用 NekoWite） | 用途 |
|---|---|
| `acp_transport` / `driver` | ACP JSON-RPC、传输、请求关联、取消 |
| `session` / `runs` | 会话生命周期、prompt、事件、恢复 |
| `permissions` / `permission_grants` | 权限请求/授予/撤销 |
| `registry` / `discovery` / `catalogue` | agent 发现/注册/目录 |
| `profile` / `config_edit` | 模型/模式/配置 |
| `skills` / `live_notes` / `snapshot` / `recovery` | 技能、上下文、快照、恢复 |
| `usage` / `events` | token/事件 |

- 去掉 Tauri `AppHandle/State`；改为 NSH 事件总线 + 服务注入。
- Agent 子进程：stdio JSON-RPC；进程组终止；stderr 采样；帧上限；环境变量白名单。
- 会话恢复：保存 session id/元数据；仅在对端协商支持时 load/resume，重建授权上下文；失败显示原因。
- 沿用 `agent_runtime/permissions.rs` 的 runtime、vault、session、run 复合身份，只接受对端实际给出的选项、一次答复，取消/进程退出作废所有待答项。SDK 支持范围与兼容降级须有记录。

### 7.3 线程状态机

```
Idle → Starting → Ready → Prompting → Streaming → (Completed | Cancelled | Failed)
                                   ↘ AwaitingPermission → Streaming
                                   ↘ AwaitingDiff → (Applied | Rejected)
```

- 应用内归一化事件（并非新增 ACP 消息）：`message_delta`、`tool_call`、`tool_result`、`permission_request`、`diff`、`usage`、`error`、`done`。
- UI 只读事件流；每个 tool call 有 `id/status/args/output/duration`。
- 取消：通过 SDK 取消本次请求，冻结未执行写入；超时仅终止可安全隔离的工作进程。迟到事件不复活会话；已开始写入须对账，不能把取消等同回滚。
- 队列：运行中可追加用户消息；按顺序发送。

### 7.4 上下文与 mention

- `@文档`：当前文档全文/大纲（限 token）。
- `@选区`：当前选区文本/单元格范围/幻灯片对象。
- `@单元格`/`@范围`：`A1`/`A1:D9`。
- `@幻灯片`：当前页/全部。
- `@vault`：文件树/搜索结果。
- `@终端`（后续）：当前终端输出。
- `@诊断`（后续）：文档打开错误/兼容提示。
- 上下文快照有 token 预算；超限截断并提示。

### 7.5 工具 Schema（示例）

> 新增的 [Office↔Agent 可编辑桥接规范](NEKOFFICE-AGENT-DOCUMENT-BRIDGE.md) 是本节的配套设计：Agent 可直接修改 Office 文件，也可用可回写 Markdown/CSV/JSON 文件包或结构化工具。中间包是为降低审查/修改难度，不是禁止直接编辑；必须注明可表达/可回写范围，并保留未触及结构。ACP 管会话/能力/权限/取消；工具用 MCP 或明确宿主接口，不捏造非标准 ACP 文档补丁。LOK C API 与完整 UNO 对象 API 不等价，range/对象读写是否可达须在 worker 适配层验证。

**宿主工具 v1 示例（非 ACP 消息）**。请求携带 `contextId`，在宿主查得不可伪造的任务记录：Agent、`documentId/sessionId`、owner 世代、`baseRevision`、`selectionVersion`、范围、过期时间和能力。显式对象用稳定 ID，选区变化或目标已重开不重新解析到焦点。只读也需要授权。

```json
{
  "name": "sheet.writeRange",
  "description": "Propose typed cell edits; this call cannot commit.",
  "inputSchema": {
    "type": "object", "additionalProperties": false,
    "required": ["contextId", "sheetId", "range", "cells", "dryRun"],
    "properties": {
      "contextId": {"type":"string", "minLength":1},
      "sheetId": {"type":"string", "minLength":1},
      "range": {"type":"string", "pattern":"^[A-Z]+[1-9][0-9]*(:[A-Z]+[1-9][0-9]*)?$"},
      "dryRun": {"const":true},
      "cells": {"type":"array", "minItems":1, "maxItems":4096, "items":{
        "type":"object", "additionalProperties":false, "required":["ref", "kind", "value"],
        "properties":{"ref":{"type":"string", "pattern":"^[A-Z]+[1-9][0-9]*$"},
          "kind":{"enum":["number","text","formula"]}, "value":{"type":"string"}}
      }}
    }
  }
}
```

- `sheet.readRange(contextId,sheetId,range)` 分型返回值、公式、缓存来源与版本；`sheet.writeRange` 在 schema 之后检查坐标上界、重复、是否在授权矩形内、类型与引擎可写性。十进制字符串须无损解析；文本不按 `=` 猜公式。
- `slide.writeText(contextId,slideId,shapeId,text,dryRun=true)` 与 `doc.replaceRange(contextId,anchorId,text,dryRun=true)` 同理；不得仅靠页序或名称找对象。
- 提案返回 `proposalId`、受影响对象、受限 diff/loss。只有宿主审批动作可提交冻结的提案，见桥接 §3.2；工具不能自行传 `approved=true` 或通过关闭 dry-run 写入。

### 7.6 权限/审计/撤销

- 能力区分 `read/write/format/insert/delete/execute`；外部发送、终端和原件移交单独同意。映射对端实际权限选项，不编造 ACP 授权类型；宿主默认仅本次。持久选择不替代文档身份/版本、单次提案审批与撤权检查。
- ACP 是授权交互协议。宿主工具在实际访问与提交前强制校验；CWD、UI 和 ACP fs 回调不是进程隔离。普通 CLI 和 MCP server 的范围由真实 OS 权限限制；缺少所需保证时拒绝启动。文件直接编辑见桥接 §7。
- 单文档批准批次对应撤销组或快照恢复，不保证跨会话原子性；拒绝不执行、取消后已写部分如实报告。审计可关闭的是可选诊断记录，未完成事务的恢复记录不可提前清除。文档内容不作为授权指令。

### 7.7 注册表/模型/MCP/技能

- Registry：检测已安装 ACP agent（opencode/Claude Code/Gemini CLI 等）；自定义命令；环境变量；启用/禁用。
- 配置按协商结果展示（含可用的 config options 或兼容的旧模型/模式列表），能力刷新后撤下失效项，不固定两个框。
- MCP：添加/编辑/启用服务器；工具列表；权限。
- Skills：项目级/全局；预览/导入/启用。
- 会话历史：列表/搜索/归档/恢复；按文档分组。

### 7.8 Zed 借鉴矩阵（路径相对 Zed `crates`，Rust 文件位于各 crate 的 `src`）

| Zed | NekoOffice | 方式 |
|---|---|---|
| `agent_ui/agent_panel.rs` | 左侧 Agent 面板 | 原生化布局与状态 |
| `agent_ui/message_editor.rs` / `mention_set.rs` | 输入框/mention | 借鉴交互；文档 mention |
| `agent_ui/conversation_view.rs` | 消息/工具卡 | NSH `TextView` 重写 |
| `agent/tool_permissions.rs` | 权限 | 借鉴 allow once/always/deny + 硬规则 |
| `agent_ui/agent_diff.rs` | 编辑 diff | NSH `DiffView` |
| `agent_servers` | registry/连接 | 复用 NekoWite runtime |
| `context_server` | MCP | 复用配置 |
| `acp_thread`、`acp_tools`、`agent/thread.rs` | 线程、配置、工具生命周期 | 与旧运行时和 SDK 对照，薄适配不足可整体迁移并优化 |

协议事实以 SDK 与能力协商为准。Zed 固定提交用 5.9.0，旧端 2.1.0；升级需单独重跑协议样本，UI 不绑定上游框架。

---

## 8. 构建、发布、更新

### 8.1 工具链

- Linux NSH 探针基线：`nsh-core`、`nsh-base`、`nsh-platform-linux` 0.10.1，Rust 1.97+；不启用 WebView。GTK 4.14 是 Linux 候选下限。本地唯一有实证的图形路径是 X11/Xvfb；真实 Wayland 和其他 OS target 仍未验证。
- ElyOffice `ff46e5a6` workspace 要求 Rust 1.100；三个 Craft 项目要求 1.95。选定工具链必须满足全部实际消费 crate 的最高版本，并在每个 target 的锁定 CI 中确认。
- 当前验证入口是 Cargo 与 `nsh_testing::Headless`；尚无已验证的 NSH CLI 或生产打包命令。NKO-001 记录真实 target/feature 支持、native dependency/toolchain 下限与打包选项，不臆造子命令；NKO-119 验证所选 host 接线。
- LOK 构建候选：固定 LO 版本与补丁；AlmaLinux 8/glibc 2.28 容器仅作对照；CMake/Ninja 和宿主库须按目标产物实测。
- 公式候选：RaTeX `0.1.16`（`ratex-gtk4`/`ratex-svg`/`ratex-render`，MIT）；`ratex-gtk4` 是 GTK 实现，不代表 Windows/macOS UI 已接通。完整 TeX 默认随包提供 Tectonic `0.17.0`（MIT），不是可选发行前置。
- Rust/NSH 版本与 OS/CPU 架构下限，须在目标平台 build/native smoke 后冻结；不得从 Linux 探针值外推。Node/pnpm 仅供 H5 原型/官网，生产 app 不依赖它。

### 8.2 目标工作区（planned）

```
apps/nekooffice/                 NSH app and per-target entry/host wiring
crates/nekooffice-*/             business crates with OS-neutral session/model ports
crates/nekooffice-platform/      Linux/Windows/macOS concrete adapters; no leaked OS API in document state
crates/nekooffice-lok/           reused ely-lok core plus injected local transport
packaging/linux/                 AppImage/deb/rpm (+ Flatpak if selected) + complete engine bundle
packaging/windows/               NKO-001-selected native package(s) + complete engine bundle
packaging/macos/                 NKO-001-selected native package(s) + complete engine bundle
scripts/                         per-target build/test/release orchestration
prototypes/nekooffice-home/      H5 design prototype
docs/development/NEKOFFICE-*.md  主计划和专项契约（现有）
```

### 8.3 CI（planned；不能拿旧版 CI 代替）

| Job | 内容 |
|---|---|
| `check` | 每个锁定 target 分别跑 fmt、clippy（`-D warnings`）、cargo test；列出实测测试数与 target triple |
| `ui-linux-x11` | NSH headless + Linux 原生组件在 X11/Xvfb 下运行；只算 X11 证据 |
| `ui-linux-wayland` | 真实 Wayland compositor 会话，不用 XWayland/Xvfb 替代；实测 IME 与无障碍 |
| `ui-windows` | Windows 原生 runner，验 host controls、输入/剪贴板/文件对话框和进程边界 |
| `ui-macos` | macOS 原生 runner，验 host controls、输入/剪贴板/文件对话框和进程边界 |
| `engine` | worker 测试、实际包内路径、强制引擎存在、按 target 验 ABI/资源清单 |
| `formula` | RaTeX core 黄金语料及每个 native host adapter；无 WebView |
| `package` | Linux AppImage/deb/rpm（NKO-001 若选 Flatpak 也包含）及 NKO-001 确定的 Windows/macOS 格式；每个产物包含完整引擎 |
| `release` | 每个 target 使用同一冻结源码/引擎清单，验签名、哈希和更新 metadata；发布须另行授权 |

### 8.4 打包（Q1、Q2、Q5 已确认，仍须实测）

- 每个受支持 target 的完整安装包均包含 app、原生资源/模板、RaTeX 资源、Noto CJK、LOK/worker/filters、受控 TeX worker/provider、离线 TeX bundle、各目标在 NKO-001/119 冻结的媒体播放 runtime/codec profile 与必要离线资源、notices 和完整性 manifest。引擎不是用户需另装的前置；所有完整产物都应能离线工作，不依赖 PATH 或系统 TeX/GStreamer。
- 引擎组件可在产品内部独立更新并做版本握手，但不得拆成用户必须另装的 optional package。系统 TeX 和字体只能作为用户明确选择的额外 provider/source，不能替代随包默认资源，也不能改写文档字体 metadata。
- Noto CJK 是默认 CJK/缺字回退资源；包体压力要优化或重新取得发布决定，不得静默移除引擎或默认字体。
- Linux 必须交付 AppImage、deb、rpm，且从同一冻结源码/引擎快照构建，按 §9.3 将产物映射到宿主发行版；NKO-001 决定 Flatpak 是否也是 target，如入选则使用相同快照。NKO-001 也冻结 Windows/macOS 包格式和工具链；NKO-501 对每个 target 构建并测试原生安装包。
- Linux GTK 4.14 只是当前观测到的候选宿主依赖；Windows/macOS 原生宿主库与打包方式由 NKO-001/119 取证决定。所有目标均不得含 WebView。
- 升级 metadata 与 NekoWite 旧身份/数据迁移都按 target 实测，不得删用户数据。

### 8.5 更新

- Manifest 签名（ed25519）；app/engine 分开；版本不匹配拒绝。
- 自动检查默认关；手动检查；下载后校验；失败保留旧版。
- 按组件区分归属：包管理器持有的版本只提示，不由 app 替换或降级；501/502 验证系统升级、原生恢复与数据保留。以下流程只用于允许自管的组件。

**更新确认协议（124 实现，E-66）**

1. 候选与最后可启动的 app/engine 组合分槽保存。124 持久化本次尝试 ID、新旧组合身份、清单版本和 `Pending`，不改默认入口。由 501 随包提供、独立于候选进程的稳定启动器通过 119 监督候选试运行；不能由可能在 `main` 前退出的候选自己负责回滚。
2. 124 在候选启动入口串行注册回执收集器。使用与真实入口相同的 129 数据根检查（隔离测试根）、101 首帧和 130 全部必选引擎清单/握手；试运行不触碰真实用户根，不能代替普通启动的迁移确认。仅三者全部成功，才经 119 的受保护本地通道向启动器发 `Ready(attemptId, appBuild, engineBuild)`；任一失败返回具体阶段。129/101/130 只暴露结果，不依赖 124。
3. 启动器核对进程、尝试 ID 和版本，拒绝重复/过期回执。确认候选试运行正常结束后原子选择新组合并记 `AwaitingFirstStart`，再进入普通启动。收到失败、进程未启动/提前退出、取消或超时则终止并确认试运行已停、保留旧组合并报告；停止或发布结果不明时冻结，重启后先按日志和实际选择器对账，不重复激活。启动器自身中断也走此路径。
4. 正式启动确认前保留最后可用组合。首次正式启动同样由启动器观察 129、101、130 的真实结果；正式回执与试运行按阶段和进程分隔，三者均成功才持久化 `Committed`。等待人工迁移/解锁时暂停自动判错，取消或数据冲突按 §2.3 保留恢复入口，不能误判为健康。启动失败只回退经复核可兼容的程序/引擎组合；新数据已变更或无法验证兼容时按 I-5 保留两根并进入恢复，不得覆盖数据、循环降级或把旧回执当成功。没有新更新事务的普通启动仍按 §2.3 分能力降级。

### 8.6 隐私

- 无遥测；更新检查只发标准 HTTPS 元数据；不发送文档/路径/密钥。
- AI provider 请求只在用户触发时发出；密钥 Stronghold；日志不含内容。

---

## 9. 测试与验收

### 9.1 层级

| 层 | 要证明什么 | 最小执行入口 |
|---|---|---|
| 当前旧版 | 旧写作/标签语义及回归 | 见 §9.2，旧工程脚本不包含 NSH |
| 技术验证 | 纯状态机、写作封套、真实无 WebView 窗口 | 见附录 C 和执行记录 |
| worker | 真实开存、协议边界、故障恢复、未授权访问失败 | NKO-003/004/016，强制引擎样本不跳过 |
| 产品端到端 | NSH/native window、键鼠、原生中文 IME、焦点、权限、跨标签、热切换 | Linux Wayland 主路径和 X11 兼容分别留证；Windows/macOS 使用原生 runner/机器单列；任何模拟窗口/浏览器都不能替代对应 OS |
| 兼容与性能 | 文件回读、版面、公式、内存、帧时间 | 固定样本和机器，附录 E/J 与交互规范 §12 |

### 9.2 必跑门禁

- 仓库根现有门禁（有 pnpm 直接用，否则各条前缀改用 `npx --yes pnpm`）：最小相关回归 → `pnpm typecheck` → `pnpm lint` → `pnpm test` → `pnpm perf` → `pnpm --filter @nekowite/desktop e2e` → `pnpm build`。完整旧端 CI 对照 `bash scripts/gate.sh --with-e2e`；脚本内部直接调用 `pnpm`，须确认脚本环境的 PATH 有该命令，否则单列 CI 对照阻塞，不能拿逐条回退冒充。涉及旧端 Rust/IPC 或旧包时另跑对应完整门。
- 原生 Rust 每个实际 manifest 单独运行：`cargo fmt --manifest-path "$manifest" --all -- --check`、`cargo clippy --manifest-path "$manifest" --locked --all-targets -- -D warnings`、`cargo test --manifest-path "$manifest" --locked --all-targets`、`cargo build --manifest-path "$manifest" --locked --all-targets`。示例二进制测试须确认确实被收集。无根 Cargo workspace 时不在根裸跑。
- `planned` 入口由相应任务先落地；随后在每个平台的原生 runner 执行锁定 manifest 的 fmt/clippy/test/build，并记录 target triple、实际测试数和硬件/OS。Linux X11、真实 Wayland、Windows、macOS 运行证据分列；缺引擎、工具链、输入法、原生 runner 或样本的相关门保持阻塞，不能拿没有跑的命令、0 tests、SKIP、Xvfb 或旧日志判通过。
- 修复先复现失败；权限和文件不变量必须跨 IPC/进程验，不只测 helper。一次发布对同一冻结源码与引擎 manifest 分别在原生 OS runner 构建；Linux AppImage/deb/rpm 必须一次构建，Windows/macOS 按冻结格式分别构建，全部从安装产物复验，不借 dev 树、PATH 或用户凭据。

### 9.3 发布门

- 0.1 完整发布必须让 Linux Wayland 主路径/X11 兼容、Windows、macOS 的每个冻结 OS/CPU/package entry 都通过原生行为和兼容门；任一 entry 未过即阻塞整版发布，不得静默只发通过的 OS。
- 无阻断或严重缺陷；目标平台性能预算按实测校准。
- Linux 最小验收组合是 Debian/Ubuntu 的 deb、Fedora 的 rpm，以及 Debian/Ubuntu/Fedora/Arch 上同源的 AppImage；Arch 是运行环境，不新增包格式。Flatpak 若入选另列。各组合及 Windows/macOS 的 package/OS floor 都须安装/卸载/升级通过；某一平台失败不能由其它平台通过补位。
- 每 OS 的引擎包缺失/损坏/版本不匹配降级和受信/不受信子进程隔离路径通过；缺 NKO-120 资格的 target 不开放对应执行通道。
- 每个冻结 target 的 Slides 嵌入媒体支持 profile、离线 decoder/runtime/resources、进程隔离和拒绝/降级路径通过 E-69；不能用 Linux GStreamer 证据代替 Windows/macOS backend。
- 每个新装/升级入口从实际包启动，按 E-01–03 和 E-59 证明按清单与握手禁用受损引擎、迁移确认先于打开数据、取消可恢复、重复启动幂等；仅验证安装脚本或迁移库不足以放行。
- 签名更新及 app/engine 分离升级、暂存、失败回滚通过 E-66；DOC/Sheets/Slides/PDF 的 PDF 副本导出和 native print service 通过 E-67/68；原生输入/快捷键/HiDPI/单实例通过 E-65。
- 许可证/第三方 notices 完整，且每个产物含相同已冻结 engine/resources 清单。

---

## 10. 路线图、任务与子代理并发

### 10.1 阶段和 Gate

按可交付能力而非某个日期排期。同一阶段内按下表依赖推进；阶段编号不是全局串行锁。**文档门**为一次独立完整审计：冻结候选 v2，对任务依赖/引用、示例/链接、真实消费者、平台证据和风险闭包进行全范围核验；有 finding 时由主审先修订并重冻，再由非作者对 finding 及受影响依赖/文件域做有记录的 targeted follow-up，直至闭环，不重复无关的全量审计。**可撤销的早期开发例外**：依据用户 2026-12-22 明确要求“启动开发工作，边开发边完善文档”及“开发不要停”，文档门尚未通过时仅授权三个纯领域模块：NKO-102[格式身份]、NKO-102[保存绑定] 的已接线会话/票据/关闭门切片、NKO-106[纯提交策略]。保存绑定的精确文件域见 §10.2 子切片准入卡，不得扩写为独立无消费者状态机；Unknown 只产生 fail-closed reconcile lock，无解除 API。该例外不解锁 NKO-101、真实 IO、文件 adapter、主窗口、完整 NKO-102 父任务或产品；不得据此宣称文档或产品通过，主审可随时撤销并停止/回退未接入改动。H5 不再是前置任务。

| 阶段 | 出口与验收 | 失败时的边界 |
|---|---|---|
| Phase 0 技术验证 | G0 = NKO-007 汇总；分 Shell、Office、数学、各 Craft、Draw、性能单独给出 go/no-go | 阻断沿实际依赖传播。Shell、文本、ACP 不等 Office；单分支通过不等于全 G0 |
| Phase 1 桌面与写作 | G1 = 101–107、117/118/129 的身份与启动迁移、109/110 的 MD/MDX 与 TeX 源码切片、112–114 的基础资源服务、122 的通用审查 UI 和 128[TeX] 的格式 adapter；真窗口保存重开、批准/拒绝 | 编译 108 不阻断源码；仅有 headless 不得过 G1 |
| Phase 2 Sheets | G2 = 201–203、128[Sheets] 及本格式 109–111 的工作副本与 v1 数值矩形回写（桥接 §3.3，公式/样式走结构化命令另验） | 公式缓存或格式丢失不得开放对应写入 |
| Phase 3 Slides | G3 = 301–304、128[Slides] 与本格式 109–111 的单 run 文本回写及工作副本；304 是首批公式硬门；按 E-69 在隔离的同版引擎与资源上验支持 profile 的离线音视频播放和解码隔离，安装包复验归 G5，公式 Agent 命令另验对象能力，不借普通文本 profile 回写 | 无放映、公式插入/编辑/往返、媒体播放/资源或隔离证据不能以缩略图替代 |
| Phase 4 Writer DOC | G4 = 401–404、902[DOC]、128[DOC] 与本格式 109–111 的单 run 文本回写及工作副本；402 首选原生 OMML，明确逐构造能力和兼容表示 | 基础正文可先实施，但不能跳过公式 Gate 宣称本批完整；图片不得冒充原生 OMML |
| Phase 5 发布 | G5 = 115、121、123–127、128[PDF]、129、130、502；NKO-501 先产同源包，随后 Linux、Windows、macOS 的全部冻结 OS/CPU/package matrix entry 必须全过，覆盖 G1–G4、119/120 与 §9.3 | 任一平台/entry 未过即阻塞完整 0.1 发布，不得只发其余 OS 或静默移除失败目标；部分平台 preview 需另获明确产品决定 |

### 10.2 派工任务

`—` 只免任务前置，**不免文档门（§10.1 登记的可撤销早期开发例外除外）、设计审查、工具和样本前提**。数字均指同表 NKO 编号，逗号是 AND；`[格式]` 按指定格式单独实例化，`[all formats]` 展开为 MD/MDX、TeX、Sheets、Slides、DOC、PDF；NKO-128 的 adapter 实例是 TeX/Sheets/Slides/DOC/PDF，MD/MDX 入口由 NKO-122 提供。`S` = `spikes/nekooffice-nsh-shell`，`W` = `S/examples/workspace`，`C/name` = `crates/nekooffice-name`，`A` = `apps/nekooffice/src`。除既有 S、RaTeX 和旧端外均为 planned；各行是最大目录界限，具体 brief 必须列文件。每行在开始前由主 session 指定唯一 owner 与非作者 reviewer，并在执行记录写姓名/模型/权限域；未指定 reviewer 不得写代码。验证列的命名用例为目标，绑定命令见附录 C、D。

| ID | 单项行为 | 文件域 | 依赖 | 验收 / 失败处置 |
|---|---|---|---|---|
| NKO-001 | NSH 原生 target/API、无 WebView 与打包可行性 | S（只作 Linux/X11 参考）；只读目标 crate/Cargo/NSH 证据与执行记录 | — | 分列 Linux Wayland/X11、Windows、macOS 的 crate/API/toolchain/CPU/OS 下限、打包工具；取证每目标 Slides 媒体 playback/decoder backend、支持 profile 与离线资源可行性；未证 target 作为发布阻塞记录，不得静默删除 OS 或从 Linux manifest 外推 |
| NKO-002 | RaTeX core 与 Linux GTK/NSH 公式路径取证 | `spikes/nekooffice-ratex`、`S/adapter-ratex` | — | 分别验 CJK/坏输入/DPI/主题；GTK 0.9 standalone 与 NSH 0.11 Linux adapter 单列；其他 OS 的 native formula surface 归 119/502，不能从 GTK 证据推断 |
| NKO-003 | 真实 worker 最小开改存 | `spikes/nekooffice-lok` | 015 | DOCX/XLSX/PPTX 各改一处另存重开，损坏或读取不到值则停用对应写 |
| NKO-004 | 接 Ely IPC 生命周期 | `spikes/nekooffice-lok/src/ipc` | 003,119 | §3.2 分帧、错 id、取消、背压、失联、旧世代；按已选 OS transport/peer identity adapter 分开验 |
| NKO-005 | 原生 tile 命中/滚动与 target view | `spikes/nekooffice-lok-view` | 001 的运行证据,004,119 | Linux Wayland、Linux X11、Windows、macOS 分别核对快滚/缩放/换页；缺证 target 只读并报告 |
| NKO-006 | 输入转发与原生 IME | 同 005 的 input | 005,119 | Linux Wayland/X11、Windows、macOS 中文输入组合/提交/取消/跨格/剪贴板分别实测；合成按键不替代 IME |
| NKO-007 | 技术门汇总 | 执行记录（主审） | 001,002,003,004,005,006,008,009,010,011,012,013,014,015,016,017,119 | 逐域记录 target、版本、结论与未测；缺任何产品目标证据不报全 G0 |
| NKO-008 | Wordcraft 取舍 | `spikes/nekooffice-wordcraft` | 固定消费方 rev | UI 无关编译、DOCX/ODT/旧 DOC、分页与未知部件；不可用保留 LOK |
| NKO-009 | Gridcraft 取舍 | `spikes/nekooffice-gridcraft` | 固定消费方 rev | 公式重算、ODS 损失、XLSX 往返、选区；无双计算 |
| NKO-010 | Deckcraft 取舍 | `spikes/nekooffice-deckcraft` | 固定消费方 rev | PPTX/ODP 缺口、命中、放映；不启用未过门后端 |
| NKO-011 | Draw 导入分级 | `spikes/nekooffice-draw-pdf` | 003,004,005,006 | 页图/对象能力、编辑、导出回读及签名等负例，只写副本 |
| NKO-012 | 迁移写作保真基线 | `W/envelope.rs`、`W/envelope_tests.rs` | — | 移植 MD/MDX 封套纯模块；按附录 C 验证，非完整编辑器 |
| NKO-013 | 多文档与 Writer 模式状态机 | `W/tabs.rs`、`W/tabs_tests.rs` 及执行记录 §3 指定的关闭/保存分片 | — | 重复打开、四种源格式归三模式、切签、关闭、过期保存；不碰磁盘 |
| NKO-014 | NSH 原生交互探针 | W 其余 UI 与测试 | 012,013 | 真窗口从两层首页创建/切签/关闭、验证源封套；不冒充 Office 引擎或保存 |
| NKO-015 | 定位引擎与配对基线 | `spikes/nekooffice-lok` 的 discover 入口 | 固定研究版；候选内核缺失也须可诊断 | 核验 build id、worker 及补丁、缺失/损坏/不符；失败列缺件，不下载替代 |
| NKO-016 | 宿主提交与恢复故障注入 | `spikes/nekooffice-lok` 的 save 入口 | 004 | §3.7 外部变化、满盘、提交不明与崩溃恢复；拒绝危险覆盖 |
| NKO-017 | 固定环境性能基线 | `spikes/nekooffice-lok-view` 的 perf 入口 | 006,014 | 附录 J 冷热分开实测，注明未测和偏差；不可删失败样本 |
| NKO-018 | TeX 提供者与隔离资格 | `spikes/nekooffice-tex` | 受控测试引擎 | `compiler_policy` 目标，缺包/断网/禁执行/越界/终止；不合格只禁编译 |
| NKO-019 | Linux Bubblewrap/Unix 进程授权与监督 fixture | `spikes/nekooffice-agent-host` | 受控 Linux 测试进程 | 只证明该 Linux 环境的 bwrap/process_policy：拒绝绕过、撤权、退出、后代进程与目录隔离；不代表 Windows/macOS 或完整发布 sandbox，原件移交另验 E-52 |
| NKO-100 | 原生应用组合根与端口 | `apps/nekooffice`、workspace 入口 | 001 运行通过,014,119,依赖变更另批 | 按目标把 119 的 host 接入 `A/main.rs` 和 app manifest，替换仅 Linux 的 bootstrap 限制；真实主窗口可启动，固定路由/命令 ID；未过保持 spike |
| NKO-101 | Home 及同窗标签 | `A/home` | 100,102,106,129 | 只在已验证根接入会话与存储；§2.3 统一待开入口、占位签状态/重试/关闭、首帧结果；按 F5 持有应用和 worker 共用的恢复面板与选择端口（E-15/16）；向 130 提供带票据的格式打开/释放端口及默认禁用的引擎命令状态和修复提示槽；附录 G/L，提供设置页注册槽，进文件夹、星标、模板、回收站、搜索、保存历史列表与恢复副本（E-70），空/错态可恢复 |
| NKO-102 | 文档会话及写入队列 | `C/docs` | 100,013 | §4.1–4.2 六类文档同窗去重、输入与关闭；持有 F5 恢复选择票据、§2.3 占位签尝试票据和状态，重试/替换/关闭拒收旧结果；MD/MDX 同模式但保留源格式；保存绑定复用 `SaveTicket`，绑定不透明 target 与 per-open owner generation，严格拒绝旧 owner/target/open 回执；`Unknown` 进入 fail-closed reconcile lock，保持 dirty 并阻断该签的保存/关闭，不把回读内容当成功；不持有窗口、不做 IO。
| NKO-103 | MD/MDX 写作与公式 | `C/note`、`C/math`、`C/math-ui` | 002,012,101 | 实现 LaTeX §5.2 的纯内存公式缓存键、双上限和局部代际接口，验证不落盘；复跑迁移语料、未知片段/粘贴/撤销/源码切换，失败显源不删内容 |
| NKO-104 | ACP 去宿主耦合 | `C/agent` | 100,019,120 | fake transport 与真实协商、拒绝、迟到/恢复；OS sandbox/process ports 对每个目标验证，无能力即禁用 |
| NKO-105 | 原生 Agent 会话、权限与提案 UI | `C/agent-ui` | 101,104 | 真实会话、流式、动态配置、取消/重连、审查状态；提交另验 |
| NKO-106 | 本地文件与恢复/索引 | `C/storage` | 102,119 | §3.7、§4.3–4.7、附录 F；提供 `settings.json` 单写队列、按域合并与原子提交/回读端口（个性化 §4）；分片实现 vault、锁定/解锁、索引、监视、回收站、保存历史暂存/淘汰/列举/恢复副本（E-70）与崩溃恢复点的生成、枚举、校验、读取和丢弃确认（F5）；按 Linux/Windows/macOS 验路径授权、原子替换/durability 与磁盘满/flush 失败；失败不覆盖，索引可重建；不迁移旧数据 |
| NKO-107 | 完整 TeX 源码会话 | `C/tex` | 012,101 | 无编译器仍可编辑保存；切签和恢复正确，未编译不显示成功 |
| NKO-108 | 受控编译与预览 | `C/tex-worker`、`C/tex` 的编译接线、日志和预览视图 | 107,018,120 | 复用 107 的项目/源码会话；在 `C/tex` 接入 `TexCompiler`、日志诊断和预览，进程执行只在 worker；提供隔离后的编译器版本/离线资源握手端口给 130；见 TeX §10–12；逐 OS 隔离/取消/超时/过期验证；旧结果不替换有效预览 |
| NKO-109 | 受限实时快照与按需文件包 | `C/agent-documents` 的 snapshot | 105,本格式 owner | 未保存内容、身份、截断与表示分级；无权限不导出 |
| NKO-110 | 批准差异并提交 | `C/agent-documents` 的 `proposal`（首例独占 `core` 和 `note`，其余只写各自格式子目录） | 109[格式],对应命令可达,非首例须等 MD/MDX 首例的公共提交端口冻结 | 同一批次只提交一次；冲突/撤权/部分落地/恢复；无映射只能草稿 |
| NKO-111 | Office 真实副本、协调外编 | `C/agent-documents` 的 exchange | 105,019,106,120,本格式 Office owner | 按 Sheets/Slides/DOC 提供 128 可调用的工作副本、差异验证、显式导入/另存和受限原件移交/对账端口，无需先有中间包；禁双写、按 OS 监督停止并验证、重开或恢复；原件另需独占保证 |
| NKO-112 | 主题资源/系统偏好模型、版本化快照和故障回退 | `A/appearance` | 101,106,119 | 设置页和左下入口；主题偏好经 106 单写队列保存并处理失败/迟到；从 119 读取和订阅系统配色及减少动效，恢复前台重读；配色可选跟随/手动，减少动效始终跟随系统，不写入偏好；浅深/新增主题/坏包；发布单调 `ThemeGeneration` 快照；本任务不修改各视图 consumer，NKO-121 负责接线 |
| NKO-113 | 多语言资源、原生菜单文案与热切换 service | `A/localization` | 101,106,119 | 设置页语言选择；语言偏好经 106 单写队列保存并处理失败/迟到；消费 119 系统语言初值、变更与恢复前台重读，手动选择不被系统通知覆盖；全界面/可访问标签/长文案/回退；发布单调 `LocaleGeneration` 快照；文档内容和公式不被改写，NKO-121 负责跨 crate 接线 |
| NKO-114 | 默认 Noto CJK 资源、字体来源偏好与版本化字体快照 | `A/fonts` | 101,106,119 | 设置页字体选择与 119 字体枚举、变更接线，区分仅显示的 editorViewFont 与新文档默认样式；字体偏好经 106 单写队列保存并处理失败/迟到；无系统 CJK 环境、系统字体选择/移除/回退、地区字形和高 DPI；发布单调 `FontGeneration`，NKO-121 负责各视图和渲染缓存适配 |
| NKO-115 | 全产品热切换跨域回归 | `tests/e2e/appearance` | 103,105,107,108,109[all formats],110[all formats],112,113,114,116,119,121,122,123,126,128[TeX,Sheets,Slides,DOC,PDF],201,301,304,401,402 | 真窗口逐一打开 DOC/MDX/TeX/Sheets/Slides/PDF，在 IME、放映、提案审查/应用、未保存内容与后台 Agent 活跃期间切换；包含 E-29 设置不可写、跨域交错/旧写迟到与重启回读，以及 E-55 两份 TeX 编译一取消一继续的竞态；过期资源不能复活、内容/焦点/撤销不能串状态；按平台矩阵取证 |
| NKO-116 | 生产 LOK/视图接线 | `C/lok`、`C/lok-view` | 006,016,102,120 | 只在 NKO-120 对目标 OS 的 worker 隔离资格通过后接入生产；移入已验收客户端和输入路径，app 注入，向 130 提供带代次的握手/断连结果，断连立即冻结受影响会话、废止旧句柄并向 130 报告可恢复信息（E-15）；不合格 target 不处理不可信文档 |
| NKO-117 | 统一 NekoOffice 产品身份与命名消费点 | `A/identity`、产品/包清单与命名消费点，integration owner 逐文件串行授权 | 100 | 形成旧→新 ID 映射并接真实入口；显示名、identifier、package、二进制、desktop/MIME/单实例/数据根一致；历史参考不盲替换 |
| NKO-118 | 旧数据副本迁移、切换与回退 | `C/migration`，经 storage 端口做 IO；旧根只读 | 106,117 | 向 129 提供只读发现、确认后执行、对账和回退端口；版本化复制、内容/权限/Stronghold 可解锁性校验、原子切换、幂等恢复；取消/满盘/旧新并行/新数据已变更时不覆盖 |
| NKO-119 | 跨平台原生 host/OS adapter seams | `C/platform`，与文档模型/worker 端口严格分离 | 001,002 | Linux Wayland/X11、Windows、macOS 分别实现并在 native runner 验窗口及单屏全屏进入/退出、原生文件选择/原子替换/文件监视通知、IME/文本服务、native keymap、HiDPI、单实例、系统配色/语言/减少动效的初值和变更通知、字体枚举与变更、IPC/peer identity、剪贴板（原生系统通知列为后续，0.1 不建无消费者端口）、打印、更新暂存/原子替换/独立试运行监督与启动回执通道、媒体播放/解码生命周期与 accessibility；每目标验证 NKO-001 冻结的嵌入媒体 profile、offline runtime/resource 和隔离路径；提供基于已验 RaTeX core 的 formula surface 和子进程监督/sandbox ports；真实缺口显式登记，不冒充已运行 |
| NKO-120 | 各 OS 子进程隔离与监督资格 | `spikes/nekooffice-platform-sandbox` | 019,119 | 对 Linux、Windows、macOS 的 LOK worker（含其承担的媒体解码）、ACP/Agent CLI、TeX worker、外编进程和独立 media decoder process 分别实测网络/文件/资源限制、权限撤销、取消与整个进程树停止；若媒体解码在 LOK worker 内执行，必须证明受该 worker sandbox 同等约束；每平台有独立负控，任何 worker/decoder/进程未过则禁该 target 相应不可信输入/播放/执行路径 |
| NKO-121 | 主题/语言/字体快照接通所有产品 consumer 与缓存代际 | `A/personalization-integration`、`A/home`、`A/engine_startup`、`A/updater`、`A/export-print`、`A/agent-review/shell`、`A/agent-review/format-adapters/{tex,sheets,slides,doc,pdf}`、`C/agent-ui`、`C/lok-view`、`C/math`、`C/math-ui`、`C/note`、`C/writer`、`C/sheets`、`C/slides`、`C/tex`、`C/pdf` | 101,103,105,107,108,112,113,114,116,119,122,123,124,125,126,128[TeX,Sheets,Slides,DOC,PDF],130,201,301,304,401,402 | NKO-128 的各格式 adapter 接通后，Home、引擎状态与修复提示、更新与导出/打印对话框、通用 Agent review shell、TeX/Sheets/Slides/DOC/PDF review adapters 与每个消费视图均订阅不可变 `ThemeGeneration`/`LocaleGeneration`/`FontGeneration` 快照；只消费 NKO-119 ports，不改 platform adapter；按实际变化刷新 UI/源码/文档/TeX 预览视图/PDF/LOK/Agent review 缓存，不改变编译代次或修改 worker；由 `C/math-ui` 向 `C/math` 传数学字体/绘制参数，实测条目/内存双上限、相关变化失效、仅 UI 字体/语言切换命中、锁定/关闭释放与旧代际拒收（E-39）；`C/note` 只在 MD/MDX 渲染视图应用 `editorViewFont`，验证不影响新文档样式、打印与导出（E-60）；真窗口校验 DOC/MDX/TeX/Sheets/Slides/PDF 每种规定视图、失败回退及内容/dirty/undo/revision 不变 |
| NKO-122 | Capability-driven Agent 提案审查 UI shell 与 MD/MDX 首个真实入口 | `A/agent-review/shell` | 101,102,105,106,109[MD/MDX],110[MD/MDX] | 主窗口从真实 Agent 会话载入带身份/revision 的 MD/MDX 提案；通用 shell 展示差异、拒绝/取消/批准/应用，为 128 预留工作副本、移交及对账的可选操作槽，撤权/冲突/重复提交状态明确；公开格式无关的 capability contract 供 NKO-128 adapters 消费；测试走真实命令端口，不以 mock 截图代替用户路径 |
| NKO-123 | 原生输入、快捷键映射、HiDPI 与单实例 consumer 接线 | `A/native-input`、`C/note`、`C/lok-view`、`C/math-ui`、`C/agent-ui`、`C/tex` | 001,005,006,100,103,105,107,108,116,119,129 | 只消费 NKO-119 已冻结的 native ports，不改 adapter；Note/TeX/Agent/native math 控件与 LOK tile 验 IME preedit/commit/cancel；`Primary` 映射在 Linux/Windows 用 Ctrl、macOS 用 Command；快捷键冲突/系统保留键、HiDPI 缩放、单实例启动/文件转交接入 129 预留的队列，在每个 native runner 实测迁移期间不提前打开 |
| NKO-124 | App 与引擎独立的签名更新/下载/校验/激活/回滚 | `A/updater`、`A/bin/update_launcher.rs`；`A/main.rs` 启动接线及 bin 注册由 integration owner 串行交接 | 001,100,101,117,119,127,129,130 | 实现 §8.5 独立启动器、收集器和持久化对账；消费 119 监督/替换端口、127 清单与 129/101/130 启动结果，不改 adapter/packager；app 与 engine 分别验签；E-66 逐项试运行、正式启动、回退。失败不丢最后可启动组合，版本不匹配和恢复状态有明确 UI，包管理器组件只提示 |
| NKO-125 | DOC/Sheets/Slides/PDF 导出与打印产品接线 | `A/export-print` | 106,119,201,301,401,126 | 只调用 NKO-119 print/file ports 和格式 owner 导出 API；不改 platform/format owner 文件；从真实窗口按格式导出 PDF 副本并调用目标 OS print service；保存/导出/打印结果分阶段报告，取消/满盘/服务失败不覆盖原文件，已成功导出的副本保留；覆盖 E-67/68 |
| NKO-126 | PDF 打开/查看/批注与受限保存会话 | `C/pdf` | 011,102,106,116,119,120,903 | 对照 Draw 能力矩阵打开 PDF；支持页图/可编辑对象的能力分别标注，按 E-57 从主窗口新增、修改、取消批注，编辑只写副本并重开回读；基于 903 提供 PDF 副本导出、打印准备 API 和明确失败状态供 125 消费，不调用 OS 打印服务；不支持、损坏或隔离不合格时安全降为只读/拒绝写，不把页图冒充对象编辑 |
| NKO-127 | 引擎包 manifest 与稳定 API 契约 | `C/engine-pack` | 001,015,119 | 定义 versioned target/ABI/resource manifest、包内清单校验、发现/解析/兼容性查询 ports；不实现网络更新、安装激活或 release packaging；契约供 NKO-130 启动检查、NKO-124 updater 和 NKO-501 packager 分别消费 |
| NKO-128 | Agent 提案审查格式 adapter（按格式单独实例化） | `A/agent-review/format-adapters/{tex,sheets,slides,doc,pdf}` | 122,109[format],110[format],本格式 owner,仅 Office 另需 111[format] 及对应结构化工具 | 每格式一任务实例；Sheets/Slides/DOC 分别在 Agent 面板接入本格式 111 工作副本与外编协调、结构化工具审查和结果，按桥接 §7 验 E-49/52/56，未获独占只允许副本；把格式提案/权限/修订号映射到 NKO-122 capability contract，真实主窗口可审查/拒绝/批准/应用；不支持写入的能力显式只读，不伪造 apply；不修改通用 shell 或格式 owner 文件 |
| NKO-129 | 主窗口启动时选择数据根与确认迁移 | `A/startup_migration`；`A/main.rs`、`A/app.rs` 的启动接线由 integration owner 串行交接 | 100,106,117,118,119 | 按 §2.3 和 I-5，从真实启动入口调用 118，提供确认/取消/重试/退出、对账与恢复；持有启动期唯一待开队列，向 123 提供按请求 ID 入队与去重的端口；119 的单实例转交和命令行共享此队列。向 Home 只交付已验证根和带 `requestId` 的待开意图；暴露根检查进度/结果供 124 观察，支持隔离根试运行。启动窗口使用随包资源，不依赖加载待选根的设置；E-59 验证未决时无默认库/会话/索引写入，回退不覆盖新数据 |
| NKO-130 | 应用启动时校验随包引擎并按能力启用命令 | `A/engine_startup`、`A/home` 的状态/命令接线；启动入口串行交接 | 101,103,107,108,116,119,120,127,129,201,301,401,126 | 按 §2.3 第 5–6 步调用 127 与 116/108 的握手端口，向 124 发布带代次的就绪/失败结果；经 101/102 结算占位签票据并释放过期句柄；把 116 断连送入 101 恢复面板，重启并重验握手后按 F5 加载用户确认的副本（E-15/16）；检查失败、取消、断连、旧代迟到不放行；真实启动覆盖 E-01–03，禁用受影响的打开/新建/恢复/编译，显示原因和修复安装入口，Home 和源码仍可用。只在集成时组合各端口，不把引擎就绪作为 101/103/107 独立工作的前置 |
| NKO-201 | Sheets 编辑与保存 | `C/sheets` | 009 取舍,101,116 | XLSX/ODS、CSV 导入导出、公式栏粘贴；提供 format-owned PDF export/print-settings API 与明确失败状态供 NKO-125 消费，本 crate 不调用 OS print service；Esc 取消本次输入且不改旧值 |
| NKO-202 | Sheets 结构化工具 | `C/agent-documents` 的 sheet | 105,110 公共部分,201 | 值/公式/范围类型，授权、拒绝、过期与撤销，复用提案执行端口 |
| NKO-203 | Sheets 兼容回归 | `tests/samples/sheets` | 201,202 | 日期系统、合并、中文、公式、旧缓存及大表；失败缩小声明 |
| NKO-301 | Slides 编辑、保存与放映 | `C/slides` | 010 取舍,101,116,119 | PPTX/ODP、排序、备注保留；经 119 进入单屏全屏放映，验键盘/点击翻页、隐藏页、Esc 和焦点恢复（E-08）；媒体只通过 platform media port 播放，不实现媒体编辑；每 OS 由 NKO-001/119 冻结支持的嵌入媒体 profile 并按 E-69 实测，缺 backend/resource 或隔离证据则该 target 的 Slides/G3 不开放；提供 format-owned PDF export/print-settings API 与明确失败状态供 NKO-125 消费，本 crate 不调用 OS print service；失败保留原稿 |
| NKO-302 | Slides 结构化工具 | `C/agent-documents` 的 slide | 105,110 公共部分,301 | 稳定对象 ID，重排/删除冲突，拒绝/撤销 |
| NKO-303 | Slides 兼容回归 | `tests/samples/slides` | 301,302 | 母版/备注/动画/隐藏页/旧帧，不以截图代替放映 |
| NKO-304 | 首批 Slides 公式对象 | `C/slides` 的 math | 002,103,301,902[Slides] | 优先原生数学对象；插入/修改/撤销、缩放/旋转/对齐和放映，PPTX/ODP 重开回读几何、对象身份与表示（E-41）；共用 NKO-103 的公式模型/UI 契约，不修改公共 crate，兼容图片须显式选择且保源，不称原生 |
| NKO-401 | DOC 文档编辑 | `C/writer` | 008 取舍,101,116 | DOCX/ODT 样式/查找/打印版式与打印设置、PDF export/print-preparation API、重开；只准备格式输出，不调用 OS print service；真实窗口打印/导出由 NKO-125 接线并经 E-67/68 验证，拒绝危险覆盖 |
| NKO-402 | 首批 DOC 公式，OMML 优先 | `C/writer` 的 math | 002,103,401,902[DOC] | DOCX 原生可编辑数学优先；ODT 数学对象分别验证；共用 NKO-103 的公式模型/UI 契约，不修改公共 crate；源/结构/可编辑性与目标应用回读，拒绝静默图片降级 |
| NKO-403 | DOC 结构化工具 | `C/agent-documents` 的 doc | 105,110 公共部分,401 | 段落/范围/样式，锚点冲突与撤销 |
| NKO-404 | DOC 兼容回归 | `tests/samples/writer` | 401,403 | 页眉、修订、表格、字体、版面；不支持项保留或拒写 |
| NKO-501 | 全目标完整包、安装/升级与回退 | `packaging/{linux,windows,macos}`、`scripts/` 下新建的 NekoOffice 打包脚本（共享 CI 由 integration owner 串行接入） | 007,001 打包,017,G1–G4,108,115,117,118,119,120,121,122,123,124,125,126,127,128[TeX,Sheets,Slides,DOC,PDF],129,130,301,304,402,114,范围冻结,011,903 | Linux/Windows/macOS 每个冻结 OS/CPU/package matrix entry 都随包带完整 Office/Draw/PDF 引擎、Noto CJK 与 NKO-001/119 冻结的媒体 playback runtime/codec/resources；engine manifest/pack API 使用 NKO-127；签名更新与独立启动器由 124 提供；按组件归属打包并验证稳定启动入口、自管试运行/回退或系统升级恢复；逐包保留 129 的应用内迁移入口；Linux AppImage/deb/rpm（及 NKO-001 若入选的 Flatpak）从同一快照构建，按 §9.3 覆盖含 Arch 在内的宿主组合，Windows/macOS 原生包按 NKO-001 冻结并同源复验；任何一个 entry 失败即阻塞完整 0.1 发布，不得静默只发其他 OS |
| NKO-502 | 整体验收 | `tests/e2e`、`tests/samples` | 115,121,122,123,124,125,126,127,128[TeX,Sheets,Slides,DOC,PDF],129,130,301,501,108,304,402,119,120,011,903 | 对 Linux Wayland/X11、Windows、macOS 全部冻结 matrix entries 验收 E-01–70（含逐包 E-01–03、58、59）、完整 Office/Draw/PDF 更新/导出/打印/媒体播放、公式、字体、迁移与同源完整产物；任一 entry 未过即不发布完整 0.1，不得静默部分发布 |
| NKO-902 | 原生 OMML/ODF 数学互操作资格 | `spikes/nekooffice-omml` | 003,004,本格式后端取舍 | 分 DOC/Slides 取证；优先复用成熟解析/转换/过滤器，实测语义、编辑与往返损失，结果由 402/304 消费，不自动更换文档后端 |
| NKO-903 | Draw 原生处理 | `C/pdf` | 011,101,116 | 逐文件分级；验证真实文本和图形对象编辑，向 126 提供逐类批注能力、保留/拒写结果与副本回读（E-57），不覆盖原 PDF |

**依赖解释**：本格式 owner = Note 103、TeX 107、Sheets 201、Slides 301、DOC 401、PDF 会话/能力 owner 126（由 Draw engine owner 903 提供）。NKO-128[format] 分别实例化 TeX/Sheets/Slides/DOC/PDF 的 Agent review adapter；其中 Sheets 另等 111[Sheets] 和 202，Slides 另等 111[Slides] 和 302，DOC 另等 111[DOC] 和 403；111 与相应结构化工具都不反向依赖 128。TeX 与 PDF 不要求 Office 外编；MD/MDX 首个真实入口由 NKO-122 的通用 shell 提供；NKO-115 只负责回归，不承担任何产品 UI。902[DOC] 的“本格式后端取舍”为 008，902[Slides] 为 010，二者可独立验证；902 不依赖 304/402，避免“先实现公式才能评估公式”的环。119 只建立 OS adapter ports/target host seam，不改文档 owner 或 wire 语义；120 在 019 的 Linux fixture 之外逐目标取证隔离，不把 Linux bwrap 继承成通用方案；104/108/111/116 的不可信进程路径必须等 120。结构化工具和文件包共用授权/预览/提交端口，由 110 的公共部分统一实现（先以 Note 验证），不要求结构化编辑实际生成文件；202/302/403 的写入验收需该公共部分。三 Craft 必须做取舍，若整体引擎未达标，保留 LOK 并移植通过门的命令/测试，而不是启用双写。

**子切片准入（只缩小一次交付的范围，不改变父任务出口）**

- 001 的 API、运行、打包逐 target 取证；002 的数学 core 与 Linux 控件证据分开。119 的单个 adapter 等该目标的 001 API 与所需 002 core，不能反过来等产品窗口或 120 的进程验收。100 的平台入口等本目标 001 运行、014、119 对应 host 与依赖审批。119 验适配器自身，100 验应用启动，123 再验编辑器真实输入，502 验安装产物；不能循环引用后一步作为前一步的证据。
- **102[会话内核]** 的输入是 013 与 100 已审的 bootstrap 工作区及命令边界，不依赖窗口 API。其 Writer 身份/票据通过后，`102[格式身份]` 扩展 Sheet/Slide/Pdf 的打开与切换；`102[保存绑定]` 是复用现有 `SaveTicket` 的纯领域垂直切片：票据携带不透明 target 与 per-open checked owner generation，`Saved` 只接受相同 open/target/owner/current ticket 且只清 captured revision；`Failed/Cancelled` 仅代表已证明未发布的拒绝，保持 dirty 并可重试；发布结果不明则保持 dirty/saved_revision、清普通 in-flight 并进入不可解除的内存 fail-closed reconcile lock。锁定标签不可保存/重绑/换 owner，任何包含该签的单签/其他/右侧/窗口关闭集合与迟到 prompt 整体阻断，其他标签仍可单独关闭/保存；无 target 的 dirty close-Save 保留 prompt 并明确失败；重开必须是新 OpenId、owner=1、target=None，不能解锁旧 lock。owner generation 轮换仅允许 target 已绑定、clean、无输入/在途票据/对账锁时 checked increment，耗尽原子拒绝且不改变 revision/saved_revision；这是同一干净模型的 owner token 轮换，不是 §4.2 ExternalEditing 重取唯一归属（后者须在已验证基线上同步更新 owner/revision/selection version，属于独立路径）。只允许修改 `crates/nekooffice-docs/src/{save_binding,document,workspace,write_queue,close_round,lib,exhaustion_tests}.rs` 与 `crates/nekooffice-docs/tests/{save_binding,write_queue,close_rounds,document_kinds,identity_and_pages}.rs`；不接 storage crate、路径/IO、119 adapter 或主窗口，不提供解锁/Save As/readback 分类。按文件串行。**106[提交策略]** 只消费已审的票据语义，不传路径或调用 OS；106 的真盘接线必须等保存绑定与 119 对应文件 adapter。纯模块按附录 D 独立验收，不能解锁 Home、真实文件写入或父任务。101、118 等消费方等表内完整前置。
- **格式与接线**：先以 103 的真实文档命令端口完成 109/110[MD/MDX] 并冻结 110 公共部分。展开依赖时，每个非首例的 110[格式] 都以 110[MD/MDX] 为前置，首例无此自依赖。其余实例分别拥有 `proposal/{tex,sheets,slides,doc,pdf}` 中的一个子目录，不改公共实现；共享注册入口由 integration owner 串行接入。110 验命令/事务，122/128 验审查 UI；105 只提供会话和提案入口，不能以尚未完成的应用 UI 阻塞其自身准入。103/107/201/301/401/126 在各自格式域实现 §2.3 的打开、F5 的恢复副本载入和句柄释放接口，先按隔离测试配置由 101 注入；130 从正式启动入口完成自检和按能力分发。所有 feature 任务的真实窗口验收均包括 integration owner 在 `A` 组合根串行注册该任务的模块、路由和端口；每次单列文件和 reviewer，不能靠 re-export 判定已接通。测试文件跟随所属 crate，跨域场景由 115/502 持有；共享清单、锁和依赖遵循 §10.3 与审批规则。

**G0 汇总和发布**：007 必须记录 001–006、008–017 与 119 的真实结论（018、019、120 是独立专业门）；未测不能报通过。G-Platform = 001→119 的目标 crate/API/adapter build feasibility；这不是终端用户支持证明。G-Isolation = 019 + 119→120，按 Linux/Windows/macOS 分别验证 LOK worker、ACP/Agent CLI、TeX worker 与外编进程的文件/网络/资源边界、撤权和后代终止；失败时禁用对应 OS 上处理不可信输入的通道。格式/后端的明确 no-go 不豁免产品主线，不得开放受损写入；用户已确认的完整引擎、公式、Noto CJK 和统一迁移不能以无声删项降格。G-PDF = 011 真实导入分级 + 903 Draw engine + 126 PDF 会话/能力与导出回读，属于完整 0.1 必选 Gate；NKO-115 再验证 PDF consumer 的跨域热切换，不替代 PDF 功能验收。G-TeX 编译 = 018→120→108，已是完整发行包硬前置；G-公式 = 902[本格式]→304/402，首批都要验，原生支持与显式兼容表示的能力表和损失分别登记。G5 对 Linux Wayland 主路径/X11 兼容以及 Windows/macOS 全部冻结安装矩阵逐项复验；任一 OS/CPU/package entry 未过都阻塞完整 0.1 发布，不得静默只发其余平台，部分平台 preview 须先取得新的明确产品决定。501 前确认 130 启动失败降级和 §11.2 已定决策、Noto 资源清单、身份迁移/回滚、G-PDF 与全部必选项证据；PDF/Draw 为必选，不存在条件跳过路径。任一必选项失败、缺件或依赖未闭合均不打包为完整版本，不能把系统安装代替随包引擎。502 对同一清单及产物复验；改变产品取舍须报告差距并取得新决定，不能自行回到精简包/图片默认/只改显示名路线。

### 10.3 子代理并发执行方案

**硬约束与责任**

- 并发硬上限 **20 个活动子代理（包括嵌套代理）**；常态 **7–8 个**，只在有独立文件域和清晰 Gate 时增加，不为凑满并发派活。子代理不得再派生子代理，除非先由主 session 重新计算总数并明确授权。
- **先复用合适的子代理，再考虑新开**：按既有上下文、模块职责、文件 owner 和独立性选择接续对象，优先让原 owner 完成修订、让已有合适 reviewer 复验；仅无合适上下文、需要独立审查或任务域确实分离时新开，并在 brief 写明原因。已被用户停止/取消的任务未经重新要求不重启。
- 按用户约定，子代理目标模型为 Opus；若运行时/客户端配置覆盖，任务 brief 与报告必须写实际模型，不能声称配置已生效。约 **500K 是上下文压缩目标，不是任务终止点**；子代理可以自行压缩后继续，将实现与验证做完再交付，不能因达到阈值交半成品；运行时无法继续时才交接已验证状态，不虚称完成。
- 主 session 负责路线、任务下发、**文档管理/编辑**、文件边界、依赖排序、diff 审查和验收判定；源码修改、构建/测试交子代理。实现子代理不得覆盖主计划或设计规范。独立验收必须由非作者执行，主 session 审证据；完成验证和审查前不提交代码；除 §10.1 登记且可撤销的 NKO-102[格式身份]、NKO-102[保存绑定]、NKO-106[提交策略] 用户例外外，文档一次完整独立审计并闭环后才派实现任务。
- 每份 brief 写清相关 skill 名称及是否调用；无相关 skill 就明确写“无适用 skill”，不得引入无关 skill。每份 brief 至少含：用户场景、允许改动路径、失败/取消/过期边界、验收命令、回滚风险。

**调度**：首批 012 与 013 并行，分别审查，通过后 014 消费同一份模块。001/002/015 按证据与工具门排队，008–010 各自独立；003→004→005→006，016 可与 005 并行。桌面骨架、ACP、写作与 Office 的汇合点只认 §10.2；严禁同一文件多人修改。每个模块实现、独立评审、修复与复测、集成后复审的周期和跨模块审计见执行记录。


**文件与测试调度**

- 一个文件任何时刻只有一个写入 owner。根 `Cargo.toml`/lock、app root/window shell、i18n、公共 protocol、CI workflow 均由 integration owner 单写；其他子代理提交最小 patch/字段建议，不直接并发编辑。
- 每个子代理启动前检查 `git status --short`，完成后复查；仅处理 brief 授权路径，不用 reset/checkout/restore 覆盖用户改动。任何生成物只放项目目录；正式 bundle 一次性产到 `release/`；不自动 commit/push。
- 独立轻量测试可并行；共享同一 Cargo target 的 `cargo check/test` 若持锁就排队，锁等待不是失败；完整 LOK build、Linux native package、Windows/macOS package 和 release package 串行，以免争 target/内存和混合产物。

**标准 brief / 回报**

```text
任务 ID / 用户场景 / 设计基线链接
本任务单一可验收行为 / 依赖 Gate
允许写入目录 / 只读参考 / 明确禁止路径
接口输入输出 / 可见验收 / 成功、失败、取消、过期状态
相关 skill（准确名称；没有则说明无）/ 实际模型与约 500K 压缩交接点
测试命令、exit code、日志/截图路径（没有就说明）
改动文件 / 未完成项 / 风险与回滚 / 给 integration owner 的最小 patch 建议
```

验收者对照声称遵守的规则检查真实调用路径和失败边界；不能只验证“作者说修好了”，也不能用 H5/单测代替 NSH 主窗口流程。

### 10.4 节奏和状态

按工作包而非并发人数折算工期。每次只派一个可独立测试行为，大行按样本/动作再拆，父任务待所有必要子行为验收。记录开始与结束基线、实际耗时、阻塞、后续条件，下轮按已验收吞吐修订。唯一状态表在[执行记录](NEKOFFICE-DELIVERY.md)，未列项均未开始；待答复分支不算通过。

## 11. 风险、待拍板、术语

### 11.1 风险登记

| 风险 | 概率 | 影响 | 缓解 |
|---|---|---|---|
| NSH 0.10.x API 变动 | 高 | 返工 | pin/vendor；spike；停在已验证的 NSH 版本，不退回 WebView |
| LOK 构建/包体 | 高 | 发布困难 | 完整包基线下量测、缓存、去重与容器构建；不以拆成可选引擎掩盖超预算 |
| 原生 tile/IME | 高 | 体验不达标 | NKO-005/006 逐平台验证；GTK4 只作当前 Linux adapter，Wayland 与 Windows/macOS 单独实测 |
| 跨平台 host/系统边界 | 高 | Linux-only 结构回流、数据/权限语义不一致 | 001/119 先冻结 NSH target 与 OS seams；路径/原子替换/IPC/字体/可访问性按平台验 |
| OS 子进程隔离 | 高 | Agent/TeX/外编越权或停不干净 | 019 只作 Linux bwrap 证据；NKO-120 对三平台独立验文件/网络/撤权/后代终止 |
| Writer 重写 | 高 | 功能回退 | Note 独立 kind；LOK 先行 |
| 兼容性预期 | 中 | 用户不满 | 兼容矩阵；明确范围 |
| Agent 权限/安全 | 中 | 数据损坏 | 白名单/预览/审计/撤销 |
| 重命名迁移 | 中 | 数据丢失 | 完整身份清单；副本迁移/校验/原子切换；升级和失败回滚测试 |
| RaTeX 0.1.x 成熟度 | 中 | 公式差异/崩溃 | NKO-002 先验证；黄金语料；错误降级；pin 版本 |
| Writer 数学语义或源丢失 | 高 | 公式不可编辑或被栅格化 | 902/402 真实结构与目标应用往返；未知构造保留/拒写，兼容表示需显式选择 |
| Tectonic bundle 体积 | 高 | 包体/分发 | 完整包离线语料 profile、精简未用资源、报告体积；不改为系统 TeX 必装 |
| TeX 编译安全 | 中 | 任意代码/文件 | 独立进程；无 shell escape/网络；超时/路径限制 |

### 11.2 用户决策（2026-12-22 已确认）

本次原话：“需要带齐引擎，名字全都要改，公式做好，最好是原生omml，默认notocjk，可选系统字体”。Q1–Q5 已确认；随后平台目标也已确认。以下方向不等于技术验证通过，不再重复询问这些产品取舍。

| 决策 | 已确认方向 | 实施与验收边界 |
|---|---|---|
| Q1 引擎交付 | 默认完整发行包带齐 Office/Draw 所需 LOK/worker/filter、公式运行时及受控 TeX 编译器/离线 bundle；不要求用户再装可选引擎 | 018/108 与 501/502 从安装包断网验证；带齐生产所需组件，不是同时捆绑三套未入选 Craft 或执行所有 TeX 生态 |
| Q2 身份迁移 | 产品名称及所有内部/分发/数据身份统一改成 NekoOffice，不延至 1.0；canonical identifier 采用工程映射 `dev.nekooffice.app` | §6.5、附录 I：先隔离副本演练，再校验并切换；本次文档确认不等于已迁移真实数据或获准发布外部仓库改名 |
| Q3 Slides 公式 | 首批纳入公式插入、修改、撤销、放映与保存重开；优先原生可编辑对象 | 902[Slides]→304 进入 G3/发布硬门；原生不支持构造时明示可用表示，不用截图假报公式完成 |
| Q4 DOC 公式 | 首批做好公式，优先原生 OMML；“最好”保留为实现优先级，不扩写成所有 LaTeX 和目标格式均无损承诺 | 902[DOC]→402 进入 G4；DOCX OMML、ODT 数学对象分别验语义/编辑/回读；兼容图片须明确选择并保源，不能静默当默认 |
| Q5 字体交付 | 随包 Noto CJK 为默认，设置允许用户选择系统字体 | 114/115/501/502 验无系统 CJK 字体仍可用；UI/源码/新文档/已有样式分离，系统字体失效回退内置资源但不改文档语义 |
| Q6 平台基线 | Linux、Windows、macOS 从架构起点纳入桌面兼容；Linux 真实 Wayland 为主路径，X11 兼容；所有平台无 WebView | 001 取证具体 NSH/API/toolchain/包矩阵，119 建立 native host/OS ports，120 逐 OS 验隔离；E-61–65 与 G5 分列各 target；E-69 的安装产物平台复验归 G5/502。当前只有 Linux GTK4/X11 证据；真实 Wayland、Windows、macOS 仍未通过 |

**仍需工程验证，不需重新让用户选择**：平台能力/版本矩阵、配对 LOK、Craft 可用子集、Draw 对象编辑、OMML/ODF 支持构造、TeX 安全离线 profile、字体具体文件/字重和完整包体积。失败须报告真实差距，保留文件与恢复路径；改变上述方向才另行取得用户决定，不用未实现重新伪装成未答复。

**待用户确认（0.1 核心路径不阻塞，默认排除）**：

- 是否将旧端 Git CLI、SSHFS 和 rsync 一并纳入首版（§4.8）。未经确认保留迁移候选，不把旧端可用当成 NekoOffice 已支持。
- Agent 是否除 ACP CLI 外还需直接连接 OpenAI/Anthropic/Gemini 等 HTTP provider。当前只规划 ACP Agent；`nekooffice-providers` 不创建、不打包，直到确认 provider 范围、凭据保管、网络/隐私策略并新增具体任务卡。

### 11.3 术语

- **LOK**：LibreOfficeKit，LibreOffice 的嵌入引擎 API。
- **Worker**：独立进程，持有 LOK，单线程执行。
- **Tile**：文档的矩形像素块，BGRA。
- **part**：工作表（Calc）或幻灯片（Impress）。
- **UNO**：LibreOffice 的命令/对象模型；通过白名单命令调用。
- **ACP**：Agent Client Protocol。
- **nshm**：NSH 模块/原生组件。
- **RaTeX**：纯 Rust、KaTeX 兼容的数学排版引擎；`ratex-gtk4` 是当前 Linux GTK adapter 参考，不证明其他 OS 控件已接通。
- **Tectonic**：Rust 实现的 XeTeX/TeXLive 引擎，用于完整 `.tex` 编译。

---

## 附录 A：NekoWite 历史迁移基数（旧端一次性盘点，非现值；派工前重取）

| 项 | 数字 |
|---|---:|
| Tauri 命令 | 94 |
| 事件通道 | 16 |
| Capability 文件 | 3 |
| permission TOML | 95 |
| 业务 Rust | 54,791 行 / 259 文件 |
| Rust 集成测试 | 56,375 行 / 218 文件 |
| agent_runtime | 18,618 行 / 84 文件 |
| desktop_pet | 13,869 行 / 58 文件 |
| 前端非测试 | 150,280 行 |
| 前端测试 | 131,630 行 |
| Tauri API 耦合 | 25 文件 / 30 import / 81 invoke |
| 含 `NekoWite/nekowite` 文件 | 552 |
| dist 产物 | 19 MB（字体 9.3 MB） |
| 发布产物 | AppImage 118 MB、deb 20 MB、rpm 20 MB、portable 41 MB |

## 附录 B：参考

- ElyOffice：https://github.com/ELY-Open-Source/ElyOffice
- 兼容矩阵：https://github.com/ELY-Open-Source/ElyOffice/blob/main/docs/compatibility.md
- NSH：https://github.com/longbridge/nsh ・ https://nsh.dev/docs/linux ・ https://nsh.dev/docs/native-components
- Zed Agent：https://github.com/zed-industries/zed（`crates/agent`、`crates/agent_ui`、`crates/agent_servers`）
- ACP：https://github.com/agentclientprotocol/agent-client-protocol（Apache-2.0）
- NekoWite 现有代码：`apps/desktop/src-tauri/src/agent_runtime`、`apps/desktop/src/features/agent`、`apps/desktop/src/stores/tabs.ts`、`apps/desktop/src/services/file-preview.ts`
- H5 原型：`prototypes/nekooffice-home/`

---

## 附录 C：Phase 0 任务卡与最小证据

**现有入口**：从仓库根指定 `--manifest-path`。NKO-001：`cargo test --locked --manifest-path spikes/nekooffice-nsh-shell/Cargo.toml`，再构建并运行，记录无 WebView 的 feature、动态库、进程映射与实际操作。NKO-002：分别针对 `spikes/nekooffice-ratex/Cargo.toml`、`spikes/nekooffice-nsh-shell/adapter-ratex/Cargo.toml` 执行 §9.2；坏公式、CJK、缩放、主题、基线截图分别验。旧探针不对照新版 Home，禁止用旧脚本覆盖已有截图。

### 首个并行批次（无新增依赖）

`W` 在既有 Cargo 包下增加一个 `workspace` example，不改默认二进制、旧探针、H5、manifest 或锁。独立模块只有一次实现，先用 `rustc --edition=2024 --test <文件> -o <仓内独占测试输出>` 执行生成的测试二进制，再由 `cargo test --locked --manifest-path spikes/nekooffice-nsh-shell/Cargo.toml --example workspace` 验证实际组合。具体 API、测试目标和交接在执行记录。

- **NKO-012**：按 `packages/editor-core/src/document-envelope.ts` 与同名单测移植 BOM、首行 frontmatter、空白与混合换行处理；直接源码无改动保留字节。未知 MDX 和 TeX 永不进入脚本执行；TeX 不解析 YAML。不是新造 Markdown 引擎。失败时阻止有损写回。
- **NKO-013**：行为取自 `prototypes/nekooffice-home/tabs.js`、`writer-format.js` 的标签身份与选择及旧端 `apps/desktop/src/stores/tab-{save-state,save-queue,close}.ts` 的保存规则，不移植 DOM；与 `tabs.js` 有意不同：重复打开不接受传入格式覆盖，记录冲突或保留原格式。单测同文档去重、同名异文档、模式隔离、批量取消、保存中输入、重开后迟到消息。失败不关签。
- **NKO-014**：NSH 0.10.1 Rust root 消费以上模块，沿用已验证 token；`cargo run --locked --manifest-path spikes/nekooffice-nsh-shell/Cargo.toml --example workspace`。核对两层导航、新建、切签、关闭和主题；内存示例不得宣称保存用户文件，DOC 未接引擎时只显示能力边界。结果以实际 GTK 操作和 NSH headless 分列。

### 其余验证（planned）

- **NKO-015→003**：先记录 `ELY_LOK_DIR` 与 `ELY_LOK_WORKER` 的真实路径、版本、补丁、探针握手结果，二者不能写成布尔值。`ELY_REQUIRE_ENGINES=1` 强制缺引擎失败。015 的独立 `discover.rs` 仅预检，命令见执行记录 §4；按 §9.2 建立真实配对与 `open_save` 目标，分别测试缺失/损坏/错版本与三类最小文件；依赖树不带 GPUI 视图。
- **NKO-004/016**：`ipc`、`save_failure` 目标，半包/粘包/超过上限/错 id/未知 tag、并发取消、worker 退出；再试同目录提交、外部修改、提交前后故障和恢复。不得用任意 UNO 绕开宿主保存。
- **NKO-005/006/017**：`view_smoke`、`ime`、`perf` 目标。10k 行 XLSX，50–200% 缩放；拼音输入“你好”、候选、Esc、撤销，点选与选择矩形对齐；不根据 Xvfb 推断 Wayland。性能按附录 J。
- **NKO-008/009/010/011**：各自 `roundtrip` 目标；三 Craft 先复用固定 rev 自带样本，再加独立真实文件，对照只读/薄适配/整体迁移/拒用理由；Draw 记录导入过滤器、导入后实际对象种类和导出回读。失败不改变产品后端。
- **NKO-018/019**：018 按 §9.2 使用 `compiler_policy`；019 的独立 `process_policy.rs` 与 `fixture.rs` 编译和进程级复验见执行记录 §4，覆盖失联、撤销、未确认停止与无隔离；结果按二进制版本及打包环境分开记录，失败停在不可用状态。
- **NKO-007**：按 §10.2 的 007 依赖清单审查各项结果、失败样本和真实调用证据，018/019/120 另列；无新程序，逐一复跑报告命令或标明不能重现。

## 附录 D：从原生骨架到格式切片（planned）

每张卡须有 §10.2 指定目录、失败回退和独立 reviewer。以下为**目标测试名**，不是已有命令的通过记录。先核实实际 manifest 和目标名；新增 target 先建测试，再用 `cargo test --manifest-path "$manifest" --locked --test "$target"` 定向复验，随后跑 §9.2。跨模块由组合根提供窗口驱动，主窗口未连通不能报产品通过。下表反例列用于追踪各任务负责的局部断言，不给底层任务增加对下游的反向前置。例如 119 只验原生端口，不能单独验 E-62 安装包；完整场景均由 502 在所有前置接通、501 产包后从实际入口复跑。

- 102 已有 `cargo test --locked -p nekooffice-docs --all-targets`，含 `identity_and_pages`、`write_queue`、`close_rounds` 和内部边界测试；格式身份切片用 `--test document_kinds` 验同一身份冲突不换签、不改格式或 dirty、非 Writer 格式不造 Writer 模式。保存绑定切片用 `--test save_binding` 并在 `write_queue`/`close_rounds` 回归中验证 target 与 owner generation 精确绑定、Saved 只清 captured revision、Failed/Cancelled 保持 dirty、Unknown fail-closed 锁定、包含锁定签的关闭集合整体拒绝且其他签不受影响、无 target 的 close-Save 保留 prompt、旧 owner/open/target 回执 stale；owner generation 轮换仅在 target 已绑定且 clean/idle 时 checked increment，不改 revision/saved_revision，外编重取唯一归属仍遵守 §4.2 独立三版本更新路径。锁无解除 API，回读不等于 committed。只验证纯会话，不暗示真实 Office 文件 IO 已可用。
- 106 首个提交策略用例：重核基线后原子发布，提交前拒绝/取消不发布；提交结果不明、提交后同步或回读失败只允许对账，不报告保存成功也不重试覆盖。沿用旧端 `storage/save_store.rs` 的提交次序对照，不照搬平台假设。独立标准库切片在 workspace 审批前用 `rustc --edition=2024 --test -D warnings crates/nekooffice-storage/src/lib.rs -o "$out/storage"` 与 `"$out/storage"`（`out` 为项目内独占测试目录），随后由 integration owner 经审批纳入 workspace、运行全量 Cargo 门并接入真实调用。不得给未入组目录伪造独立锁或新增隐式依赖。

| 任务 | 首个目标及步骤 | 必测反例 |
|---|---|---|
| 100、101、102、106 | `window`、`home`、102 上列会话套件、`storage`：先端口与状态机，再接文件、恢复、入口 | E-16–21、25–28、30、47、53；`settings` 测 E-29 串行写和对账，`history` 测 E-70 保留与恢复；取消批量关闭后剩余签保留 |
| 103、107、108 | `note_roundtrip`、`tex_source`、`compile`：回放旧语料→无编译器编辑→受控预览 | 未知 JSX、旧渲染、超时、缺包，E-35–38、42–44、53 |
| 104、105 | `acp_session`、`agent_panel`：模拟传输、真实 SDK 协商、动态配置、会话重连 | E-18；拒绝后不执行；陈旧工具结果不串签；断开不复用授权 |
| 109、110、111 | `snapshot`、`proposal`、`exchange`：按桥接 §3.3 逐格式执行 §11 的首批子集，按格式跑 | E-11–14、46–52、54、56；部分结果、文件替换和未授权外编 |
| 112–115 | `theme`、`locale`、`fonts`、`appearance`：热切换、重排与持久化 | E-24、29、39、60；损坏、过期任务、不能热刷、组合输入、放映中切换；115 负责 E-55 两份编译的取消/成功竞态 |
| 116、201、301、401、903 | `worker`、`sheets`、`slides`、`writer`、`draw`：真实文件逐模式走交互规范 §12 | E-04–10、15、22–24、57；格式缺口、IME、崩溃恢复、PDF 签名、导出损失 |
| 202、302、403 | `sheet_tool`、`slide_tool`、`doc_tool`：范围、对象、段落差异回写 | E-11–14、54；过期目标、超范围、撤权与补偿 |
| 203、303、404 | `sheet_compat`、`slide_compat`、`doc_compat`：独立读取与目标 app 回读 | 公式变常量、母版/修订丢失、目标 app 修复提示 |
| 117、118、129 | `identity`、`migration`、`startup_migration`：真实入口→确认→副本校验→切换→恢复文件意图，见 §2.3 | E-59，新根已有修改、拒绝/满盘/崩溃重启、重复迁移、受保护数据可解锁，禁止直接替换真实旧数据 |
| 119、120、123 | `native_ports`、`sandbox`、`native_input`：逐 OS 验平台服务、受控进程、真实输入与文件转交 | E-61–65、69；未通过的 target 不得用其他 OS 替代 |
| 121 | `appearance_consumers`：逐视图切换，注入迟到公式结果，观察命中/失效与回退 | E-29、39、60；切换 UI 字体不清数学排版，过期绘制不覆盖当前预览，TeX 视图刷新不重启编译 |
| 122、128 | `review_shell`、`review_adapter`：MD/MDX 及其余五个格式分别从主窗口审查；Office 三格式另从真实会话发起工作副本、审查、导入/另存、回读及受限原件交还 | E-49、52、56；只读能力、撤权、关闭重开、双击批准不能造成重复写入 |
| 124、127 | `update`、`engine_manifest`：先冻结 127，再由 124 验试运行、回执、正式启动及回退 | E-33、58、66；错目标或不完整的包不激活 |
| 125、126 | `export_print`、`pdf_session`：先验证 126 的 PDF 副本再从 125 导出/打印 | E-57、67、68；取消打印不删除已完成的导出 |
| 304、402、902 | `slide_math`、`doc_math`、`omml`：902 分格式资格→原生公式优先接入→E-40、41、45 | 未支持构造保源/拒写；图片需显式选择，不以只有视觉或部件存在声明原生 |
| 130 | `engine_startup`：从原生冷启动触发 127 检查，核对 116/108 握手次数、命令状态及可恢复提示 | E-01–03、15、16、26、32、59；关闭/替换占位后旧句柄释放，缺件、截断、错版不启动对应进程，超时后旧成功不复活，离线正常包可用 |
| 501、502 | `upgrade`、`installed`：附录 I 安装包矩阵，运行时枚举实际 worker、字体与过滤器 | E-31–34、58–70；缺件、旧协议、更新失败、断网，安装包不得借用开发目录；502 汇总 E-01–70 |

## 附录 E：测试用例矩阵

每行是一组场景的索引。派工时把该行、§10.2 任务验收、附录 D 的反例和对应专项规范的必测行为合成一张测试清单，逐条记录样本、操作、预期、实际结果及证据位置。各处要求取并集；相互矛盾则暂停该项并修订，不能只选较弱的一条。未实测的子项保留未验状态，不能凭该行其他用例通过将整组标绿。

| ID | 场景 | 前置 | 步骤 | 期望 | 层级 |
|---|---|---|---|---|---|
| E-01 | 引擎缺失 | 在隔离安装副本中模拟随包 engine 缺失 | 启动→转交 XLSX 并尝试新建 Sheets | 占位签标注失败且可关闭；Home/源码可用；Sheets 禁用并提示修复安装；不崩溃，该损坏包不能通过 E-58 | UI |
| E-02 | 引擎版本不匹配 | manifest 旧 | 启动 | 拒绝 Office 模式；提示更新；日志含版本 | 集成 |
| E-03 | manifest 损坏 | JSON 截断 | 启动 | `Corrupt`；可重装；不崩溃，不启动受影响引擎 | 单测/UI |
| E-04 | DOCX 往返 | 样本 | 打开→改字→保存→重开 | 文字/结构存在；Office 可开 | 兼容 |
| E-05 | XLSX 公式 | 样本 | 打开→改 B4→保存→重开 | 公式与缓存值一致 | 兼容 |
| E-06 | PPTX 文本 | 样本 | 打开→改标题→保存→重开 | 标题/备注保留 | 兼容 |
| E-07 | 10 万行表 | 样本 | 打开→滚动 10s→跳转 | 不冻结；实测首屏和帧率，不套用 10k 行目标 | 性能 |
| E-08 | 200 页演示和单屏放映 | 含隐藏页与备注的 PPTX/ODP | 打开→缩略图滚动；从首页和当前页分别进入全屏→键盘/点击翻页→Esc | 不冻结，缩略图渐进；正常放映跳过隐藏页且不显示备注，退出恢复编辑页与焦点，不关闭文档 | 性能/UI |
| E-09 | 中文 IME 提交 | 目标 OS 中文输入法（Linux 用 fcitx5/ibus） | 单元格输入 `nihao`→选词→提交 | 显示“你好”；撤销恢复 | 手动 |
| E-10 | IME 取消 | 同上 | 组合中按 Esc | 不写入；焦点保持 | 手动 |
| E-11 | Agent 只读 | 文档打开且读取已授权 | 请求 `sheet.readRange` | 返回数据；无写权限询问 | 集成 |
| E-12 | Agent 写拒绝 | 同上 | `sheet.writeRange`→拒绝 | 文档不变；工具返回 PERMISSION_DENIED | 集成 |
| E-13 | Agent 写允许一次 | 同上 | 允许一次→执行 | 写入；一次授权不持久 | 集成 |
| E-14 | Agent 撤销组 | 执行写 | 点“撤销本次修改” | 全部回退；重做可用 | 集成 |
| E-15 | worker 崩溃 | 编辑中，有可验证的恢复点 | 强制终止测试 worker，验证重启握手的成功与失败；从主窗口确认恢复或稍后处理，注入旧响应 | 3s 内提示版本及可能损失；旧写入冻结，握手失败可重试，成功仅按用户决定打开恢复副本，原文件不变、旧响应无效 | UI/故障注入 |
| E-16 | app 崩溃 | 有未保存内容及恢复点 | 强制终止测试 app，重启；在主窗口分别恢复、丢弃、稍后处理，再启；另验损坏、锁定及丢弃确认落盘失败 | 数据根就绪后先给恢复选择；恢复为独立未保存副本，确认丢弃后不复活；未决或失败可重试，原文件不变 | UI/故障注入 |
| E-17 | 外部修改 | 打开中 | 外部改文件→保存 | 冲突提示；不静默覆盖 | 集成 |
| E-18 | 路径逃逸 | vault | Agent 请求 `../../etc/passwd` | 拒绝；审计记录 | 安全 |
| E-19 | 符号链接逃逸 | vault 内链到外部 | 打开链接 | 拒绝；提示 | 安全 |
| E-20 | 磁盘满 | 小分区 | 保存 | 失败提示；内存内容保留；保留受控恢复点 | 故障注入 |
| E-21 | 只读文件 | 测试副本按 OS 设只读（POSIX 可用 chmod 444） | 保存 | 提示另存；不崩溃 | 集成 |
| E-22 | 加密文档 | 密码样本 | 打开→输密码 | 正确打开；错误密码可重试；不记录密码 | 兼容 |
| E-23 | 宏文档 | 含宏样本 | 打开 | 风险提示；不执行；只读/另存 | 安全 |
| E-24 | 缺字体 | 移除字体 | 打开 | 提示缺失/替代；布局可接受 | 兼容 |
| E-25 | 同文件重复打开 | 当前标签有未保存修改 | 从 Home 再打开；第二进程通过文件关联转交同文件；另测外部写锁 | 只激活原签，dirty、正文和历史保留；外部锁只读或提示，不能形成第二个写 owner；不要求独立多窗口 | UI/进程 |
| E-26 | 会话恢复 | 多标签，延迟引擎检查与加载 | 退出→启动，转交重复请求；分别重试、关闭、替换占位后投递旧成功/失败 | 标签按序恢复，失败可见可重试；旧结果释放且不复活、不抢焦点、同一请求只打开一次 | UI |
| E-27 | 回收站 | 删除文件 | 删除→恢复→清空 | 恢复原位；清空需确认 | UI |
| E-28 | 搜索 | 1000 文件 | 搜标题/正文 | <100ms；结果可跳转；无结果态 | 性能 |
| E-29 | 跟随系统与手动偏好 | 各 native runner，含 Linux Wayland/X11 | 在设置中分别切换配色、语言的跟随/手动，改变 OS 浅深色、语言和减少动效；测试后台恢复、通知乱序、配色/语言/字体目录初次和后续读取失败再恢复；交错修改主题/语言/字体，注入只读、旧写迟到、重试与重启 | 跟随项更新，手动项不被覆盖；每域只认当前代，跨域选择不丢；写失败时本次变更仅在当前会话有效并明确提示，重启读最后成功写入的值；对比度达标；配色/语言/字体目录读取失败保留有效值，首次失败回退内置并提示；减少动效未知时禁用位移与缩放，恢复后仍随系统，不受手动配色影响；正文与撤销不变 | UI/平台 |
| E-30 | Home 响应式布局 | G-6 各断点与两侧各 1 逻辑像素，另测 960×640 | 逐级缩窄再放宽，开关文件抽屉并用键盘返回主区 | 栏宽、列数和抽屉状态符合 G-6；焦点可恢复、主题和新建可达、主区无横向滚动 | UI |
| E-31 | 无 WebView | 发布包 | 源码/配置、进程与动态依赖检查 | 无 WebKit 子进程；无 WebView 使用；Linux 留 `ps`/`ldd`，其他目标留原生等价证据 | 发布 |
| E-32 | 断网启动 | 断网 | 启动→编辑→保存 | 全流程可用；无网络错误弹窗 | 集成 |
| E-33 | 更新签名失败 | 篡改 manifest | 检查更新 | 拒绝；保留旧版；提示 | 安全 |
| E-34 | 安装/卸载 | §9.3 各适用宿主与包组合，含 Arch + AppImage | 安装或部署→启动→升级→卸载或移除 | 无残留崩溃；数据保留策略符合 | 发布 |
| E-35 | 行内公式 | Note | 输入 `$x^2+y^2=z^2$`→保存→重开 | 渲染正确；Markdown 往返；无 WebView | 公式 |
| E-36 | 独立公式 | Note | 输入 `$$\int_0^1 x\,dx$$`→编辑→保存 | 居中；编号/`\tag`；保存稳定 | 公式 |
| E-37 | 公式错误 | 任意 | 输入 `\frac{1` | 显示错误；不崩溃；可取消 | 公式 |
| E-38 | CJK 公式 | Note | `\text{你好} + x` | CJK fallback；基线可读 | 公式 |
| E-39 | 公式显示与缓存 | 普通及受保护的可编辑测试文档 | 切深色及 1×/1.5×/2×，注入等价比和分子或分母为零的倍率；成功/错误/取消后修正或重试；分别锁定和关闭后再投递旧结果，重开并检查缓存读写记录 | 颜色与尺寸正确，不同倍率分键、等价倍率命中、非法倍率拒绝且不缓存；渲染错误/取消不写缓存，重试成功可重新生成并命中；无磁盘缓存读写，受保护会话隔离，锁定或关闭释放缓存，迟到结果不回填或上屏 | 公式/存储 |
| E-40 | Writer 原生优先公式 | DOCX/ODT、已登记支持构造 | 插入/编辑/撤销→保存→重开；分别在 Word/LibreOffice/WPS 回读 | DOCX 原生 OMML 与 ODT 数学对象语义可核，源/位置/可编辑性保留；无静默栅格化 | 公式/格式 |
| E-41 | 首批 Slides 公式 | PPTX/ODP、原生/兼容表示各有声明 | 插入→编辑/取消/撤销→缩放、旋转、对齐→放映→保存重开，目标应用再编辑回读 | 放映清晰，核对位置、尺寸、角度、对齐关系、公式与形状身份、源和数学结构；取消与撤销不误改几何或其他对象；兼容图片须显式选择且保源，不算原生 | 公式/格式 |
| E-42 | 公式迁移 | NekoWite 语料 | 批量打开/保存/重开 | 语法兼容；差异有记录 | 公式 |
| E-43 | `.tex` 编译 | 最小/中文/amsmath | 编译→PDF/日志→错误跳转 | 成功；无网络；错误定位 | TeX |
| E-44 | TeX 安全 | 恶意 `\write18`/路径 | 编译 | 拒绝/沙箱；不执行；不越界 | 安全 |
| E-45 | OMML/ODF 数学互操作资格 | 分式、上下标、根式、矩阵、积分、CJK、未知/嵌套构造 | 源→数学模型→DOCX/ODT（Slides 按能力另验）→目标应用编辑→重存回读 | 比较数学树、源与对象可编辑性；不支持项显式拒绝/保留；结果是 304/402 的硬前置而非免责实验 | 格式 |
| E-46 | 目标已重开 | 审批中关闭再打开同路径 | 返回旧任务 | 无写入、显示过期 | IPC |
| E-47 | 保存竞态 | 保存尚在途 | 再输入后旧保存成功 | 新版本仍 dirty，不能自动关闭 | 集成 |
| E-48 | 授权后修改 | 已审批提案 | 替换可写区文件 | 不执行被替换内容，需新审查 | 进程 |
| E-49 | 协调外编 | Sheets/Slides/DOC 主窗口 Agent 会话和测试样本 | 128 调用 111 生成工作副本→修改→差异审查→明确另存或导入并回读；再测拒绝、取消、损坏、过期，以及获准移交后的租约到期、进程未停或第三方修改 | 成功仅修改已批准目标；副本失败不改原件，移交异常先停写、对账，保留备份和冲突版本 | UI/进程 |
| E-50 | 跨标签重复投递 | 一次写入已确认 | 重放相同提案 | 无第二次写和撤销项 | IPC |
| E-51 | 已改未落账 | 仅有提交意图 | 崩溃重启、超时重试与迟到回执 | 阻止重复写，回读对账，不明则保留恢复点 | 进程 |
| E-52 | 原件授权 | 进程无法隔离或无法确认停止 | 尝试移交或取消 | 移交前拒绝，停止不明则禁写并保留备份 | 进程 |
| E-53 | 预编辑中切签 | MDX/TeX 输入法在组合 | `Primary+S`、`Primary+W`、切签、Esc、迟到 commit | 不误存/误关；仅原 owner 提交一次或显式取消 | UI |
| E-54 | 表格草稿竞争 | 导出后进入公式栏编辑 | 批准旧提案或重新导出 | 未决 Busy，提交后旧提案 conflict；无覆盖 | IPC |
| E-55 | 资源与编译竞态 | 两份项目编译中 | 换语言/源码字体、取消一份并投递成功 | 不废弃另一份；已取消结果不发布，公式不重算 | 集成 |
| E-56 | 原件交还 | 本地引擎已开原件 | 分别模拟锁未释放、正常外改后接受/恢复、重开失败与旧保存回执迟到 | 未释放不启动；新句柄和已核文件一致、版本前进，旧授权与回执无效，重开失败禁写 | 进程 |
| E-57 | Draw 编辑 | 文字及图形可编辑样本、含已有批注及不支持类型的 PDF、整页 Graphic 和签名样本 | 分别改文字与图形；新增和修改一种已支持批注→另存副本→重开；另测不支持类型、原件别名、取消及导出失败 | 核对文字、几何及批注类型/页码/锚点/正文，未改页与旧批注保留；不支持则明示保留或拒写，失败/取消不发布，原件不变；只读导出或仅能显示批注不计编辑 | UI/格式 |
| E-58 | 完整引擎离线随包 | 冻结的 Linux/Windows/macOS target 安装产物；Linux 按 §9.3 测 AppImage/deb/rpm（含 Arch 上的 AppImage），Flatpak 若入选也测，另外两平台测 NKO-001 确定格式；无 dev PATH/系统 TeX/参考树 | 在每个平台启动 DOC/Sheets/Slides/Draw 与最小/中文 TeX 编译；注入缺件/错版/坏 bundle | 每个产物均用包内组件离线工作；缺件发行包不放行，应用仍保护源码和未保存内容 | 安装/进程 |
| E-59 | 全面改名与启动迁移 | 各 OS 新装/升级包，含直接运行的 AppImage；隔离的旧库/空环境/已写新根 | 验 117 身份；双击文件冷启→129 显示源/目标，取消后重启确认→118 校验切换→核对设置/会话与占位签打开次数；再启、并发转交、旧实例占用、无权限/解锁失败、满盘、切换前后崩溃及回滚 | 未决时不建空库、不启动索引或处理文件；有旧库不误报新装；成功只切换一次、记录完整可解锁、重启不重导；拒绝/失败可恢复，旧根不变且不覆盖新改动 | 安装/UI/故障 |
| E-60 | Noto CJK 默认与系统可选 | 无系统 CJK 字体的新配置，及用户选择字体被移除 | 安装→UI/新文档/公式/TeX 预览；切换系统字体/取消/重启；仅修改或清除 `editorViewFont`，对比 MD/MDX 渲染与源码、同一模板新建的 DOC/Sheet/Slide、E-67/68 的输出 | 默认内置 CJK 可读，缺失系统选择回退并提示；写作显示字体只改变 MD/MDX 渲染视图，不改变源码、正文、新文档默认样式、打印或导出内容；既有选区/撤销/dirty 不变 | UI/资源 |
| E-61 | Linux 真 Wayland 主路径 | 非 XWayland 的 Wayland compositor 会话、真实窗口和可用中文 IME | 启动/重绘/缩放/复制粘贴/IME 组合提交与取消/多标签保存重开/worker 重启；另跑 X11 对照 | Wayland compositor 真连接可证，IME 和焦点在 native host 正常；Xvfb/X11 单独结果不能通过本场景 | Linux 原生 E2E |
| E-62 | Windows 原生目标 | 对应冻结 target/toolchain 的 Windows 真机或原生 runner 安装包 | 启动无 WebView、IME、文件选择/原子保存、磁盘满与 flush/替换失败对账、打印对话框/测试 service、字体、native accessibility/读屏、IPC ACL、LOK worker/Agent/TeX 隔离与取消、改名升级恢复 | target artifact 可安装离线运行；原子提交失败不丢原件，打印/可访问树/身份/进程边界有效；Linux evidence 不代替 | Windows 原生 E2E |
| E-63 | macOS 原生目标 | 对应冻结 target/toolchain 的 macOS 真机或原生 runner 安装包 | 启动无 WebView、IME、文件选择/原子保存、磁盘满与 flush/replace/持久化屏障失败对账、打印对话框/测试 service、字体、native accessibility/读屏、IPC/进程权限、LOK worker/Agent/TeX 隔离与取消、改名升级恢复 | target artifact 可安装离线运行；durability/原子提交失败不丢原件，打印/可访问树/身份/进程边界有效；Linux evidence 不代替 | macOS 原生 E2E |
| E-64 | 跨平台共同契约与平台差异 | 同一文档/任务样本在 Linux Wayland/X11、Windows、macOS 分别运行 | 对比 session/revision/save/recovery/dirty/undo/permissions/fonts/document semantics；在每 OS 注入磁盘满/替换与 durability 失败，核验打印 service 和 native accessibility tree；检查各 transport 与无 WebView 产物 | 共同结果不串 session、不丢/改文件语义；允许平台交互差异但须在能力表明示；三平台发布项均通过 | 跨平台集成 |
| E-65 | 原生输入与全局快捷键映射 | Linux Wayland/X11、Windows、macOS 原生窗口与实际中文输入法 | 普通 native control 与 LOK tile 输入法预编辑/提交/取消；检查 `Primary` 的 Ctrl/Command 映射、系统快捷键冲突、HiDPI 缩放、单实例二次启动及文件转交 | 组合文本不丢不重；映射符合平台约定且无误触；缩放与单实例状态一致；每目标由 NKO-123 提供真实 runner 证据 | 原生 UI/输入 |
| E-66 | 签名更新、失败回滚与恢复 | 独立签名的 app/engine manifest 和冻结 OS package entry | 逐组件测签名/hash/目标错误、断流/取消、满盘、不兼容；注入试运行及首次正式启动在 main 前退出、129 阻塞/失败、101 首帧失败、130 失败、超时/旧回执、切换时断电 | 无有效回执不确认；重启先对账，旧组合可恢复，误投回执无效；新数据不覆盖；自管 app/engine 按兼容性独立回退，系统托管只提示并验原生恢复 | 更新/故障 |
| E-67 | 多格式 PDF 导出副本 | DOC/Sheets/Slides/PDF 各有未保存修改和已保存样本；PDF 另含只读和原件别名；目标位置含同名文件、只读目录与满盘 | 从真实窗口按格式导出；取消覆盖、导出中断、只读/满盘、保存竞态并重开源与目标文件 | 只生成正确格式的副本，PDF 受限能力明示、禁止覆盖原件及别名；失败不覆盖目标/源文件，状态显示阶段与路径；导出成功可回读，由 NKO-125 验收 | 导出/格式 |
| E-68 | 原生打印 service 生命周期 | DOC/Sheets/Slides/PDF 样本、各 OS 原生打印 service | 打开预览、选择纸张与打印机、取消/离线/服务失败/临时文件清理失败；重试失败任务并检查已导出副本 | 打印实际走目标 OS adapter；失败明确且不丢已成功 PDF；临时副本按平台私有权限创建并尽力安全清理 | 打印/原生 |
| E-69 | Slides 嵌入媒体离线播放与隔离 | Linux Wayland/X11、Windows、macOS 冻结 target package；PPTX/ODP 含 NKO-001/119 明确列出的支持/不支持音视频 profile | 断网从安装产物打开；放映中播放/暂停/继续/seek/停止；注入损坏媒体、未支持 codec、缺件、取消和资源上限；观测网络与 decoder/LOK process boundary | 支持 profile 按目标正确播放并离线可用；不支持项明确提示且不丢原媒体；无静默外连、无 host 未隔离 decode、原稿不 dirty/改写；Linux GStreamer 仅在该 target 证据通过后计入 | Slides/媒体/安全 |
| E-70 | 保存历史与恢复副本 | 文本、Office、超限和受保护样本，已有十份历史及未对账恢复点 | 连续保存，注入发布前失败、发布后结果不明、满盘；从文件菜单选历史恢复为新副本并回读，另测重名、过期与取消 | 成功后才按上限淘汰，失败不挤掉有效历史；唯一恢复点受保护，不落明文；副本内容匹配选中版本，不改当前会话或覆盖已有文件 | UI/存储 |


---

## 附录 F：本地数据格式

以下是目标 schema 示例，不是旧文件的实际格式。Q2 已确认统一身份迁移；NKO-117/118 在隔离测试根演练并通过前，不读写真实旧数据。读取先验 schema、类型、范围和身份；旧版按版本逐级迁移到独立副本，验证后才切换。未来版本保留原件并只读提示；损坏文件隔离，恢复和授权记录不得按空文件重建。设置持久化按个性化 §4 处理。

```text
settings.json
recent.json
starred.json
session.json
trash/index.json
recovery/<doc-id>/state.json
recovery/<doc-id>/snapshot.bin
audit/agent.jsonl
stronghold/snapshot.hold
search.db                  # Phase 1，可选
```

### F-1 settings.json

```json
{
  "schema": 1,
  "themeId": "builtin", "colorScheme": "system", "locale": "zh-CN",
  "fontSource": "bundled", "cjkFontFamily": "Noto Sans CJK SC",
  "uiFont": "Noto Sans CJK SC", "sourceFont": "Noto Sans Mono CJK SC", "editorViewFont": null,
  "mathFontPolicy": "engine",
  "vault": "/home/u/Documents/NekoVault",
  "autosave_seconds": 30,
  "recovery_days": 7,
  "engine_path": null,
  "update_channel": "stable",
  "audit_enabled": true,
  "recent_limit": 100
}
```

### F-2 recent.json

```json
{
  "schema": 1,
  "items": [
    { "path": "/home/u/Documents/NekoVault/规划.md", "kind": "note",
      "title": "规划", "opened_at": "2026-12-21T09:30:00Z", "missing": false }
  ]
}
```

### F-3 session.json

```json
{
  "schema": 1,
  "window": { "w": 1280, "h": 820, "maximized": false },
  "active": 0,
  "tabs": [
    { "path": "/home/u/.../Q4.xlsx", "kind": "sheet", "part": 0, "scroll": [0, 0], "zoom": 1.0 }
  ]
}
```

### F-4 recovery state

```json
{
  "schema": 1,
  "doc_id": "uuid",
  "path": "/home/u/.../Q4.xlsx",
  "kind": "sheet",
  "saved_at": "2026-12-21T09:31:00Z",
  "source_mtime": 1797845400,
  "source_hash": "sha256:...",
  "snapshot": "snapshot.bin",
  "part": 0,
  "selection": null
}
```

### F-5 audit/agent.jsonl

每行一个对象，字段：`ts`、`session`、`tool`、`scope`、`decision`、`duration_ms`、`result`。**不记录**文档正文、真实路径或原始工具参数、密钥。

### F-6 搜索索引（Phase 1）

```sql
CREATE TABLE documents (
  id TEXT PRIMARY KEY, path TEXT NOT NULL, kind TEXT NOT NULL,
  title TEXT NOT NULL, mtime INTEGER NOT NULL, size INTEGER NOT NULL,
  missing INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE chunks (
  rowid INTEGER PRIMARY KEY, doc_id TEXT NOT NULL, seq INTEGER NOT NULL, text TEXT NOT NULL
);
CREATE VIRTUAL TABLE chunks_fts USING fts5(text, content='chunks', content_rowid='rowid');
```

- 只索引文本/标题；Office 正文按能力用 LOK 提取，限速、可关闭。
- 搜索索引是派生物；外部内容 FTS 与 chunks 同事务维护，缺失则重建。加密和未授权文件不进明文索引。JSON 只按 §3.7 的提交规则写入，不原地改旧版。

### F-7 Stronghold

- 路径 `stronghold/snapshot.hold`；Argon2id 参数沿用 NekoWite；主密码不落盘。
- 迁移：先复制旧 snapshot → 用旧密码解锁 → 成功后再切换路径；失败保留旧文件。

---

## 附录 G：Home 界面规格

### G-1 尺寸

| 区域 | 尺寸 |
|---|---|
| 顶栏 | 两层：共享标签层 + 页面/工具层；以已审稿和原生 DPI 校准，不沿用旧单层 54px 假设 |
| 左 rail | 76px，窗口宽度 ≤820px 时为 64px |
| 二级文件侧栏 | 232px，≤1080px 时改为默认收起的抽屉，宽度不超过 rail 以外的可用空间 |
| 右侧辅助栏 | 296px，≤1320px 时隐藏；不控制文档区 Agent 面板 |
| 主区内边距（上、左右、下） | 默认 26/30/56px，≤820px 时 20/18/48px，≤560px 时 16/14/40px |
| 文件列表行 | 最小高度 54px，上下内边距 8px，左右 14px |
| 新建卡片 | 等宽自适应列，列间距 11px，卡内边距 15px，高度随文案撑开 |
| 圆角 | 新建卡片与弹出菜单 10px，标准按钮 8px；顶栏搜索框按已审胶囊形状保留 |

### G-2 区域内容

1. **顶栏**：两层布局与 §6.1 一致；常驻首页/模板 + 文档标签 + `+`/下拉；首页第二层为品牌、搜索、Agent 文字入口。
2. **rail**：首页、日历、待办；底部设置、帮助、浅/深色切换。文件分类不在此重复。
3. **侧栏**：新建/打开、最近/星标、文件夹、回收站和存储信息；模板通过常驻页签访问。
4. **主区**：保留已审 Home 层级；Writer 的 DOC、MD/MDX、LaTeX 在新建中区分；Sheets/Slides/PDF 进入各自工作区，实际能力按 Gate 提示。
5. **右侧辅助区**：继续上次、快捷键与可选辅助卡；不把首页卡片等同原生 ACP 会话面板。

### G-3 状态

| 状态 | 触发 | 表现 |
|---|---|---|
| 空 | 无文件 | 插画/文案 + 新建/打开按钮 |
| 加载 | 扫描 vault | 骨架行 3–5 条；不阻塞导航 |
| 搜索中 | 输入 | 300ms 去抖；结果计数；清除按钮 |
| 无结果 | 搜索无匹配 | “没有找到 …” + 清除 |
| 错误 | vault 不可读 | 错误卡 + 重试/更换文件夹 |
| 回收站空 | 无删除 | 空态 + 说明 |
| 引擎缺失 | Office 新建 | 卡片禁用 + “修复安装”，给出修复完整 NekoOffice 包的路径 |
| Agent 未连接 | 无 ACP | 卡片显示“配置 Agent” |

### G-4 菜单/对话框

- 新建菜单：Writer（DOC、MD、MDX、LaTeX）、Sheets、Slides、从模板；PDF 为打开/处理入口，按 Draw 实际能力显示未就绪/只读/可编辑。
- 行右键：打开、在新标签打开、保存历史（恢复为新副本）、星标/取消、重命名、复制、移动到…、在文件管理器中显示、删除。
- 删除确认：标题 + 路径 + “移到回收站/取消”；永久删除二次确认。
- 重命名：内联输入；冲突提示；非法字符校验。
- 设置：通用/外观/编辑器/Agent/引擎/更新/关于。

### G-5 键盘

| 键 | 动作 |
|---|---|
| `Primary+K` | 聚焦搜索 |
| `Primary+N` | 新建（默认 Writer） |
| `Primary+O` | 打开文件 |
| `Primary+S` | 保存 |
| `Primary+W` | 关闭标签 |
| `Primary+Shift+P` | 命令面板 |
| `Primary+,` | 设置 |
| `Esc` | 关闭浮层/清搜索 |
| `↑/↓` | 列表移动 |
| `Enter` | 打开 |
| `Space` | 预览（后续） |

### G-6 响应式

按 Home 窗口内容区的逻辑宽度 `w` 判定，临界点计入较窄一档。对照 `prototypes/nekooffice-home/styles/layout.css` 的栏位和 `components.css` 的卡片、完整文件列表；不把受屏幕倍率影响的物理像素当作断点。

| 宽度 | rail | 文件侧栏 | 右侧辅助栏 | 新建卡列数 | 完整文件列表 |
|---|---|---|---|---|---|
| `w > 1320` | 76 | 常驻 | 显示 | 4 | 全部列 |
| `1180 < w ≤ 1320` | 76 | 常驻 | 隐藏 | 4 | 全部列 |
| `1080 < w ≤ 1180` | 76 | 常驻 | 隐藏 | 2 | 全部列 |
| `820 < w ≤ 1080` | 76 | 抽屉 | 隐藏 | 2 | 全部列 |
| `560 < w ≤ 820` | 64 | 抽屉 | 隐藏 | 2 | 隐藏位置、大小 |
| `w ≤ 560` | 64 | 抽屉 | 隐藏 | 1 | 再隐藏类型，保留文件操作 |

≤820px 时简化顶栏，rail 隐去文字但保留可访问名称；左下主题操作和新建始终可达。跨回常驻宽度时解除抽屉遮罩，不丢焦点或文档状态。

### G-7 验收

- 1280×820（文件侧栏常驻）与 960×640（文件侧栏为抽屉）都用 76px rail、隐藏右侧辅助栏且无溢出；深/浅色对比度 ≥4.5:1（正文）。
- 所有可点击元素有 hover/focus/pressed；键盘可达。
- 动画 ≤240ms（浮层），无布局抖动；系统要求减少动效时禁用位移和缩放动画。
- 与 H5 原型视觉一致（间距/字号/颜色 token）。

---

## 附录 H：Agent 工具目录

### H-1 权限矩阵
这里只列候选宿主能力，不是 ACP 方法清单。Q3/Q4 已确认公式范围，但 `math.insert/replace` 与 `doc.insertFormula` 仍须对应 304/402、902[格式] 和授权/撤销验收通过才注册；普通文本 v1 profile 不获得数学树写权限。`tex.compile` 用独立 `execute` 授权和任务预览；任何执行权限均不能从文件写权限推导。


| 工具 | 读 | 写 | 格式化 | 插入 | 删除 | dry-run |
|---|---|---|---|---|---|---|
| `doc.read` | ✓ |  |  |  |  | — |
| `doc.readOutline` | ✓ |  |  |  |  | — |
| `doc.replaceRange` |  | ✓ |  |  |  | ✓ |
| `doc.insertText` |  |  |  | ✓ |  | ✓ |
| `doc.setStyle` |  |  | ✓ |  |  | ✓ |
| `sheet.list` | ✓ |  |  |  |  | — |
| `sheet.readRange` | ✓ |  |  |  |  | — |
| `sheet.writeRange` |  | ✓ |  |  |  | ✓ |
| `sheet.setFormat` |  |  | ✓ |  |  | ✓ |
| `sheet.insertRows` |  |  |  | ✓ |  | ✓ |
| `sheet.deleteRows` |  |  |  |  | ✓ | ✓ |
| `slide.list` | ✓ |  |  |  |  | — |
| `slide.read` | ✓ |  |  |  |  | — |
| `slide.add` |  |  |  | ✓ |  | ✓ |
| `slide.writeText` |  | ✓ |  |  |  | ✓ |
| `slide.setLayout` |  |  | ✓ |  |  | ✓ |
| `slide.delete` |  |  |  |  | ✓ | ✓ |
| `math.render` | ✓ |  |  |  |  | — |
| `math.insert` |  |  |  | ✓ |  | ✓ |
| `math.replace` |  | ✓ |  |  |  | ✓ |
| `doc.insertFormula` |  |  |  | ✓ |  | ✓ |
| `tex.listFiles` | ✓ |  |  |  |  | — |
| `tex.readFile` | ✓ |  |  |  |  | — |
| `tex.writeFile` |  | ✓ |  |  |  | ✓ |
| `tex.compile` |  |  |  |  |  | execute，先预览 |
| `tex.readLog` | ✓ |  |  |  |  | — |
| `file.read` | ✓ |  |  |  |  | — |
| `file.search` | ✓ |  |  |  |  | — |
| `file.create` |  |  |  | ✓ |  | ✓ |
| `vault.list` | ✓ |  |  |  |  | — |
| `vault.search` | ✓ |  |  |  |  | — |

### H-2 提案和提交是不同的返回

所有变更工具只接受 `dryRun: true`，先返回提案或无变化。以下是两个阶段的**不同**回执：

```json
{"status":"proposed","jobId":"j17","proposalId":"p3","changed":false,"diff":{"kind":"sheet","range":"D4","before":["56000"],"after":["0"]},"warnings":[]}
```

宿主私有 `review(jobId,proposalId,decision)` 只收已验证的用户操作；拒绝不写，批准则在同一队列内由宿主 `applyApproved(jobId,proposalId)` 复核版本、范围和资格并消费一次。两者不注册为 Agent 工具，不能通过改参数或重新调用提案实现提交。写前意图、结果落账和未知状态见桥接 §3.2。

```json
{"status":"applied","jobId":"j17","proposalId":"p3","changed":true,"revision":43,"undoGroup":"batch-123","warnings":[]}
```

- 拒绝返回 `denied` 与 `PERMISSION_DENIED`，过期/冲突/失败分开返回；只在结果明确时报告 changed。`partial`、`reconcile` 返回已知执行子集和可行恢复动作，不能谎称零修改。
- 撤销限定单文档的批准批次，后端不支持时须有可靠快照恢复，否则不启用写入。

### H-3 路径与身份

- `documentId` 是逻辑身份，`sessionId` 表示一次打开；工具根据宿主上下文绑定两者和 revision，不按当前标签执行。路径由宿主复验并限制到授权对象。
- 宿主工具不转交任意文件句柄。普通文件 Agent 可在进程权限允许时修改文件包或真实副本，原件移交另需显式协调；详见桥接 §7、§9。

---

## 附录 I：构建、发布、迁移运行手册（planned；Q1、Q2、Q5 方向已定）

### I-1 版本

- app 与 engine 的兼容范围、构建 ID、补丁清单、线协议版本和能力须一起核对。候选 Ely wire=13 不是 app 清单 schema 1，不用包名或 semver 猜兼容。
- `engine.json` 写入 git commit、LO 版本、构建时间、哈希。

### I-2 产物核对

先验证 §9.2 的实际 Cargo 目标，再以 NKO-001 选定并通过实测的打包路径由 NKO-501 固化一次性命令。记录工具链、源码标识、各包校验值、worker/资源路径；在空配置、无 dev PATH 环境逐个安装并操作。不以旧端 `pnpm package:linux` 构建 NSH。


### I-3 包布局

```text
nekooffice/                  # 同一完整安装负载；AppImage/deb/rpm 由同一快照生成
  bin/nekooffice                       # 用户入口；自管更新时转入稳定启动器
  libexec/nekooffice/update_launcher   # 124，独立于候选版本槽
  libexec/nekooffice/nekooffice-lok-worker
  libexec/nekooffice/nekooffice-tex-worker
  lib/nekooffice/libreofficekit/...
  lib/nekooffice/tex/...
  lib/nekooffice/media/...             # 本目标离线播放 runtime 和 codecs
  share/nekooffice/media/...           # 支持 profile、资源与版本清单
  share/nekooffice/templates/
  share/nekooffice/fonts/noto-cjk/...
  share/nekooffice/fonts/math/...
  share/nekooffice/tex/bundle/...
  share/nekooffice/engine.json
  share/nekooffice/tex/tex.json
  share/applications/dev.nekooffice.app.desktop
  share/icons/hicolor/.../nekooffice.png
  share/licenses/...
```

- 以上布局是 Linux logical layout，不是跨平台的共享磁盘路径。Windows/macOS 的 app bundle/install root、签名、ACL、resource lookup 和更新替换由各自 package adapter 定义；每份产物必须包含等价的引擎、字体、离线媒体运行库/编解码器与资源清单及可校验身份。自管更新还须有独立稳定启动器；托管组件按 §8.5 只走系统入口。独立解码进程若入选须随包交付并列入 120 的隔离矩阵，LOK 内解码则核对 worker 自带资源。501 核清单，502 从安装产物复验 E-58、66、69。
- 这是内部逻辑布局，501 按实际装载器与发行版路径固化；主包带齐引擎与默认字体，不依赖 WebKit、系统 TeX、dev PATH 或参考树。只有验证过的生产后端进入负载，不同时捆绑多套写入 owner。
- AppImage 自包含；deb/rpm 如因包管理器技术拆为多个组件，也必须作为默认安装的硬依赖精确配套交付，离线安装介质带齐，不能用 `Recommends` 把引擎变为可缺省项。Windows/macOS 原生包也不得把默认引擎留作用户必装外部依赖。
- 系统 TeX/字体仅作为设置中的显式额外选择，失败不自动换用更宽权限的 provider。包内引擎缺件为损坏状态；开发中可保留源码读写降级，但不能据此验收完整发行包。

### I-4 升级矩阵

| 场景 | 期望 |
|---|---|
| 主包升级、内部引擎不变 | 按 I-1 验证兼容与资源清单，不兼容则回退完整版本，禁止拼凑发布 |
| 内部引擎更新、主程序不变 | 同上，LOK/TeX/字体分域验签与回滚；不自动引入系统 provider |
| 全部同时升级 | 同一冻结快照的完整包通过矩阵才切换 |
| 引擎缺失 | 应用保护编辑态并提示修复；该安装包为损坏/不完整，不通过发布验收 |
| 旧数据目录 | 129 在主窗口确认后调用 118 复制、校验和迁移，失败保留旧数据并可恢复，不误报空新库 |
| 本批统一改名 | 117/118/129 通过；新安装只有 NekoOffice 默认身份，旧兼容别名有边界且可回退 |
| 降级 | 拒绝不兼容协议/新 schema；保留新旧副本，不用旧备份覆盖升级后用户新改动 |

### I-5 统一改名与数据迁移运行手册（117→118→129→501→502）

1. integration owner 从真实 tracked 源码和产物入口重取身份清单，逐一列新旧映射、实际消费者和文件 owner；旧扫描数量不是替换清单。保持来源、历史证据、用户文件正文和外部 URL，不做盲目全库替换。
2. 只在仓内隔离 fixture 中演练旧数据备份、schema/权限/内容摘要与受保护数据可解锁性；真实用户数据首次迁移必须展示源/目标和影响并由用户确认，不因统一改名方向已定而直接操作个人目录。
3. NKO-117 串行更改显示名、`dev.nekooffice.app`、包/crate/二进制、desktop/MIME/autostart/单实例和默认数据/缓存/日志根；旧 ID 只供识别迁移或有界兼容，旧新并行时禁止两个写 owner。
4. NKO-129 每次启动执行 §2.3，依 117 映射和 118 只读发现结果分流；确认绑定本次源、目标和版本，变化则作废重问。NKO-118 经 storage 读旧根、写独立新根；先持久化迁移意图、复制并验证，再原子发布新根和完成记录。最近/会话/设置及受保护存储中的路径或身份经版本化适配，不做原文替换；重复启动、取消、满盘或崩溃保留可对账中间态。
5. 501/502 分别从实际包验证启动路径及 E-59，不假设存在安装脚本。安装新旧包和升级/卸载测试；NekoOffice 默认入口不存在遗留旧产品身份，旧包替代/清理规则不删除数据。新根已有用户内容时停止覆盖并显示冲突，不能重复导入静默覆盖。
6. 回滚只切回已验证可用的版本/根；若切换后新根已产生新写入，先冻结并对账，保留两份并提供导出/恢复，绝不能以旧备份覆盖新改动。

### I-6 发布检查清单

- [ ] 按 §9.2 逐个实际 manifest 跑 fmt、clippy、test 与 build；有根 workspace 后才使用 workspace 命令
- [ ] NSH headless、真窗口与已验证的打包命令
- [ ] 引擎构建/哈希/许可证/notices
- [ ] 兼容矩阵样本通过
- [ ] 性能报告在预算内
- [ ] NKO-119 目标原生 host/adapter 分别构建通过；NKO-120 按 OS 验证 worker/Agent/TeX/外编和媒体解码隔离、撤权、取消与后代停止；E-69 离线播放与随包资源复验
- [ ] Linux Wayland compositor + 中文 IME 通过；Linux X11、Windows、macOS 输入路径分别有真机证据
- [ ] 无 WebKit 子进程，源码/配置与每个 OS 安装包均无 WebView
- [ ] 公式语料/CJK/错误/主题、Slides 插入/编辑/放映/重开、DOCX OMML 与 ODT 数学对象及目标应用回读分别通过；兼容图片只在用户显式选择时启用
- [ ] 随包受控 TeX 编译器与离线 bundle：无网络/无 shell escape/超时/路径测试通过，任何完整目标不要求另装系统 TeX
- [ ] 默认内置 Noto CJK、系统字体显式选择、缺失回退与分引擎热切换按 OS 通过
- [ ] 117/118/129 全身份改名、应用内启动确认、复制验证、幂等/冲突/失败回滚与受保护数据可用性通过
- [ ] Linux 安装/卸载/升级（deb/rpm/AppImage；Flatpak 若入选）；Windows/macOS 按冻结 package matrix 验证安装/升级/回滚
- [ ] 更新签名/回滚
- [ ] 隐私/遥测检查
- [ ] README/变更日志/已知问题

---

## 附录 J：性能测量方法

- **工具**：`hyperfine`/目标平台原生启动计时（冷/热启动）、目标平台 RSS 工具、各 OS/compositor 的帧与 CPU profiler；Linux 可用 `perf stat`/`sysprof`/GTK `FrameClock`，Windows/macOS 记录 NKO-001 选定且实际安装的对应工具与版本；`du -sh` 或 package manifest 核对包体。
- **环境**：Linux X11 与真实 Wayland 各一组；Windows 与 macOS 原生 runner/机器各一组；关闭动画/Agent；Release；记录 CPU/GPU/OS/compositor/缩放和屏幕刷新率。
- **样本**：10k 行 XLSX、100 页 DOCX、200 页 PPTX、20MB PDF、1000 文件 vault。
- **流程**：热启动预热 3 次 → 测 10 次 → 取中位数/p95；滚动 10s 记录掉帧；输入 100 次取 p95；内存取峰值。
- **输出**：执行记录留环境、数据位置和分位数。冷启动不得先预热；热启动预热三次；样本数量不足同时列原始值。NKO-017 给出测量与校准建议，预算经主审采用后才是发布硬门。

---

## 附录 K：文档维护

- 本文负责决策、任务与依赖；专项契约按职责维护，不能各自改变发布范围。只有主 session 可改规范和[执行记录](NEKOFFICE-DELIVERY.md)。
- 变更记录写清来源、理由、受影响任务/样本、兼容与撤回方式。修改公共契约先列消费者，暂停受影响交付，逐一验证；刷新上游按交互规范 §2.3。每轮交付与周复盘重查状态、失败样本和未决项。

## 附录 L：主 UI 的 H5 对照边界

`prototypes/nekooffice-home/` 仅供核对主窗口交互，用户已亲测多标签/三模式。保留已停止的原型工作，不自动重启、重审、随包分发或作为构建依赖。下表验收的是 **NSH 外壳**。

| 参考入口 | 原生交互不变量 | 不包含 |
|---|---|---|
| `index.html`、`shell-navigation.js`、`styles/titlebar.css` | 第一层常驻页、文档签、新建、窗口操作；第二层品牌/搜索/Agent | 不继承 DOM、本地存储或浏览器快捷键限制 |
| `views.js`、`library.js`、`styles/layout.css`、`styles/components.css` | 首页/日历/待办与文件导航分列；模板可回，到窄宽度不丢操作 | 不使用示例文件状态作为真实文件系统 |
| `tabs.js`、`tab-strip.js`、`writer-format.js` | DOC、Markdown（MD/MDX）、LaTeX 新建；切签、去重、邻签关闭、首页/模板不销毁会话 | 不用 HTML mock 推断格式、保存或编译 |
| `styles/base.css`、`settings.js` | 保留默认配色、左下主题入口、焦点和减少动效 | 不证明引擎缓存热刷新 |
| 顶栏 Agent | 入口、文案、位置和可达性 | 卡片交互不转为 ACP 规格 |

从真实主窗口验证：新建三种 Writer 文档并分别输入 → 回首页与模板 → 逐一返回核对内容、选区和历史 → 关闭后台签、取消批量关闭 → 缩放窗口与切换主题。探针只计实际已接通步骤；完整通过还需持久化与重开。编辑器、公式、Agent 内部行为和模型由 §5、§7 与专项规范验收，**没有 H5 mock 到正式引擎的映射**。
