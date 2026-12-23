# NekoOffice LaTeX 集成设计

版本：0.4（完整引擎随包、首批公式与原生 OMML 优先）
日期：2026-12-22
状态：完整引擎、DOC/Slides 公式首批与 OMML 优先已确认；按主计划 §10–11 分格式验收，不代表实现通过。
关联：`NEKOFFICE-0.1-PLAN.md`、`NEKOFFICE-INTERACTION-AND-INTEGRATION.md`、`NEKOFFICE-AGENT-DOCUMENT-BRIDGE.md`；旧版公式入口 `packages/editor-core/src/math/`

---

## 0. 结论

> **2026-12-21 用户确认：Writer 包含 DOC、Markdown（MD/MDX）、LaTeX（`.tex`）三个版本。2026-12-22 补充确认：引擎带齐、公式首批做好，优先原生 OMML，默认 Noto CJK、可选系统字体。** Note/Document/Tex 是内部模型与引擎分工，统一归 Writer 产品入口；完整 `.tex` 与公式能力分开验收。旧版源码写作、公式、会话和往返资产优先复用并允许整体迁移优化，仍须 NSH 原生、无 WebView。主 UI 已实测通过，不以 H5 mock 定编辑器能力；已定方向不代表编译或格式互操作已经通过。

NekoOffice 引入 LaTeX 分三层，按风险从低到高：

| 层 | 内容 | 版本 | 依赖 | 是否必须 |
|---|---|---|---|---|
| L1 公式 | MD/MDX 行内与独立公式；DOC、Slides 插入/修改/撤销/保存重开 | 首批目标，各自分格式验证 | RaTeX adapter + 唯一文档后端/数学对象 | 必需；显示预览不是语义保存 |
| L2 完整文档 | Writer LaTeX 独立源码；项目编译、预览和日志 | 107 源码与 018/108 编译分开实施，完整发行包带齐引擎 | 默认随包受控 Tectonic/离线 bundle，系统 provider 显式可选 | 必需；缺引擎不阻断源码恢复 |
| L3 互操作 | DOCX 原生 OMML 优先；ODT/Slides 数学对象与源/语义往返 | 902 先取证、402/304 首批消费，不再延至 0.4+ | 成熟解析/转换器与真实格式过滤器 | 原生优先；兼容表示须用户明确选择 |

**核心决策**：

- **数学公式用 RaTeX core**：纯 Rust 数学解析/布局；`ratex-gtk4` 的 `RatexFormula` 是当前 GTK4/Linux 原生控件路径，MIT、KaTeX 语法兼容、无 WebView。跨平台生产端须由 NKO-119 按选定 NSH/native host 为相同数学模型提供目标平台 adapter；SVG/PNG 用于明确允许的导出/兼容表示，不代替原生公式对象。
- **完整 LaTeX 优先验证 Tectonic**：`tectonic 0.17`，独立 worker 内运行，随完整包交付编译器与固定离线 bundle；系统 TeX 只作为显式可选 provider，不以本机已有工具代替随包交付。
- **DOC 原生 OMML 优先**：先复用并验证成熟的数学解析/OMML/ODF 转换与过滤器，保存后必须仍是目标格式可编辑数学对象。RaTeX 的 SVG/PNG 用作预览、导出或用户明确选择的保源兼容表示，不作为原生公式默认替身。
- **不引入 KaTeX/MathLive/MathJax 到生产端**：它们是 JS/WebView 依赖，与“无 WebView”冲突；只保留旧端兼容语料作回归对照，不以 H5 为编辑器依据。
- **`.tex` 是 Writer 的独立模式**：新建与文档标签须与 DOC、MD/MDX 区分。NKO-108 是完整编译能力切片；完整包要带齐默认编译器与离线资源，实际安全/兼容资格仍待验证，不能把公式插入或“系统上有 TeX”当完成。

---

## 1. 目标与非目标

### 1.1 目标

下列是首批目标，按实现依赖逐项交付；Q1–Q5 已确认，不再以待答复为由冻结。首选原生 OMML 不承诺全部 LaTeX 均可无损转换；每个支持构造、目标格式和兼容表示都须可检查且经过真实往返。

- Note 中现有 `$...$`/`$$...$$` 公式可打开、渲染、编辑、保存，Markdown 往返不丢。
- Slides 可插入/编辑公式，放映时清晰。
- Writer 可插入公式，保存 DOCX/ODT 后重开仍可识别/重编辑。
- 公式渲染原生、离线、主题一致、CJK 文本可混排。
- Writer LaTeX 模式提供 `.tex` 项目的编辑/编译/预览/错误定位；默认引擎随包，用户可选经验证的系统 provider。开发期缺编译器仍保留源码操作，但完整发行包不能靠这条降级通过。
- 公式模式仅解析排版数据；完整 `.tex` 编译执行 TeX 语言的能力必须限定在沙箱内，禁止 shell escape/网络与越界路径，不把“支持宏”误写成任意系统代码可执行。

