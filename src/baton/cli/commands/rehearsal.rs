// `dayan rehearsal`: load, validate, auto-detect `# init from <orch>` if `--orch` is omitted, then run rehearsal.
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;

use crate::baton::cli::args::CliArgs;
use crate::baton::protocol::rehearsal::{run_rehearsal, RehearsalOpts};
use crate::baton::score::check::structural::check_score_full;
use crate::baton::score::loading::loader::load_score;

pub fn run(args: &CliArgs) -> Result<ExitCode> {
    let score = load_score(&args.path, &args.enabled)?;
    let (errors, _) = check_score_full(&score);
    if !errors.is_empty() {
        for err in &errors {
            eprintln!("error: {err}");
        }
        return Ok(ExitCode::FAILURE);
    }
    let orch_path = match &args.orch_path {
        Some(explicit) => Some(explicit.clone()),
        None => detect_init_orch(Path::new(&args.path)),
    };
    let opts = RehearsalOpts {
        roles: args.roles,
        rounds: args.rounds,
        seed: args.seed,
        max_steps: args.max_steps,
        params: args.params.clone(),
        script_path: args.script_path.clone(),
        orch_path,
        verbose: args.verbose,
    };
    run_rehearsal(&score, &opts)?;
    Ok(ExitCode::SUCCESS)
}

// Read leading `#` comment lines of `<file>.score.yml` for `# init from <rel_orch_path>`.
// If the referenced `.orch.yml` exists relative to the score file, return its resolved path.
fn detect_init_orch(score_path: &Path) -> Option<String> {
    let text = fs::read_to_string(score_path).ok()?;
    let base = score_path.parent().unwrap_or_else(|| Path::new("."));
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(comment) = trimmed.strip_prefix('#') else {
            break;
        };
        let body = comment.trim();
        let Some(rest) = body
            .strip_prefix("init from ")
            .or_else(|| body.strip_prefix("INIT FROM "))
        else {
            continue;
        };
        let rel = rest.trim().trim_matches(|c| c == '"' || c == '\'' || c == '`');
        if rel.is_empty() {
            continue;
        }
        let candidate = if Path::new(rel).is_absolute() {
            Path::new(rel).to_path_buf()
        } else {
            base.join(rel)
        };
        if candidate.is_file() {
            let resolved = candidate.to_string_lossy().into_owned();
            eprintln!("rehearsal: auto-detected --orch {resolved}");
            return Some(resolved);
        }
    }
    None
}
