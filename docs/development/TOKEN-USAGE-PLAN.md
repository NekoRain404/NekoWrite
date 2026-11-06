# Token 用量记录：可行性评估（2026-11-05）

## 结论

**好做，但比“加一个设置页”多一步：先统一记账，再做展示。** 只统计聊天用量是半天量级；
覆盖 Tab 续写、选区改写、翻译、插件 AI 和聊天全部入口，并做出趋势/模型占比，是 **1–2 天**
的 M 级任务。不需要新增网络请求、后端服务或第三方依赖。

## 现有基础

- 所有 AI completion 都走 `apps/desktop/src/features/ai/services/ai-chat.ts` 的
  `startChatCompletion`；它已经解析 `ai-done` 里的 `prompt_tokens`/`completion_tokens`/
  `total_tokens`，并用 `usageTotal()` 处理“服务商只报部分字段”的情况。
- 聊天面板已经把每条回答的 `usageTotal` 存进消息（`features/chat/types.ts`、
  `chat-session-storage.ts`），并显示“本次消耗 N tokens”。
- 缺口：Tab 续写、选区改写/润色/翻译、插件 AI 的 `onDone` 没有持久化 usage；没有记录
  请求时的 provider/model；没有跨会话的聚合。

## 建议实现

1. **记账层** `apps/desktop/src/services/ai-usage.ts`
   - `recordAiUsage({ at, provider, model, promptTokens, completionTokens, totalTokens, source })`。
   - 只保存**按天 + provider/model** 的聚合（`{date, provider, model, requests, prompt, completion, total, unknown}`），
     不保存每次请求的正文或提示词；默认保留 365 天，超出裁剪。
   - 用 `createDomainPersister` + `persistence` 存 localStorage，带版本号和迁移；损坏时回退空账本。
   - `snapshot()` 返回总用量、最近 30 天按天序列、按模型/服务商占比、未知 usage 请求数。
2. **接线**：在 `startChatCompletion` 的 `onDone` 里调用 `recordAiUsage`，用 `config.provider`、
   `config.model` 和调用方传入的 `source`（`chat` / `ghost` / `edit` / `plugin`）。`usage` 为
   `null` 时增加 `unknown` 计数，绝不记成 0。
3. **设置页**：新增“用量”页（top-level `SettingsSectionId`），或先作为 AI 页的一个子区块。
   - 总计：请求数、输入/输出/总 tokens、未知用量的请求数；
   - 趋势：最近 30 天柱状/折线（纯 CSS/SVG，不引图表库）；
   - 占比：按 provider/model 的 token 占比与请求数；
   - 清空记录（二次确认），不进入历史版本/回收站。
4. **测试**：纯函数聚合（按天/模型、未知值、边界日、365 天裁剪）、`startChatCompletion`
   的 onDone 记账、设置页空状态/有数据/清空确认、i18n 六语言 key 覆盖。

## 风险与边界

- **服务商不一定报 usage**：OpenAI 兼容端点只在流末尾且请求带 `stream_options.include_usage`
  时给；Anthropic 分两段给；Gemini 给 `usageMetadata`。缺字段必须显示“未知”，不能补 0。
- **localStorage 容量**：只存聚合，不存逐请求明细；365 天 × 少量模型的可控大小。
- **隐私**：账本只在本机，不含正文/提示词/密钥；清空是本地删除。
- **跨设备**：不做同步；与现有“AI Key 不离开本机”的边界一致。

## 建议顺序

1. 先做记账层 + 设置页只读展示（聊天 + 全部 `startChatCompletion` 调用）。
2. 再做清空、按 provider/model 的占比与 30 天趋势。
3. 最后考虑成本估算（需要维护各服务商价格表，且价格会变；不应默认展示）。