### 1.2 非目标（0.1）

- 不实现完整 TeX IDE（包管理、自动补全全部命令、SyncTeX 双向、完整 BibTeX 管理）。
- 不承诺 KaTeX 100% 语法；以兼容语料和差异表为准。
- 不保证任意 TeX 宏都可转换为 OMML/ODF；先登记并验收分式、上下标、根式、矩阵、积分、重音和 CJK 文本的支持子集。未支持构造保源、拒绝有损转换，或让用户明确选兼容表示，不能把首选原生改回默认图片。
- 不支持 `\write18`/shell escape、网络访问、`\includegraphics` 任意外部路径。
- 不把 MathLive/KaTeX 嵌入 NSH 生产端。

---

## 2. 选型

### 2.1 公式渲染

| 方案 | 运行时 | 原生 | 无 WebView | 许可 | 结论 |
|---|---|---|---|---|---|
| KaTeX | JS | 否 | 否 | MIT | 仅旧端兼容对照 |
| MathLive | JS/Web Component | 否 | 否 | MIT | 仅现有 NekoWite；不迁移 |
| MathJax | JS | 否 | 否 | Apache-2.0 | 不采用 |
| **RaTeX core** | **纯 Rust** | **Linux GTK4 adapter 为当前原生证明；其他 target adapter 待验证** | **是** | **MIT** | **采用 core/model，UI 走 NKO-119 ports** |
| LibreOffice Math | LOK/Math 对象 | 是 | 是 | MPL-2.0 | NKO-902/402 原生可编辑数学与过滤器资格验证 |

RaTeX 0.1.16 对照项（逐项实测，不能从库名推定已集成）。`spikes/nekooffice-ratex/` 使用 gtk4-rs 0.9，NSH 0.10.1 使用 0.11，两者直接同图链接失败；`spikes/nekooffice-nsh-shell/adapter-ratex/` 的本地端口仅有初步绘制证据，不代表编辑器接线、缩放或导出合格。

- `ratex-gtk4`：`RatexFormula`（GTK4 widget，Cairo 绘制，`error-message` 属性）；仅是当前 Linux/GTK standalone adapter 参考，不证明 Windows/macOS host controls 已接入。
- `ratex-svg`：`DisplayList` → 启用 `embed-fonts` 并按输出设置 `embed_glyphs` 后验自包含 SVG（可嵌入 Writer/Slides，可转 PNG）。
- `ratex-render`：`DisplayList` → PNG（tiny-skia）。
- `ratex-pdf`：仅调研候选，未纳入 spike，API 与矢量输出未验。
- `mhchem`（`\ce`/`\pu`）、CJK fallback、公式编号/`\tag`。

### 2.2 完整 LaTeX

| 方案 | 许可 | 体积/依赖 | 结论 |
|---|---|---|---|
| **Tectonic** | MIT | 可执行/worker 内嵌；固定离线 TeX bundle | 默认随完整包；须通过 018/108 |
| 系统 TeX Live（`latexmk`/`xelatex`） | 混合（LPPL 等） | 用户显式配置的既有工具 | 可选 provider，不能作为默认交付前置 |
| Typst | Apache-2.0 | 小、快 | 不是 LaTeX；不替代 |
| latex-rust | 未定 | 纯 Rust 数学渲染 | 只作对照，不用于完整文档 |

**策略**：`TexCompiler` 抽象 + 明确来源的 provider，不在失败后自动换引擎：

1. `EmbeddedTectonic`：随完整发行包提供的编译器 + 固定离线 bundle，独立 worker 内运行，是默认 provider。
2. `SystemTectonic`：用户主动配置并验证身份、版本、路径的 `tectonic`，按同等 OS 隔离资格验收。
3. `SystemLatexmk`：用户主动配置 `latexmk`/`xelatex`；必须验证禁 rc、禁 shell escape 和子进程约束，不因可在 PATH 找到就启用。

开发树、损坏包或用户选中 provider 缺失时仍可打开、编辑、保存 `.tex`；编译/生成预览显示未就绪并给修复入口，不影响其余模式。这是恢复保证，不是完整发行包省略编译器的理由。

**旧版迁移与 Agent**：复用原 NekoWite 的源码编辑、文档身份/历史、公式源与错误恢复语义及测试，允许优化交互。原有公式管线不等于完整 `.tex` 编译器；完整项目/日志/预览另验。MDX/TeX 本身可直接供 Agent 编辑，必要时附项目/资源映射和版本，不强造私有中间格式。Office↔Agent 的可编辑文件包与直接文件路径见 `NEKOFFICE-AGENT-DOCUMENT-BRIDGE.md`，其 PDF 预览不会自动回写 `.tex`。

---

## 3. 架构

