use std::path::Path;

use anyhow::{Context as _, bail};
use serde_json::json;

use super::super::notice::{ConfigNotice, warn_args};
use super::super::paths::{self, ConfigPaths};
use super::discover::collect;
use super::types::ResolvedProfile;

// Built-in compaction fallback used only when neither the profile nor `config.yaml` provides one.
const FALLBACK_COMPACT_INSTRUCTION: &str = "\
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

Output ONLY the structured summary with no extra commentary. Keep it concise.";

pub fn resolve(
    paths: &ConfigPaths,
    name: &str,
    compact_file: Option<&Path>,
    notices: &mut Vec<ConfigNotice>,
) -> anyhow::Result<ResolvedProfile> {
    let (found, unusable) = collect(paths, notices);
    if unusable.contains(name) {
        bail!("profile `{name}` has more than one directory in one root");
    }
    if let Some((_, dir)) = found.get(name) {
        return load_dir(dir, compact_file, notices);
    }
    let available: Vec<&str> = found.keys().map(String::as_str).collect();
    if available.is_empty() {
        bail!(
            "unknown profile: `{name}`. No local profiles found under `.dayan/profiles/`, `profiles/`, or `.mypi/profiles/`. Run `dayan setup` to create an example profile."
        );
    }
    bail!(
        "unknown profile: `{name}`. Available: {}",
        available.join(", ")
    );
}

pub fn resolve_compact(configured: Option<&Path>, notices: &mut Vec<ConfigNotice>) -> String {
    instruction(None, configured, notices)
}

fn load_dir(
    dir: &Path,
    compact_file: Option<&Path>,
    notices: &mut Vec<ConfigNotice>,
) -> anyhow::Result<ResolvedProfile> {
    let system_path = dir.join(paths::SYSTEM_FILE);
    let system = std::fs::read_to_string(&system_path)
        .with_context(|| format!("failed to read {}", system_path.display()))?;
    let own = dir.join(paths::COMPACT_FILE);
    let compact = own.is_file().then_some(own);
    Ok(ResolvedProfile {
        system,
        compact_instruction: instruction(compact.as_deref(), compact_file, notices),
    })
}

/// Compaction instruction priority: profile's `compact.md` > `config.yaml` `instructionFile` > built-in fallback.
fn instruction(
    profile: Option<&Path>,
    configured: Option<&Path>,
    notices: &mut Vec<ConfigNotice>,
) -> String {
    if let Some(path) = profile {
        match std::fs::read_to_string(path) {
            Ok(text) => return text,
            Err(e) => notices.push(warn_args(
                "profile.compactInstruction",
                &path.display().to_string(),
                "config_instruction_unreadable",
                "fallback",
                json!({"detail": e.to_string()}),
            )),
        }
    }
    if let Some(path) = configured {
        match std::fs::read_to_string(path) {
            Ok(text) => return text,
            Err(e) => notices.push(warn_args(
                "config.server.request.compact.instructionFile",
                &path.display().to_string(),
                "config_instruction_unreadable",
                "fallback",
                json!({"detail": e.to_string()}),
            )),
        }
    }
    FALLBACK_COMPACT_INSTRUCTION.to_string()
}
