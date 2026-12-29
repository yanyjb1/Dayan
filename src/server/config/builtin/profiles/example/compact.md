<!--
  Dayan 上下文压缩指令示例（profiles/example/compact.md）
  ======================================================
  1. compact.md 的作用：
     当长程实验的对话历史增长到需要压缩（或主动触发 compact）时，模型会依据本文件里的指令，
     将早期对话折叠为一份结构化交接摘要，替换掉被压缩的历史区间，从而控制上下文长度、保留关键记忆与未决状态。

  2. 优先级与相关配置：
     - 优先级：当前 profile 的 `compact.md` > `config.yaml` 的 `config.server.request.compact.instructionFile` > 内置通用压缩指令。
     - 尾部保留：可在 `config.yaml` 中设置 `config.server.request.compact.retainTail`（单位：字符数，默认 0 表示压缩全部历史；
       大于 0 时，最近的若干完整消息块将原样保留不参与摘要）。
     - 体积校验：生成的摘要字符数必须严格小于被替换的历史区间，否则本次压缩会被拒绝并保留原上下文。

  3. 支持的变量：
     - `{{focus}}`：触发压缩时可选传入的“压缩侧重点”。
       如果传入了 focus，Dayan 会把 `{{focus}}` 替换为具体内容；
       如果未传入 focus，Dayan 会自动整行删掉包含 `{{focus}}` 的那一行。

  使用本模板时，请删除上方这段注释，保留并按实验需要调整下方的压缩指令正文。
-->

You MUST summarize the conversation above into a structured handoff summary so the participant can continue the simulation seamlessly.

IMPORTANT: If the conversation ends with an unanswered question or a pending action awaiting response, you MUST preserve it verbatim.

Focus for this compaction: {{focus}}

You MUST use this structure (omit sections that do not apply):

## Current State & Role Context
- [Key role identity, commitments, and current phase/round]

## Key Events & Decisions
- [Important facts, agreements, votes, or choices made so far]

## Open Questions & Pending Actions
- [Unresolved issues, pending messages, or immediate next steps]

## Critical Details
- [Exact numbers, names, IDs, or tool results that must not be lost]

Output ONLY the structured summary with no extra commentary. Keep it concise.