```
┌──────────────────────── NekoOffice（NSH 主进程）──────────────────────────┐
│ NSH/native host adapter：Linux Wayland 主路径/X11 兼容、Windows、macOS 分别实现 │
│ Formula model/cache：纯 LaTeX/Math data；host renderer 按 target 适配，不共享 UI API │
│ Writer/Slides：文档唯一 owner；OMML/ODF/Slides 原生对象按真实格式能力写回       │
│ TeX editor：源码/日志/预览；编译请求走 OS process/sandbox ports              │
└───────────────┬────────────────────────────────────────────────────────────┘
                │ authenticated local endpoint (transport selected per OS)
                ▼
┌──────────── nekooffice-tex-worker（完整发行包内的独立进程） ─────────────┐
│ 默认随包 Tectonic + 固定离线 bundle；逐 OS 经资格验证的 sandbox           │
│ 临时目录、无网络、无 shell escape、超时/内存限制                         │
│ 输出 PDF/日志/aux；错误解析为 {file,line,message}                         │
└──────────────────────────────────────────────────────────────────────────┘
```

- 原生 widget/host 对象只留在 UI 主线程；可传输的纯排版输入/结果才跨线程，按编辑 revision 与数学绘制 generation 丢弃迟到结果。Linux GTK4 adapter 已有探针路径；Windows/macOS 不据此推定同一 widget/API 可用，须由 NKO-119 逐平台验证。
- **TeX 编译**永远不在 UI 线程；独立进程，可被杀；输出写临时目录，验证后只发布本次预览；导出到用户目录需单独确认。每 OS 的进程限制、撤权和后代进程终止由 NKO-120 验收。
- **缓存**避免重复解析/绘制；仅实际绘制颜色、数学字体或 DPI 等变化使相应缓存失效。

### 3.1 Crate（planned）

| crate | 职责 | 依赖 |
|---|---|---|
| `nekooffice-math` | 公式模型、RaTeX 封装、缓存、SVG/PNG 导出、错误 | `ratex-*` |
| `nekooffice-math-ui` | 公式对话框、目标平台 renderer port 适配、插入/更新 | `nekooffice-math`、`nekooffice-platform` |
| `nekooffice-tex` | 107 持有 `.tex` 模型和项目文件，108 接 `TexCompiler`、日志解析和预览 | app 注入编译端口；源码会话不依赖可用编译器 |
| `nekooffice-tex-worker` | 随完整发行包提供的独立编译进程 | 默认 Tectonic/显式可选系统 TeX |
| `nekooffice-docs` | `DocumentKind::Tex`、保存/恢复的公共会话契约 | 不反向依赖具体编译器；app 注入 adapter |

---

## 4. 数据模型

### 4.1 公式

```rust
pub struct Formula {
    pub latex: String,
    pub display: bool,
    pub number: Option<String>,   // \tag 或自动编号结果
    pub label: Option<String>,    // 交叉引用（后续）
    pub color: Option<String>,    // 主题默认/显式
}
```

- 只存 LaTeX 源；渲染结果可重建，不存纹理。
- `number` 由文档层管理；RaTeX 的 `\tag` 只影响单次渲染，不提供文档级计数器。

### 4.2 Note（Markdown/MDX）

复用现有 NekoWite 节点语义：

- `math_inline`：`attrs.latex`；Markdown `$...$`（含 `$` 时用 `$$...$$`）。
- `math_display`：`attrs.latex`；Markdown `$$\n...\n$$`。
- 序列化规则见 `packages/editor-core/src/math/nodes.ts`；无编辑时保护原始字节；经模型编辑时按旧版封套、规范化与 MDX 语料分别验收。
- MDX 中禁止把公式当 JSX 执行；按文本节点处理。

### 4.3 Writer（DOCX/ODT）

- 公式身份关联宿主 document/session、稳定对象 ID、revision/selectionVersion、源表示与转换器版本；源、原生数学树和预览不是三个写 owner。单一文档后端负责最终事务和撤销，UI 不解包直写 OOXML。
- DOCX 优先原生 OMML；ODT 使用其原生数学/嵌入对象表示，各自验证语义、排版和可编辑性。原生能力必须用保存后文件中的数学结构、目标应用实际编辑并重存回读证明，不能只看预览。
- 既有 OMML/ODF 公式无修改时保留原始结构与未知部件；修改时仅更新已支持的数学子树。源不能逆推出时不伪造可恢复 LaTeX，不支持转换时保留/拒写，不栅格化整篇。
- LaTeX 源是可选的精确来源，不是从任意数学树都能无损反解的保证。需要保存精确源时使用独立元数据及大小/编码限制，不能覆盖作者无障碍描述；元数据损坏也不得破坏仍有效的原生公式。
- 图片 + 精确源只在用户明确选兼容表示时使用：RaTeX→自包含 SVG 或 PNG，标明“图片公式，非原生 OMML”；DOCX 自定义部件/ODT 元数据的往返必须先验。源丢失时保留视觉和原件/恢复点，禁止冒充可重编辑。

### 4.4 Slides（PPTX/ODP）

