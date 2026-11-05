# NekoWite 0.1.0 开发目标（2026-11-05）

> 本文把 2026-11-05 这一轮确定的方向收敛成可执行的目标与验收口径。
> 当前开发版本：**0.1.0-1**。单一 `main` 分支，无功能分支。
> 与旧文档冲突时以本文和代码为准；`docs/HANDOVER.md` 的“开发已停止”与
> `AGENTS.md` 的“仅 Linux”属于上一阶段的状态，本文覆盖这两点。

## 北极星

**在不牺牲数据可靠性的前提下，把 NekoWite 做成轻量、省电、可移植、ACP 优先的本地知识库；
编辑器体验向 VS Code 看齐，但只保留适合写作的部分。**

## 目标

| # | Goal | 具体内容 | 优先级 | 验收标准 |
| --- | --- | --- | --- | --- |
| **G1** | 文件预览与编辑 | 点击 vault 内任意非 Markdown 文件打开预览浮层；图片、PDF、视频、音频、纯文本、HTML；文本/HTML 可编辑并保存；关闭时未保存修改要确认 | **P0** | 图片/PDF/媒体真实渲染；HTML 沙箱预览；文本/HTML 编辑保存；外部改动不被静默覆盖；组件与集成测试通过 |
| **G2** | 性能与资源消耗 | 附件库目录/stat 并发化；缩略图 URL 有界解析；PDF 只渲染当前页、卸载即释放 worker；重依赖全部懒加载；窗口隐藏时暂停动画/桌宠帧循环 | **P0** | `pnpm perf` 不回归；启动包不含 pdfjs/CodeMirror；隐藏窗口无持续动画；PDF 关闭后 worker 终止；有测试钉住并发上限 |
| **G3** | 代码与包体规范 | 业务文件 ≤600 行、测试 ≤800 行；注释解释 why；新增依赖必须走懒加载；不引入裸 hex；`typecheck/lint/test/build` 全绿 | **P0** | 门禁通过；构建产物中预览代码在独立 chunk；无新增 lint 警告 |
| **G4** | 移除内嵌 OpenCode | 删除 `externalBin`、sidecar 下载/校验、full 打包分支、build.rs sidecar 检查、默认 bundled 注册；只保留“用户安装的 ACP 引擎 + 自带 AI”。**自带 AI（provider API）保留，不在本次移除范围** | **P0** | 发布包不含 `opencode`，且不再有 full/ACP 双版本；空 registry 可启动并给出可操作提示；ACP 安装/扫描/启动/停止/权限全链路可用；设置 → AI 仍可配置和使用 |
| **G5** | ACP 接入优化 | 空 registry、发现失败、启动超时、会话/权限/技能/更新策略在无内置引擎时仍然完整；错误可行动 | **P1** | 不安装任何引擎时应用正常启动；安装一个 ACP 后能扫描、启动、开会话、拒绝/允许权限；Rust 与 e2e 有覆盖 |
| **G6** | 跨平台支持 | 代码可移植：路径/分隔符/盘符/大小写不敏感；平台 API 抽象；`#[cfg]` 拆分 Linux-only 模块；Windows 用 mingw 交叉编译 + Wine 冒烟 | **P1** | Linux 保持全绿；Windows 便携包能启动并完成打开 vault/编辑/保存；跨平台路径测试覆盖；macOS 暂不作为本轮目标 |
| **G7** | VS Code 式编辑器增强 | 从审计清单中选 3–5 个高价值项（候选：面包屑、转到行、多光标/列选择、命令面板最近使用、快捷键面板、粘性标题、文件树多选） | **P1** | 每项都有用户可见入口、快捷键、测试和真机验收；不做 minimap/终端/代码折叠等不适合写作的功能 |
| **G8** | 版本与发布纪律 | 统一版本号（4 个文件 + CHANGELOG + tag）；所有包从同一提交构建；SHA-256 记录；取消 full/ACP 双版本叙事 | **P2** | `git status` 干净、tag/产物/版本一一对应；发布说明不再提内置 OpenCode |
| **G0** | 质量门禁 | `scripts/gate.sh`、Rust 全套、三个仪器、脚本套件、WebKit 探针、e2e | **贯穿** | 每个 Goal 合入前跑对应子集；最终全量门禁退出 0 |

## 执行顺序

1. **G1 + G2 + G3**：先把预览和性能做完并过门禁。
2. **G4 + G5**：移除内嵌 OpenCode，同时把 ACP 的空 registry/错误路径补齐；这两项会动打包、Rust registry 和文档，必须一起做。
3. **G6**：跨平台。先做路径/API/`cfg` 与 Windows mingw 编译，再做 Wine 冒烟；macOS 暂不做。
4. **G7**：VS Code 增强。等审计清单出来后选 3–5 项，不一次铺开。
5. **G8**：版本与发布，等代码稳定后统一改。

## 已确定的决策

- **版本**：`0.1.0-1`（合法 semver，预发布标识为 `1`）。四个版本文件与 `CHANGELOG.md` 已对齐。
- **智能体**：不再内嵌 OpenCode，也不再发布任何带 OpenCode 的版本。保留两类独立入口：用户自己安装的 ACP 引擎、应用自带 AI（provider API）；后者不随本次移除而改变。
- **平台**：Linux 仍是主要验证目标；Windows 先做到“代码可移植 + mingw 编译 + Wine 冒烟”，暂不做 macOS。
- **包体**：pdfjs、CodeMirror 语言包、预览浮层都必须是懒加载，不进入启动 chunk。
- **数据安全**：预览编辑保存必须带 expected-content 检查；关闭未保存修改必须确认；不引入静默覆盖路径。

## 当前状态（2026-11-05）

- 预览核心已落地：`services/file-preview.ts`、`stores/file-preview.ts`、`services/bounded-pool.ts`、`FilePreviewPane.vue`、AppShell/App/FileTree 接线；附件库并发与附件面板预览入口已改。
- Rust `asset://` 白名单已扩展到 PDF/视频/音频，并补了正向/反向测试。
- 33 个聚焦测试（预览类型、store、有界并发、附件库）已通过。
- 并行进行中：PDF 预览、图片/媒体/文本/HTML 组件、HTML/文本编辑器、窗口隐藏省电、跨平台审计、OpenCode 移除审计、VS Code 能力审计。
- 尚未执行：全量 `gate.sh`、Rust 全量测试、构建包体检查、OpenCode 移除实现。
- 仓库整理：参考代码已移到 `../NekoWite-references/`，旧 release/日志归档到 `../NekoWite-archive/2026-11-05/`；详见 `docs/development/EXTERNAL-REFERENCES.md`。`target/` 与一次性探针目录已清理。

## 文档维护

- 本文是 0.1.0 阶段的目标基线；完成的 Goal 在表中标记，不删除历史。
- OpenCode 移除与跨平台方向确定后，需要同步更新 `README.md`、`docs/RELEASING.md`、`docs/USER-GUIDE.md`、`docs/SECURITY.md`、`docs/PRIVACY.md` 中与“完全版/ACP 版/仅 Linux”相关的表述。
