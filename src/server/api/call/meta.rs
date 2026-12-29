// `meta` — the session row plus its archived system prompt and tool definitions when present.

use anyhow::Result;
use serde_json::Value;

use crate::server::api::{Api, Refuse};

pub(crate) fn answer(api: &Api, session: i64) -> Result<Value, Refuse> {
    let reader = api.reader()?;
    let mut row = reader
        .session(session)?
        .ok_or_else(|| Refuse::new("no_session").args(serde_json::json!({"session": session})))?;
    if let Some(meta_id) = row["meta"].as_i64()
        && let Ok(Some(archive)) = reader.request(meta_id)
        && let Some(obj) = row.as_object_mut()
    {
        if let Some(system) = archive.get("system") {
            obj.insert("system".to_string(), system.clone());
        }
        if let Some(tools) = archive.get("tools") {
            obj.insert("tools".to_string(), tools.clone());
        }
    }
    Ok(row)
}