- 首批提供公式插入/修改/撤销、缩放/旋转/对齐和放映；原生可编辑数学对象优先，PPTX/ODP 各自支持的表示由 902[Slides] 验证，不能凭 DOCX OMML 成功推定 PPTX 成功。
- 对象含稳定 shape/formula ID、源/原生表示类型、数学树或源摘要、后端能力与版本；几何变更不把公式重新当普通文字解析。兼容 SVG/PNG 形状必须显式选择并持有独立源，保存重开、目标应用与放映分别验收。
- 备注中可用 `$...$` 文本，按 Note 规则渲染（后续），但不能替代页面中可编辑公式的本批验收。

### 4.5 `.tex` 项目

```text
project/
  main.tex
  nekooffice.toml
  figures/
  refs.bib
  .nekooffice/
    build/          # 非权威派生物；worker 临时目录在宿主管理范围内，不进入用户可见输出
    cache/
```

`nekooffice.toml`：

```toml
schema = 1
main = "main.tex"
provider = "embedded-tectonic" # embedded-tectonic|system-tectonic|system-latexmk
output = "main.pdf"
shell_escape = false
```

`provider` 只允许三个显式 ID：`embedded-tectonic` 选择包内默认，`system-tectonic` 或 `system-latexmk` 只有在用户已于设置中选择并验证对应 executable 后才可用。配置不支持 `auto`、PATH 自动发现或失败后 fallback；无效/不可用时报告未就绪，不改用另一个 provider。

- `.nekooffice/` 不参与搜索/索引；删除可重建。
- 单文件不要求项目配置。配置只作数据，拒绝未知 provider/越界路径/开启 shell escape；不接受任意 argv、脚本或自动启动。`output` 仅建议导出名；预览写私有目录，不自动替换同名用户 PDF。

---

## 5. 渲染与缓存

### 5.1 Linux GTK4 standalone API（0.9 示意；不是跨平台生产 UI 契约）

```rust
use ratex_gtk4::RatexFormula;

let formula = RatexFormula::new();
formula.set_latex(r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}");
formula.set_display_mode(true);
formula.set_font_size(18.0);
formula.set_color(Some(&theme_foreground)); // None = GTK 主题前景色
formula.set_padding(4.0);
```

- `error-message` 属性：解析/布局失败时显示源码 + 错误，不 panic。
- `baseline-px`：行内公式与文本基线对齐。
- 主题切换：随主题的公式预览按实际前景色重绘，不改内容颜色或字号，不清无关缓存；不要在深色主题用黑色公式。
- CJK：默认使用随包 Noto CJK 的已验证资源并可选系统字体；`RATEX_UNICODE_FONT` 仅为待验证适配机制，不能依赖用户环境恰好设置。Noto 不替代公式专用数学字形，丢失资源时有明确错误和受控回退。
- DPI：GTK 控件字号和内边距使用逻辑像素，不能再乘设备倍率；位图导出显式指定 DPR，NSH 适配需复验。

### 5.2 缓存

```rust
#[derive(Hash, Eq, PartialEq)]
struct FormulaKey {
    latex: String,
    display: bool,
    size_px: u32,
    color: Option<u32>,
    dpr_ratio: (u32, u32),
    ratex_version: &'static str,
    math_font_generation: u64,
    math_paint_generation: u64,
}
```

- `dpr_ratio` 存实际绘制采用的正整数最简比（设备像素/逻辑像素），1×、1.5×、2× 分别为 `(1, 1)`、`(3, 2)`、`(2, 1)`。拒绝零或无效倍率，不截断到整数倍；等价比例归一后命中同一键。
- 内存 LRU：默认 512 项/32MB；SVG 文本按大小计。
- 0.1 仅使用内存，不建磁盘公式缓存，也不读取遗留缓存。后续若开放磁盘缓存，须先补独立存储任务、权限和清理验收；默认关、受保护文档禁用、只缓存成功结果。用户明确导出的 SVG 是独立输出，不属于缓存。
- 字体代际仅含 mathFontPolicy、数学字族身份及其实际回退；绘制代际仅含影响公式输出的颜色等样式。UI、源码字体和 locale 不递增这两个代际；公式源变化只失效对应项。
- 同一文档内相同绘制输入可复用。受保护文档缓存按会话隔离，锁定或关闭即释放；错误、取消和过期结果不得写入。

### 5.3 错误

| 错误 | 表现 | 行动 |
|---|---|---|
| 解析失败 | 显示源码 + 红色错误行 | 用户修正；不插入 |
| 不支持命令 | 源码 + `unsupported command` | 建议替代；可强制插入源码 |
| 过大 | 限制宽度/高度；提示 | 拆分/缩小 |
| 字体缺失 | fallback + 提示 | 安装/指定字体 |

---

## 6. 编辑 UX

### 6.1 公式对话框

```text
┌ 插入公式 ─────────────────────────────┐
│ [LaTeX 输入框（等宽，多行）]            │
│ [公式实时预览]                         │
│ ( ) 行内  ( ) 独立                     │
│ 错误：...                              │
│ [取消] [插入/更新]                     │
└────────────────────────────────────────┘
```

