// The MCP server table: global `mcp.json` merged with project `.mypi/mcp.json` and `<cwd>/mcp.json`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

// One configured server, as `mcp.json` writes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ServerConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
}

fn default_timeout() -> u64 {
    120
}

#[derive(Debug, Deserialize)]
struct File {
    #[serde(default, alias = "mcpServers")]
    servers: BTreeMap<String, Option<ServerConfig>>,
}

// The table for where the session stands: global -> `.mypi/mcp.json` -> `<cwd>/mcp.json`.
pub fn table(cwd: &Path, global: &Path) -> Result<BTreeMap<String, ServerConfig>> {
    let mut merged = BTreeMap::new();
    if global.is_file() {
        apply(&mut merged, global)?;
    }
    let project = crate::server::config::paths::project_dir(cwd).join("mcp.json");
    if project != global && project.is_file() {
        apply(&mut merged, &project)?;
    }
    let local = cwd.join("mcp.json");
    if local != global && local != project && local.is_file() {
        apply(&mut merged, &local)?;
    }
    Ok(merged)
}

fn apply(merged: &mut BTreeMap<String, ServerConfig>, path: &Path) -> Result<()> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let file: File = serde_json::from_str(&text)
        .with_context(|| format!("failed to parse {}", path.display()))?;
    for (name, config) in file.servers {
        match config {
            Some(config) => {
                merged.insert(name, config);
            }
            None => {
                merged.remove(&name);
            }
        }
    }
    Ok(())
}
