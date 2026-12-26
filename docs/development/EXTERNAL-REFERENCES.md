# 外部参考代码与归档

> 历史归档基线：2026-11-05。2026-12-21 用户为 NekoOffice 明确要求参考源码 clone 到本地，新增仓库内 `references/nekooffice/` 作为例外；旧归档不搬动。所有参考副本仍不参与 workspace、测试收集、构建输入或发布包。

| 内容 | 位置 | 说明 |
| --- | --- | --- |
| 旧 Zed 源码归档 | `../NekoWite-references/zed-main/` | 无 `.git` 的历史快照；不改动、不冒称可追踪 Git clone；新 ACP 参考见下文 |
| Desktop Pet 参考 | `../NekoWite-references/references/desktop-pet/` | MIT 参考实现；移植台账见 `docs/architecture/desktop-pet-port-ledger.md` |
| 旧 `.superpowers` 调研 | `../NekoWite-archive/2026-11-05/superpowers/` | 历史调研与报告，不是当前规范 |
| 旧 release 产物 | `../NekoWite-archive/2026-11-05/release/` | 0.99/1.0 时代的包与 sidecar，仅作历史归档 |
| 旧 gate 日志 | `../NekoWite-archive/2026-11-05/target-gate/` | 迁移前的门禁日志 |

规则：

- 历史归档继续留在原位置，不为本轮工作迁移、清理或覆盖。
- NekoOffice 指定上游放在仓库内 `references/nekooffice/`，由已有 `/references/` 忽略规则排除；每个 clone 保留 `.git`、固定 commit，禁止把嵌套仓库意外加入外层提交。
- 参考源码不等于生产依赖或已并入代码。选入模块、薄适配/整体迁移、必要补丁、测试和升级规则另记台账；不直接引用研究目录为构建输入。

## NekoOffice 本地参考（2026-12-21）

| 内容 | 位置 | 完整源码快照 |
|---|---|---|
| Wordcraft | `references/nekooffice/wordcraft/` | DOC 模型/格式/命令/分页/测试 |
| Gridcraft | `references/nekooffice/gridcraft/` | 表格模型/公式/选区/渲染/格式/测试 |
| Deckcraft | `references/nekooffice/deckcraft/` | 演示模型/布局/渲染/动画/格式/测试 |
| craft-libs | `references/nekooffice/craft-libs/` | 共享格式/模型库；另外保留三个消费方固定 rev 的本地参考 refs |
| ElyOffice | `references/nekooffice/elyoffice/` | 原生办公、LOK worker/IPC/恢复 |
| LibreOffice | `references/nekooffice/libreoffice-core/` | 全部 core 源码及 dictionaries/helpcontent2/translations 三个固定子模块；无 sparse/partial |
| Zed ACP | `references/nekooffice/zed/` | ACP thread/tools/servers、能力与原生 Agent UI；非旧无 Git 归档 |
| Texpile | `references/nekooffice/texpile/` | 用户 2026-12-25 指定参考；Electron/pnpm、源码与可视化层、热引擎预览、原生 `.tex` 保持权威；AGPL-3.0，仅研究思路不复制代码 |
| TeXWerk | `references/nekooffice/texwerk/` | 用户 2026-12-25 指定参考；TS/Node、CodeMirror/PDF.js、编译日志/预览/环境补全/SyncTeX、bwrap；MIT，仅研究思路不复制代码 |
| InkLet | `references/nekooffice/inklet/` | 用户 2026-12-25 指定参考；Tauri 2、Markdown + LaTeX 数学/导出/表格/主题/工作区 UX；GPL-3.0，仅研究思路不复制代码 |

各项目的来源 URL、完整 SHA、依赖 pin 与并入边界集中登记在 [交互与并入规范 §2](NEKOFFICE-INTERACTION-AND-INTEGRATION.md)。七份均为完整源码工作树、浅 Git 历史，保留 `.git`；不是只下载 README。LibreOffice 构建时另行下载的第三方包不在“已克隆源码”声明之内；本轮未安装、编译或运行上游。

WPS/Microsoft Office 以公开官方帮助和交互/格式对照为参考，无公开产品源码可 clone，不寻找非官方源码镜像。

另有 6 个 Agent 文件桥接对照 clone：`pandoc/`、`markitdown/`、`docling/`、`python-docx/`、`open-xml-sdk/`、`excel-mcp-server/`，同在 `references/nekooffice/`。它们未选为产品依赖；取证 SHA 和用途见 [交互与并入规范 §2.2](NEKOFFICE-INTERACTION-AND-INTEGRATION.md)。合计 13 个顶层 Git 仓库，LibreOffice 另有 3 个固定子模块；约 5.9G。openpyxl 目前只查官方文档，未 clone、未安装 Hg，不用非官方镜像冒充。


2026-12-25 新 clone 取证 commit：Texpile `c64d988049c06f7864349c60a008d4fa323ee861`；TeXWerk `99a432ad8ab8eff248f618ec6a6c6f511043d2bb`；InkLet `c9d8f127f81393113117d1c6a45cabd4d67bb84c`。三者均保留 `.git`、浅历史、位于 `references/nekooffice/` 忽略范围；不是产品依赖、未编译或运行，用户要求由子代理分析其实现以参考 UX/架构。
更新不等于集成。每个活跃开发周和并入/发布冻结前按[差异台账与维护步骤](NEKOFFICE-INTERACTION-AND-INTEGRATION.md) §2.3 检查全部上游（含 Zed）；2026-12-21 已快进 ElyOffice、Gridcraft、LibreOffice core，Zed 无变化。保留取证 refs 与消费方 pin，产品依赖另审。

2026-12-25 本地参考 Git 快进（仅参考 clone，不是产品依赖；旧取证 commit 仍按历史记录保留，不做静默替换）：craft-libs `05318ebacf84b129d06c6c0eef35dc69b5578032`、deckcraft `cf4aeb02a34afd3d2a900f551ec5d454497c9920`、docling `078f9e9f61ea2280d8aa96be6eb82f83ed95a52e`、elyoffice `214afa98c4f02fed8c73d289b76b22f3737634a2`、excel-mcp-server `35a85dc75a538f562a6440fae9e50d0a14ad53af`、gridcraft `04a1d839658321eb0aececfcdccc437fe0491cec`、libreoffice-core `d3fedb24534ac54b7888427ffced29b9bd330eb1`、pandoc `e83b819e210a4a2993a279f66d33de5454604f88`、wordcraft `03aa92e062aef3b340476a6aca43a7f24d775e37`、zed `653d9b9fb1201edc55902db5996e190e260f720c`；texpile/texwerk/inklet/markitdown/open-xml-sdk/python-docx 当时已是最新。旧引用的 LibreOffice 样本 commit 6f8af509 与既有证据不追溯改写。注意 wordcraft `03aa92e` 的 `Cargo.toml` 固定的是较早的 craft-libs `c09cc994ba803972cbf7ae7f0c911035a6f43ce4`（已 fetch 进本地 clone 并另存 `refs/nekooffice-pins/wordcraft-2026-12-25`），与 craft-libs `main` `05318eb` 不同；Gridcraft/Deckcraft 的 `Cargo.toml` 则分别固定到既有 pin ref。NKO-008 取舍前必须选定消费方固定 rev，不能把参考 clone HEAD 当产品依赖。
