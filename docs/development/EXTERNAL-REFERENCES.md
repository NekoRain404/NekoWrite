# 外部参考代码与归档

> 2026-11-05。参考源码不再放在仓库内；它们不参与 workspace、测试收集、构建输入或发布包。

| 内容 | 位置 | 说明 |
| --- | --- | --- |
| Zed ACP / 编辑器参考 | `../NekoWite-references/zed-main/` | GPL-3.0-or-later 参考源码；只读参考，不复制进产品源码 |
| Desktop Pet 参考 | `../NekoWite-references/references/desktop-pet/` | MIT 参考实现；移植台账见 `docs/architecture/desktop-pet-port-ledger.md` |
| 旧 `.superpowers` 调研 | `../NekoWite-archive/2026-11-05/superpowers/` | 历史调研与报告，不是当前规范 |
| 旧 release 产物 | `../NekoWite-archive/2026-11-05/release/` | 0.99/1.0 时代的包与 sidecar，仅作历史归档 |
| 旧 gate 日志 | `../NekoWite-archive/2026-11-05/target-gate/` | 迁移前的门禁日志 |

规则：

- 这些目录在仓库之外，`git status` 不应看到它们；不要为了“方便”把参考源码复制回仓库。
- 参考源码的许可证仍按各自文件执行；NekoWite 根许可证是 MIT。
- 新的参考材料请放在 `../NekoWite-references/`，旧的发布/日志产物请放在 `../NekoWite-archive/<date>/`。
