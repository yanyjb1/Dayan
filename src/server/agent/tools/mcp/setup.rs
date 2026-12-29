// Local-only MCP server table: `.dayan/mcp.json` > `<cwd>/mcp.json` > `.mypi/mcp.json`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::server::config::paths::{ConfigPaths, Origin};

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

// Merge local `mcp.json` files from lowest to highest priority (`.mypi` -> `.` -> `.dayan`).
pub fn table(cwd: &Path) -> Result<BTreeMap<String, ServerConfig>> {
    let files = ConfigPaths::for_cwd(cwd).mcp_files();
    if files.len() > 1
        && let Some((top_origin, top_path)) = files.first()
    {
        for (lower_origin, lower_path) in files.iter().skip(1) {
            if *top_origin == Origin::Dayan && *lower_origin == Origin::Mypi {
                eprintln!(
                    "dayan warning: both `{}` and `{}` exist; `.dayan` takes precedence over `.mypi`",
                    top_path.display(),
                    lower_path.display()
                );
            }
        }
    }
    let mut merged = BTreeMap::new();
    for (_, path) in files.into_iter().rev() {
        apply(&mut merged, &path)?;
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