- 打开：工具栏、`Primary+Alt+E`、右键“插入公式”、双击已有公式。
- 预览经 NKO-119 的目标平台原生公式绘制端口，控件边界和失败处理同 §8。输入 120ms 去抖后渲染；空输入显示占位。
- 行内/独立切换即时预览；独立模式居中。
- 快捷键：`Primary+Enter` 插入；`Esc` 取消；`Tab` 在输入/选项间移动。`Primary` 在 Linux/Windows 为 Ctrl、macOS 为 Command；`Alt` 在 macOS 为 Option，映射与系统快捷键冲突按 NKO-123 原生验收。
- 编辑已有公式：预填源；更新替换节点/图片；保留位置/编号。
- 错误时禁用插入；提供“仍然插入源码”（Note 可选）。
- 无障碍：输入有 label；Linux GTK adapter 可用其 native accessible notification；每个目标 NSH/native host 的 label/错误提示/读屏树按 NKO-119、NKO-502 独立验，预览有文本替代（LaTeX 源）。

### 6.2 菜单位置

- Writer/Note：插入 → 公式；工具栏 Sigma。
- Slides：插入 → 公式；形状工具旁。
- 右键：编辑公式/复制 LaTeX/转换为图片（Writer）。

### 6.3 公式编号/引用（后续）

- 文档级计数器；`\tag` 优先；`\label{...}` 存节点属性；`\ref{...}` 渲染为编号。
- 交叉引用在保存/重排后更新；不依赖 TeX 编译。
- 0.1 只支持 `\tag` 的视觉编号，不保证跨文档引用。

---

## 7. Writer/LOK 集成

### 7.1 方案对比

| 方案 | 可编辑性 | Word 兼容 | 实现量 | 结论 |
|---|---|---|---|---|
| A 图片 + 源元数据 | NekoOffice 在精确源仍在时可重编辑 | 图片，不是 Word 数学对象 | 低 | 显式兼容表示；不作为默认方案、不冒充原生 |
| B LibreOffice/ODF Math 对象 | 目标后端支持时可编辑 | DOCX 导出映射必须另验 | 中 | 与 C 共同在 NKO-902 取证；单一文档 owner |
| C OMML（DOCX 原生公式） | 已支持构造由 Word/宿主实际编辑 | 优先目标，真实版本另验 | 高（复用成熟转换器与过滤器） | 首批优先实现，902[DOC]→402；不宣称全 TeX 覆盖 |

### 7.2 原生优先流程

1. 用户插入/编辑 → 明确目标格式、表示与支持构造；预览和 dry-run 不写文档。
2. 原生路径先用已验证解析/转换器生成数学表示，拒绝未知执行性内容；由文档后端在队列内校验目标身份、revision、选区、权限与 inputPending 后提交为一个撤销事务。
3. 保存后检查 DOCX `m:oMath`/`m:oMathPara` 等实际数学结构，ODT 按本格式对象/内容结构独立检查；部件存在本身不等于数学语义正确。
4. 在目标 Word/LibreOffice/WPS 版本实际打开、修改公式并重存，再回读核对数学树、布局与未改正文。缺某目标环境明确未测，不能用截图或 XML schema 校验顶替。
5. 原生不支持时保留源与原件，显示具体损失；用户明确选 A 后才插入兼容图片，独立元数据与可读替代文本分开保存，并跑相同的保存/重开/源恢复测试。

### 7.3 风险与失败边界

- 任意 TeX 宏与 OMML/ODF 并非完全等价；按构造登记成功/保留/拒绝，禁止为了“转换成功”删除未知子树。
- 公式已变成图片、失去可编辑性、源或数学树变化都是实质损失，必须在提交/格式转换前可见，且可取消、撤销或从受保护恢复点恢复。
- A 的元数据可能被其他应用保存时丢弃；无精确源或可验证历史快照就说明无法重编辑，不自行新增会泄露内容的侧车。
- SVG/PNG 是可选兼容表示，不能因旧版 Office 不支持某图片格式就悄悄替换原生公式；图片公式不能承诺 Word 数学编号/目录语义。

---

## 8. Note/RichEditor 集成

- 复用 `math_inline`/`math_display` 的 `latex` 属性；NSH RichEditor 自定义节点渲染：
  - 预览和正文都由 `nekooffice-math-ui` 调用 NKO-119 的 native formula surface。仅 Linux GTK4 adapter 可评估与 NSH 同版 gtk4-rs 的 `RatexFormula` 移植控件，须验证 RichEditor 嵌入、基线与焦点。Windows、macOS 分别验证自己的原生绘制端口，不依赖 GTK widget。
  - 无合格原生路径时显示可编辑源码并说明原因；用户明确选择后才用自包含 SVG 作兼容显示。双击仍编辑精确源，节点身份和 Markdown 序列化不变；不得将显示回退写成图片或算作原生控件验收通过。
