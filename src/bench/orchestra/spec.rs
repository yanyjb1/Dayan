// Writes a self-contained test config tree, deterministic score, and `.orch.yml` for one bench tier.

use std::path::Path;

use anyhow::Result;

// The generated experiment: one category of `roles` workers, `max_rounds: 3`, model `mock:bench-utf8`.
pub(crate) fn orch_yaml(concurrency: usize, roles: usize) -> String {
    format!(
        "score: \"bench.score.yml\"\nmax_rounds: 3\nconcurrency: {concurrency}\nretries: 0\nroles:\n  worker:\n    profile: bench-plain\n    model: mock:bench-utf8\n    label: \"worker-{{{{index}}}}\"\n    count: {roles}\n"
    )
}

// Fixed three-round benchmark score: r0 say+wake+next_round, r1 say+wake+probe+next_round, r2 say+wake+stop.
pub(crate) fn score_yaml() -> &'static str {
    "\
参数: {}
角色:
  name: \"\"
  group: \"\"
  label: \"\"
  最新: \"\"
  动作:
    默认: {}
    重置: 推进回合
回合: {}
关系: {}
物: {}
模板:
  主提示:
    唱词: \"please respond\"
动作: {}
大纲:
  - 说:
      对象: all
      内容: \"round 0\"
  - 唤醒:
      对象: roles
      模板: 主提示
  - 推进回合: {}
  - 说:
      对象: all
      内容: \"round 1\"
  - 唤醒:
      对象: roles
      模板: 主提示
  - 探针:
      对象: roles
      话术: \"ping\"
      次数: 1
  - 推进回合: {}
  - 说:
      对象: all
      内容: \"round 2\"
  - 唤醒:
      对象: roles
      模板: 主提示
  - 结束: true
"
}

// Seed a bench config root: mock provider, no-tool `bench-plain` profile, and a default model.
pub(crate) fn write_config(cfg_dir: &Path, base_url: &str) -> Result<()> {
    let profile_dir = cfg_dir.join("profiles").join("bench-plain");
    std::fs::create_dir_all(&profile_dir)?;
    let models = format!(
        "providers:\n  mock:\n    baseUrl: {base_url}\n    protocol: openai-deepseek\n    apiKey: bench-key\n    models:\n      - id: bench-utf8\n        maxOutputTokens: 4096\n        contextWindow: 1000000\n"
    );
    let config = "config:\n  server:\n    api:\n      defaultModel: mock:bench-utf8\n";
    std::fs::write(cfg_dir.join("models.yaml"), models)?;
    std::fs::write(cfg_dir.join("config.yaml"), config)?;
    std::fs::write(
        profile_dir.join("system.md"),
        "You are benchmark worker {{index}}.\n",
    )?;
    Ok(())
}
