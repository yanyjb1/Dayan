<!--
  Dayan Profile 示例模板（profiles/example/system.md）
  ====================================================
  1. Profile 目录结构（每个子目录就是一个 profile，嵌套目录用 `.` 拼接名称，例如 `profiles/group/alice` -> `group.alice`）：
     - `system.md`  （必填）该角色的系统提示词正文。
     - `compact.md` （可选）该角色触发上下文压缩时的指令；若不提供，则回退到 `config.yaml` 中的
                            `config.server.request.compact.instructionFile`，再回退到内置通用压缩指令。
     注意：Dayan 会从当前目录查找 profile，优先级为 `.dayan/profiles/` > `./profiles/` > `.mypi/profiles/`。
     若 `.dayan` 与 `.mypi` 存在同名 profile，优先使用 `.dayan` 并在启动/解析时输出警告。

  2. system.md 支持的变量传入机制（单遍 `{{key}}` 替换）：
     - 在 `.orch.yml` 角色定义里通过 `vars:` 传入任意键值，例如：
         roles:
           alice:
             profile: example
             vars:
               role_title: "经济学家"
               stance: "偏好保守策略"
       此时系统提示词中的 `{{role_title}}`、`{{stance}}` 会被原样替换；未在 `vars` 中提供的 `{{...}}` 会保留原样。
     - 当角色使用 `count: N` 批量复制时，Dayan 会自动注入两个内置变量：
         `{{name}}`  展开后的角色名（如 `worker_0`）
         `{{index}}` 从 0 开始的序号（如 `0`、`1`、`2`）
     - 当角色通过 `from: data.csv` 批量导入时，CSV 的每一列列名都会自动成为可替换的 `{{列名}}` 变量。

  使用本模板时，请删除上方这段注释，直接保留/改写下方的系统提示词正文。
-->

你是本次多智能体研究实验中的参与者（代号：{{name}}，身份：{{role_title}}）。

你的核心立场与行为准则：
- {{stance}}
- 请严格依据当前收到的上下文与信息作答，保持角色一致性，回答清晰直接。