- 复制/粘贴：纯文本复制 LaTeX 源；富文本复制渲染图 + 源属性（尽力）。
- 撤销/重做：公式插入/更新为一个事务。
- 查找：按 LaTeX 源搜索；渲染文本不作为搜索内容。
- Markdown 往返：保持 `$`/`$$` 规则；`$` 在公式内时用 `$$` 包裹（沿用 NekoWite 的修复）。
- MathLive → RaTeX 迁移：语法对齐 KaTeX；逐条跑兼容语料；差异记录。

---

## 9. Slides 集成（首批，902[Slides]→304）

- 原生可编辑公式优先，UI 显示所用数学/源表示与目标格式能力；不能只接一个插图按钮就称公式完成。具体 PPTX/ODP 表示通过真实后端与样本确定，不从 DOCX 的 OMML 支持推断。
- 插入、改源/数学结构、取消与撤销各有测试；公式和形状几何分开，缩放/旋转/对齐不丢身份。明确选兼容 SVG/PNG 时保留精确源与独立元数据。
- 放映按对象绘制，缩放和导出清晰；样式遵从文档主题，不因应用深浅色切换把公式颜色反写进文件。
- PPTX/ODP 保存重开、目标应用实际再编辑与放映分别验，未知对象保留或拒写。备注中的公式按 Note 规则渲染（后续），不替代页面对象验收。

---

## 10. 完整 `.tex` 模式

### 10.1 文档类型

- `DocumentKind::Tex`；扩展名 `.tex`、`.latex`；项目根含 `nekooffice.toml` 时按项目打开。
- 编辑器：NSH `Editor`/`TextView` + 语法高亮；大文件虚拟化。
- 预览只读、带源 revision 与时间，属于编译结果；不是打开任意 PDF 的 Draw 会话，既不阻塞于 Draw 交付，也不能反写源码。无有效预览器时提供显式另存或外部打开，经用户确认。
- 错误：解析日志为 `{file,line,message}`，点击跳转；未知格式原文显示。

### 10.2 编译器抽象

```rust
pub trait TexCompiler: Send {
    fn name(&self) -> &'static str;
    fn compile(&mut self, req: &CompileRequest) -> Result<CompileOutput, TexError>;
}

pub struct CompileRequest {
    pub root: PathBuf,
    pub main: PathBuf,
    pub output: PathBuf,
    pub source_revision: u64, // immutable snapshot, not an arbitrary command line
    pub generation: u64,
    pub timeout: Duration,
}

pub struct CompileOutput {
    pub pdf: PathBuf,
    pub log: String,
    pub diagnostics: Vec<Diagnostic>,
}
```

