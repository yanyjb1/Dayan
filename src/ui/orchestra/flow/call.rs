// Validate one typed score call against the branch's role table.

use std::collections::BTreeMap;

use anyhow::{Result, bail};

use crate::baton::machine::emit::CallVerb;

use super::super::spec;

// A dynamic probe request from the score: whom to ask, what to ask, and how many attempts each.
pub(crate) struct ProbeRequest {
    pub who: Vec<String>,
    pub ask: Vec<String>,
    pub times: usize,
}

pub(crate) enum ParsedCall {
    Say { to: String, text: String },
    Wake(BTreeMap<String, String>),
    NextRound,
    Probe(ProbeRequest),
    Stop,
    Retry { role: String },
}

pub(crate) fn validate_call(
    verb: CallVerb,
    roles: &BTreeMap<String, spec::RoleSpec>,
) -> Result<ParsedCall> {
    match verb {
        CallVerb::Say { to, text } => {
            if to != "all" && !roles.contains_key(&to) {
                bail!("invalid `say`: unknown target role `{to}`");
            }
            Ok(ParsedCall::Say { to, text })
        }
        CallVerb::Wake(map) => {
            for role in map.keys() {
                if !roles.contains_key(role) {
                    bail!("invalid `wake`: unknown role `{role}`");
                }
            }
            Ok(ParsedCall::Wake(map))
        }
        CallVerb::NextRound => Ok(ParsedCall::NextRound),
        CallVerb::Probe { who, ask, times } => {
            if who.is_empty() {
                bail!("invalid `probe`: `who` cannot be empty");
            }
            for name in &who {
                if !roles.contains_key(name) {
                    bail!("invalid `probe`: unknown role `{name}`");
                }
            }
            if ask.is_empty() {
                bail!("invalid `probe`: `ask` cannot be empty");
            }
            if times == 0 {
                bail!("invalid `probe`: `times` must be at least 1");
            }
            Ok(ParsedCall::Probe(ProbeRequest { who, ask, times }))
        }
        CallVerb::Retry { role } => match roles.get(&role) {
            Some(spec) if !spec.human => Ok(ParsedCall::Retry { role }),
            Some(_) => bail!("invalid `retry`: role `{role}` is human, cannot retry"),
            None => bail!("invalid `retry`: unknown role `{role}`"),
        },
        CallVerb::Stop => Ok(ParsedCall::Stop),
    }
}

// Fold the inbox backlog and this wake prompt into each role's one user message.
pub(crate) fn build_wake_turns(
    inboxes: &mut BTreeMap<String, Vec<String>>,
    wake: BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut turns = BTreeMap::new();
    for (role, prompt) in wake {
        let mut parts = inboxes
            .get_mut(&role)
            .map(std::mem::take)
            .unwrap_or_default();
        if !prompt.is_empty() {
            parts.push(prompt);
        }
        turns.insert(role, parts.join("\n"));
    }
    turns
}
