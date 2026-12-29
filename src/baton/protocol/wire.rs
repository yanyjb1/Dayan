// In-process score runner and structured log encoder (no stdio/JSONL wire protocol).
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use crate::baton::machine::advance::{advance, drain};
use crate::baton::machine::emit::{Call, CallVerb, LogData};
use crate::baton::machine::exec::block::BlockTable;
use crate::baton::machine::settle::handle_result;
use crate::baton::machine::state::checkpoint::{init_checkpoint, Checkpoint, PendingWake};
use crate::baton::machine::state::types::RoleInfo;
use crate::baton::score::check::structural::check_score_full;
use crate::baton::score::loading::loader::load_score;
use crate::baton::score::schema::Score;

// What the machine yields next: a suspension call or a stateless log payload.
pub enum Outcome {
    Call(Call),
    Log(Value),
}

// In-process deterministic score runner driven directly by orchestra without subprocesses or JSONL.
pub struct Runner {
    score: Score,
    blocks: BlockTable,
    cp: Option<Checkpoint>,
}

impl Runner {
    pub fn open(path: &Path, enabled: &[String]) -> Result<Self> {
        let path_str = path.to_string_lossy();
        let score = load_score(&path_str, enabled)?;
        let (errors, _) = check_score_full(&score);
        if !errors.is_empty() {
            bail!(
                "score validation failed for `{}`:\n{}",
                path.display(),
                errors.join("\n")
            );
        }
        let blocks = BlockTable::from_score(&score);
        Ok(Self {
            score,
            blocks,
            cp: None,
        })
    }

    pub fn load(&mut self, raw: &Value) -> Result<()> {
        if raw.is_null() {
            return Ok(());
        }
        let state: Checkpoint =
            serde_json::from_value(raw.clone()).context("deserializing score checkpoint state")?;
        self.cp = Some(state);
        Ok(())
    }

    pub fn start(
        &mut self,
        round: usize,
        roles: &[RoleInfo],
        params: BTreeMap<String, Value>,
    ) -> Result<()> {
        self.cp = Some(init_checkpoint(&self.score, round, roles, params));
        Ok(())
    }

    pub fn apply_result(&mut self, call: &str, round: usize, result: &Value) -> Result<()> {
        let state = self
            .cp
            .as_mut()
            .context("received `result` before start/load")?;
        state.round = round;
        let pending_wake = if call == "wake" {
            state
                .pending_wake
                .take()
                .context("received `wake` result with no pending_wake")?
        } else {
            PendingWake {
                roles: Vec::new(),
                action_order: Vec::new(),
            }
        };
        let pending_retry = if call == "retry" {
            Some(
                state
                    .pending_retry
                    .take()
                    .context("received `retry` result with no pending_retry")?,
            )
        } else {
            None
        };
        handle_result(
            &self.score,
            state,
            call,
            pending_wake,
            pending_retry,
            Some(result),
        )
    }

    // Pump until the next suspension call, collecting all intermediate stateless logs in order.
    pub fn step(&mut self) -> Result<(Vec<Value>, CallVerb)> {
        let state = self
            .cp
            .as_mut()
            .context("score runner has no active state")?;
        let mut logs = Vec::new();
        loop {
            match pump(&self.score, &self.blocks, state)? {
                Outcome::Log(data) => logs.push(data),
                Outcome::Call(call) => return Ok((logs, call.verb)),
            }
        }
    }

    pub fn state_json(&self) -> Result<Value> {
        match &self.cp {
            Some(cp) => serde_json::to_value(cp).context("serializing score checkpoint state"),
            None => Ok(Value::Null),
        }
    }
}

// Serialize one typed log event into its structured JSON payload.
pub fn log_to_json(data: &LogData) -> Value {
    match data {
        LogData::Relation {
            round,
            relation,
            op,
            from,
            to,
        } => json!({
            "type": "relation",
            "round": round,
            "relation": relation,
            "op": op,
            "from": from,
            "to": to,
        }),
        LogData::Action {
            round,
            actor,
            kind,
            slots,
        } => {
            json!({ "type": "action", "round": round, "actor": actor, "kind": kind, "slots": slots })
        }
        LogData::Unmatched { round, items } => {
            json!({ "type": "unmatched", "round": round, "items": items })
        }
        LogData::MissingRequired { round, items } => {
            json!({ "type": "missing_required", "round": round, "items": items })
        }
        LogData::RetryError { round, role, error } => {
            json!({ "type": "retry_error", "round": round, "role": role, "error": error })
        }
        LogData::WakeSkipped { round, reason } => {
            json!({ "type": "wake_skipped", "round": round, "reason": reason })
        }
        LogData::SaySkipped { round, to, reason } => {
            json!({ "type": "say_skipped", "round": round, "to": to, "reason": reason })
        }
        LogData::Record(data) => data.clone(),
    }
}

// Pump the machine from `cp` until it yields a call or a log to surface.
pub fn pump(score: &Score, blocks: &BlockTable, cp: &mut Checkpoint) -> Result<Outcome> {
    if let Some(log) = drain(cp) {
        return Ok(Outcome::Log(log_to_json(&log)));
    }
    loop {
        let out = advance(score, blocks, cp)?;
        match (out.call, out.emit) {
            (Some(call), _) => return Ok(Outcome::Call(call)),
            (None, Some(log)) => return Ok(Outcome::Log(log_to_json(&log))),
            (None, None) => {
                if let Some(log) = drain(cp) {
                    return Ok(Outcome::Log(log_to_json(&log)));
                }
            }
        }
    }
}