- `SystemTectonic` 候选 argv：`tectonic --untrusted --only-cached --keep-logs --outdir <job-output> -- <main>`。依据 [Tectonic 0.17.0 v1 CompileOptions](https://docs.rs/crate/tectonic/0.17.0/source/src/bin/tectonic/compile.rs) ；`main.rs` 仅解析分派。`--untrusted` 禁用引擎已知不安全特性，`--only-cached` 限制 bundle 取用本地缓存，均不是 OS 隔离。参数分项传递，不拼 shell；固定二进制版本，实跑 `--help`、离线缺包、超时与路径用例后才能启用。
- `SystemLatexmk` 仅在单独验证禁读自动 rc、固定引擎及禁 shell escape、受限子进程/路径/资源后开放；无法证明则不可选。不得在失败后偷偷切到权限更宽的系统工具。
- `EmbeddedTectonic` 只能嵌在独立 worker，使用本地固定 bundle 与等效安全配置，不载入 UI 进程。
- `(documentId, sessionId, sourceRevision, projectSnapshot, generation)` 绑定私有输入和输出，覆盖所有参与文件与配置。取消、关签、输入或依赖变化时失效；只允许匹配且验证成功的结果替换最后有效预览，旧预览标过期。用户导出另走宿主保存事务。
- `generation` 是每个打开 session 的编译尝试序号，非外观代际。每次启动递增，取消、关闭、修改源码或项目依赖时在同一队列先作废票据再停任务。成功发布以队列中最后一次完整校验为准：取消在先则抑制成功，发布在先则报告已完成，不假报取消。仅切签、UI 主题/语言/源码显示字体变化不取消编译；输出只关联原 session，不抢焦点。

### 10.3 安全

- 只读授权项目快照、经验证的编译器及系统只读资源；只写本任务私有临时目录。进程组/进程树禁网、禁止 shell escape 与外部 shell 命令、最小环境与路径授权；Linux、Windows、macOS 的 sandbox/ACL、资源限制、撤权和后代停止须由 NKO-120 各自验证。隔离、配额或二进制校验不可用即禁用编译，不影响源码。
- 限制 CPU/内存/输出字节/文件数/超时（暂定 120s）；超时或取消停止进程组并确认退出。日志/诊断不可信，限制大小、跳转到快照内相对路径；不执行可点击内容，原始日志只在受保护本地供查看，外发前另授权。缺包提示，不自动安装。

### 10.4 Bundle

- Tectonic worker/provider, fixed offline bundle and Noto CJK ship in the complete installer for every frozen OS target. Bundle profile explicitly covers committed minimal docs, CJK, amsmath, image/citation examples; this is not the whole arbitrary TeX ecosystem.
- The ≤300MB bundle-size budget is measured per target/compression, not a waiver to omit compiler/resources or ask users to install system TeX. If qualification fails, block complete release for that target; source editing/recovery remains separately available.
- Offline-first: no runtime auto-download of bundles/packages; imported resources validate source, path, content and quotas and never execute import scripts. Concrete paths/integrity manifest are in main plan §8.4/Appendix I; artifacts locate resources relative to themselves, never dev PATH, references or developer cache.

### 10.5 工作流

1. 打开 `.tex` 项目 → 显示源码/文件树。
2. 编辑立即 dirty；用户保存当前版本成功后才清 dirty。编译取授权源码快照，不隐式保存。
3. 成功 → 本代预览；失败 → 错误列表 + 行号，保留上次结果并标过期。
4. 可选 watch 默认关，用户为已授权项目显式开启；保存后 800ms 去抖，权限/项目变化即停止。
5. Agent 读取/写入/编译/读日志均单独按能力授权；编译不是写入许可的副作用。

---

## 11. Agent 工具

| 工具 | 权限 | 说明 |
|---|---|---|
| `math.render` | read | LaTeX → SVG/PNG（不写文档） |
| `math.insert` | insert | 在 Note/Slides 插入公式 |
| `math.replace` | write | 替换公式源 |
| `doc.insertFormula` | insert | DOC 原生 OMML 优先；返回支持构造、表示与损失，兼容图片须显式选择 |
| `tex.listFiles` | read | 项目文件树 |
| `tex.readFile` | read | 读取 `.tex`/`.bib` |
| `tex.writeFile` | write | 写项目文件（dry-run/diff） |
| `tex.compile` | execute | 编译，返回诊断 |
| `tex.readLog` | read | 读取最近日志 |

- 所有写/编译工具 dry-run 或预览；编译不在主进程。公式工具只在 304/402 与 902[格式]、授权/撤销端口验收后按真实能力注册；普通 `docx-run/1`/`pptx-text/1` 文件包不因此获得公式数学树回写权限。
- 宿主不接受 `shell_escape=true` 或越界路径；任务范围由宿主与进程隔离共同强制。
- 审计只记工具/不透明目标 ID/结果，不记录路径或源码。

---

## 12. 测试

### 12.1 公式

- RaTeX vs KaTeX 黄金语料：分式、根式、积分、矩阵、环境、`\ce`/`\pu`、`\tag`；允许抗锯齿差异，结构/基线/宽度在阈值内。
- 现有 NekoWite 公式语料迁移：打开/保存/重开字节稳定；渲染不崩。
- 错误：未闭合、未知命令、过深嵌套；显示错误不 panic。
- CJK：`\text{你好}` + 中英混排；字体 fallback。
- 主题：light/dark 颜色；DPI 1/1.5/2。
- 缓存：NKO-103 建立 §5.2 纯缓存接口；NKO-121 接线并实测。相同绘制输入命中；只切 UI/源码字体或语言仍命中；数学字体/回退、实际前景色或 DPI 改变时重新绘制；迟到结果不回填，验证内存上限。按 E-39 验 `(6, 4)` 与 `(3, 2)` 同键，`(0, 1)`、`(1, 0)` 均在查缓存前拒绝；检查无磁盘缓存读写，受保护会话之间不共享，锁定/关闭后旧请求不复活。
- 复制/粘贴/撤销/查找。

### 12.2 Writer/Slides

- DOCX OMML、ODT 数学对象与 PPTX/ODP 对象分别记录目标版本和支持构造；分式、根式、上下标、矩阵、积分、重音、CJK/混排、未知/嵌套构造都要有正/负例。检查数学树与源，不只检查 ZIP/XML 有部件。
- 从真实窗口插入/修改/取消/撤销 → 原格式保存重开 → 在 Word/LibreOffice/WPS 的实际目标版本编辑公式并重存 → 宿主回读；核对数学语义、可编辑性、未改正文/布局与精确源（若原有）。目标环境缺失明确未测。
- 兼容图片另建样本：只有明确选择后使用 SVG/PNG，保源元数据与无障碍描述独立；元数据丢失/损坏时保留已有数学或视觉，分别验证有恢复点与无恢复点提示，不悄悄由原生转图片。
- 缩放/放映/打印/PDF 导出、同名对象/跨签迟到结果、权限拒绝和保存中继续修改均独立覆盖；失败不能替换原件或最后有效状态。

### 12.3 `.tex`

- 最小文档、`article`、中文 `ctex`、`amsmath`、`biblatex`/BibTeX、图片、超时、缺包、语法错误。
- 无网络；shell escape 被拒；项目外路径被拒；输出原子替换。
- 日志解析行号；错误跳转；重复编译缓存。
- 双 session 并行，取消与成功两种次序、旧项目快照、改依赖、切签和语言/字体同时变化，逐一核对票据；见主计划 E-55。
- 性能：冷/热编译；大项目；内存。

---

## 13. 打包与许可证

| 组件 | 许可 | 包 |
|---|---|---|
| RaTeX（`ratex-*`） | MIT | 核心 |
| KaTeX fonts（RaTeX 内置） | SIL OFL 1.1 | 核心 |
| Noto CJK | OFL | 默认随完整包，系统字体显式可选 |
| Tectonic | MIT | 默认随完整包的独立 worker/provider |
| TeXLive bundle | 混合（LPPL 等） | 默认随完整包的固定离线 profile |
| 系统 TeX | 用户环境 | 可选额外 provider，不替代默认随包引擎 |

- `THIRD-PARTY-NOTICES` 增加 RaTeX/Tectonic/字体；TeXLive 逐包 notices。
- RaTeX 库与专用数学字体的增量单列量测（原 ≤10MB 仅是该子组件预算，不含 Noto CJK/LOK/TeX，也不是完整包上限）。Noto CJK 的实际资源集合与字重另列清单，不能用该预算删去默认字体。
- 随包 TeX/bundle 目标 ≤300MB；预算不是删掉必选引擎的豁免，超限须量测、优化并报告。
- CI：公式黄金测试、原生互操作、包体和资源完整性检查；实际执行状态以任务报告为准。

---

## 14. 路线图与任务

任务编号以主计划为准；以下目录是目标边界，不是已创建的生产 crate。按主计划的依赖、文档门与决策冻结清单执行。

| 主计划任务 | 交付切片 | 验收 |
|---|---|---|
| NKO-002 | RaTeX core 与 Linux GTK standalone/NSH adapter 取证 | CJK/坏输入/主题/DPI；GTK 0.9 与 NSH 0.11 只作 Linux 结果分列，不外推；Windows/macOS native renderer ports 由 119 实现并按各 target 测试 |
| NKO-012 | Markdown 源封套 | BOM、换行、空白与 frontmatter 的分合；公式语料归 103，TeX 不走 Markdown 封套 |
| NKO-103 | MD/MDX 原生写作与公式 | 源码/渲染、输入/粘贴、插入/取消/撤销、保存/往返；未知 MDX 保源不执行 |
| NKO-107 | LaTeX 源码/项目会话 | 缺编译器仍可读写；不与公式弹窗混淆；选区/历史不串标签 |
| NKO-108 | TeX worker/provider、日志与预览 | 编译/取消/超时/隔离与最后有效预览；NKO-120 逐 OS 资格，无隔离不得执行 |
| NKO-304 | 首批 Slides 公式，原生对象优先 | 插入/修改/取消/撤销、放映、PPTX/ODP 真实编辑与重开；兼容图片须显式选择，单一写 owner |
| NKO-402 | 首批 DOC 公式，原生 OMML 优先 | DOCX/ODT 各自数学语义、双击编辑、撤销、目标应用重存回读；拒绝静默图片替代 |
| NKO-902 | OMML/ODF 数学互操作资格（DOC/Slides 分域） | 复用成熟转换路径，结构+实际编辑+损失矩阵，是 304/402 的前置，不再仅作后续实验 |

LaTeX 模式、默认随包编译引擎、首批 DOC/Slides 公式和 OMML 优先路线已确定；实现按依赖分步，全部必选门通过前不报告完整发行可用。

---

## 15. 风险与工程验证

| 风险 | 概率 | 影响 | 缓解 |
|---|---|---|---|
| RaTeX 0.1.x 成熟度 | 中 | 公式渲染差异/崩溃 | 黄金语料；错误降级；pin 版本 |
| KaTeX 语法差异 | 中 | 旧公式显示不同 | 迁移语料；差异表；源码保留 |
| Writer 数学语义/源丢失 | 高 | 无法重编辑或默默栅格化 | 原生对象/未知结构保留；拒绝有损转换；受保护恢复点；不自动新增侧车 |
| Tectonic bundle 体积 | 高 | 包体/分发 | 固定离线 profile、资源去重与量测；不能改为系统 TeX 必装 |
| TeX 编译安全 | 中 | 任意代码/文件 | 沙箱；无 shell escape；无网络；超时 |
| 公式编辑 UX | 中 | 用户不会写 LaTeX | 模板/常用符号/预览；后续可视化编辑 |
| Word 可编辑公式 | 高 | 互操作预期 | OMML 优先、902/402 支持构造与真实目标应用编辑回读，不以图片替代结论 |

**决策与技术状态**：[主计划 §11.2](NEKOFFICE-0.1-PLAN.md) 的 Q1–Q5 与平台基线已答复。当前余项是工程验证：原生数学映射/过滤器覆盖、provider 安全、离线 bundle profile 与实际包体、字体文件覆盖；失败报告具体差距，改变方向才重新取得产品决定，不把缺实现说成用户未答复。
