// `init` — the whole structure, plus the newest blocks.

use anyhow::Result;
use serde_json::{Value, json};

use crate::server::api::{Api, Refuse};

const LATEST: usize = 32;

pub(crate) fn answer(api: &Api, session: i64) -> Result<Value, Refuse> {
    let reader = api.reader()?;
    let (structure, blocks, branches) = reader.tree_init(session, LATEST)?;
    drop(reader);
    crate::platform::mem::reclaim();

    let effort = api.ledger().effort_value(session);
    Ok(json!({
        "session": session,
        "structure": structure,
        "blocks": blocks,
        "branches": branches,
        "todo": Value::Null,
        "effort": effort,
    }))
}
