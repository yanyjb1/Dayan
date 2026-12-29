// In-process deterministic score engine wrapper (replaces external JSONL judge subprocess).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::baton::machine::emit::CallVerb;
use crate::baton::machine::state::types::RoleInfo;
use crate::baton::protocol::wire::Runner;

// Parsed `score:` line from `.orch.yml`: `<path.score.yml> [--enable <plugin>]...`.
#[derive(Debug, Clone)]
pub(crate) struct ScoreSpec {
    pub path: PathBuf,
    pub enabled: Vec<String>,
}

pub(crate) fn parse_score_spec(raw: &str, base_dir: &Path) -> Result<ScoreSpec> {
    let tokens = split_tokens(raw)?;
    let Some(first) = tokens.first() else {
        bail!("`score` cannot be empty");
    };
    if first.starts_with('-') {
        bail!("`score` must start with a score file path, got `{first}`");
    }
    let path = if Path::new(first).is_absolute() {
        PathBuf::from(first)
    } else {
        base_dir.join(first)
    };
    let mut enabled = Vec::new();
    let mut i = 1;
    while i < tokens.len() {
        match tokens[i].as_str() {
            "--enable" => {
                let Some(val) = tokens.get(i + 1) else {
                    bail!("`score`: `--enable` requires a plugin name");
                };
                enabled.extend(
                    val.split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from),
                );
                i += 2;
            }
            other => bail!("`score`: unknown option `{other}` (only `--enable <plugin>` is supported)"),
        }
    }
    Ok(ScoreSpec { path, enabled })
}

fn split_tokens(raw: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(c),
        }
    }
    if let Some(q) = quote {
        bail!("unclosed quote `{q}` in `score` value");
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

pub(crate) struct ScoreEngine {
    runner: Runner,
}

impl ScoreEngine {
    pub(crate) fn open(raw_spec: &str, base_dir: &Path) -> Result<Self> {
        let parsed = parse_score_spec(raw_spec, base_dir)?;
        let runner = Runner::open(&parsed.path, &parsed.enabled)
            .with_context(|| format!("failed to open score `{}`", parsed.path.display()))?;
        Ok(Self { runner })
    }

    pub(crate) fn load(&mut self, state: &Value) -> Result<()> {
        self.runner.load(state)
    }

    pub(crate) fn start(
        &mut self,
        round: usize,
        roles: &[RoleInfo],
        params: BTreeMap<String, Value>,
    ) -> Result<()> {
        self.runner.start(round, roles, params)
    }

    pub(crate) fn apply_result(&mut self, call: &str, round: usize, result: &Value) -> Result<()> {
        self.runner.apply_result(call, round, result)
    }

    pub(crate) fn step(&mut self) -> Result<(Vec<Value>, CallVerb)> {
        self.runner.step()
    }

    pub(crate) fn state_json(&self) -> Result<Value> {
        self.runner.state_json()
    }
}
