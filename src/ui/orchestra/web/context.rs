// Single-role full context fetcher: resolves a role's backing session from `checkpoint.json`
// and queries `meta`, `init`, `blocks`, and `usage` over IPC.

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Value, json};

use crate::ipc::contract::Frame;
use crate::ipc::endpoint::Endpoint;
use crate::ui::session::Session;

use super::super::checkpoint::Checkpoint;

const DEFAULT_TURN_LIMIT: usize = 24;
const MAX_TURN_LIMIT: usize = 100;

pub(super) fn fetch_role_context(
    endpoint: &Endpoint,
    out_dir: &Path,
    branch: &str,
    raw_role: &str,
    before_turn: Option<usize>,
    limit: Option<usize>,
) -> Value {
    let role = percent_decode(raw_role);
    let role = role.as_str();
    let limit = limit.unwrap_or(DEFAULT_TURN_LIMIT).clamp(1, MAX_TURN_LIMIT);
    let branch_dir = out_dir.join(branch);
    let cp = match Checkpoint::load(&branch_dir) {
        Ok(Some(cp)) => cp,
        Ok(None) => {
            return json!({
                "available": false,
                "reason": "not_started",
                "branch": branch,
                "role": role,
            });
        }
        Err(err) => {
            return json!({
                "available": false,
                "reason": "checkpoint_error",
                "error": format!("{err:#}"),
                "branch": branch,
                "role": role,
            });
        }
    };

    let Some(&session_id) = cp.sessions.get(role) else {
        return json!({
            "available": false,
            "reason": "no_session",
            "branch": branch,
            "role": role,
        });
    };

    let Ok(session) = Session::open(endpoint.clone(), None) else {
        return json!({
            "available": false,
            "reason": "ipc_unavailable",
            "branch": branch,
            "role": role,
        });
    };

    let payload = load_from_session(&session, branch, role, session_id, before_turn, limit);
    session.close();
    session.hang_up();
    payload
}

fn load_from_session(
    session: &Session,
    branch: &str,
    role: &str,
    session_id: i64,
    before_turn: Option<usize>,
    limit: usize,
) -> Value {
    let meta = ask(session, "meta", json!({ "session": session_id })).unwrap_or(Value::Null);
    let Some(init) = ask(session, "init", json!({ "session": session_id })) else {
        return json!({
            "available": false,
            "reason": "init_failed",
            "branch": branch,
            "role": role,
            "session_id": session_id,
        });
    };
    let usage = ask(session, "usage", json!({ "session": session_id })).unwrap_or(Value::Null);

    let mut block_map: HashMap<i64, Value> = HashMap::new();
    if let Some(arr) = init["blocks"].as_array() {
        for blk in arr {
            if let Some(id) = blk["id"].as_i64() {
                block_map.insert(id, blk.clone());
            }
        }
    }

    let structure = init["structure"].as_array().cloned().unwrap_or_default();
    let total_turns = structure.len();
    let end = before_turn.unwrap_or(total_turns).min(total_turns);
    let start = end.saturating_sub(limit);
    let slice = &structure[start..end];

    let mut missing_ranges: Vec<[i64; 2]> = Vec::new();
    for entry in slice {
        if let Some(ranges) = entry["ranges"].as_array() {
            for pair in ranges {
                if let (Some(lo), Some(hi)) = (
                    pair.get(0).and_then(Value::as_i64),
                    pair.get(1).and_then(Value::as_i64),
                ) && (lo..=hi).any(|id| !block_map.contains_key(&id))
                {
                    missing_ranges.push([lo, hi]);
                }
            }
        }
    }

    if !missing_ranges.is_empty()
        && let Some(fetched) = ask(
            session,
            "blocks",
            json!({ "session": session_id, "ranges": missing_ranges }),
        )
        && let Some(arr) = fetched["blocks"].as_array()
    {
        for blk in arr {
            if let Some(id) = blk["id"].as_i64() {
                block_map.insert(id, blk.clone());
            }
        }
    }

    let mut turns = Vec::with_capacity(slice.len());
    for (offset, entry) in slice.iter().enumerate() {
        let turn_id = entry["turn"].as_i64().unwrap_or(0);
        let compact = entry["compact"].as_bool().unwrap_or(false);
        let mut blocks = Vec::new();
        if let Some(ranges) = entry["ranges"].as_array() {
            for pair in ranges {
                if let (Some(lo), Some(hi)) = (
                    pair.get(0).and_then(Value::as_i64),
                    pair.get(1).and_then(Value::as_i64),
                ) {
                    for id in lo..=hi {
                        if let Some(blk) = block_map.get(&id) {
                            blocks.push(blk.clone());
                        }
                    }
                }
            }
        }
        turns.push(json!({
            "index": start + offset,
            "turn_id": turn_id,
            "compact": compact,
            "blocks": blocks,
        }));
    }

    json!({
        "available": true,
        "branch": branch,
        "role": role,
        "session_id": session_id,
        "provider": meta.get("provider").cloned().unwrap_or(Value::Null),
        "model": meta.get("model").cloned().unwrap_or(Value::Null),
        "system": meta.get("system").cloned().unwrap_or(Value::Null),
        "tools": meta.get("tools").cloned().unwrap_or_else(|| json!([])),
        "usage": usage,
        "turns": turns,
        "start": start,
        "end": end,
        "total_turns": total_turns,
        "has_more": start > 0,
        "branches": init.get("branches").cloned().unwrap_or_else(|| json!([])),
    })
}

fn ask(session: &Session, name: &str, payload: Value) -> Option<Value> {
    if !session.send(Frame::new("call", name, payload)) {
        return None;
    }
    while let Some(frame) = session.next() {
        if frame.kind == "local" && frame.name == "opened" {
            continue;
        }
        if frame.kind == "error" || frame.payload.get("error").is_some() {
            return None;
        }
        if frame.kind == "call" && frame.name == name {
            return Some(frame.payload);
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
