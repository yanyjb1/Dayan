// Shared concurrent MCP server pool: exposes raw MCP tool names as native LLM tool schemas,
// rejects duplicate tool names across servers at startup, and shares processes across roles.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

use super::bridge::{McpContent, McpResult, ToolInfo};
use super::setup::{self, ServerConfig};
use super::stdio::{self, Server};
use crate::platform::stop::Stop;
use crate::server::agent::request::message::ToolDef;

struct CwdBundle {
    config: BTreeMap<String, ServerConfig>,
    servers: BTreeMap<String, Arc<Server>>,
    // Raw tool name -> owning server name.
    routes: BTreeMap<String, String>,
    tools: Vec<String>,
    manuals: Arc<Vec<ToolDef>>,
}

impl CwdBundle {
    fn is_healthy(&self) -> bool {
        self.servers.values().all(|s| !s.is_closed())
    }

    fn shutdown(&self) {
        for server in self.servers.values() {
            server.shutdown();
        }
    }
}

pub struct McpPool {
    bundles: Mutex<HashMap<PathBuf, Arc<CwdBundle>>>,
}

impl Default for McpPool {
    fn default() -> Self {
        Self::new()
    }
}

impl McpPool {
    pub fn new() -> Self {
        Self {
            bundles: Mutex::new(HashMap::new()),
        }
    }

    // Prepare (or reuse) the shared MCP bundle for `cwd`, returning native tool names and schemas.
    // Fails fast if no servers are configured or if two servers declare the same tool name.
    pub fn prepare(&self, cwd: &Path) -> Result<(Vec<String>, Arc<Vec<ToolDef>>)> {
        let bundle = self.bundle_for(cwd)?;
        Ok((bundle.tools.clone(), Arc::clone(&bundle.manuals)))
    }

    // Invoke one dynamic MCP tool by its raw name on the shared server that owns it.
    pub fn call(&self, cwd: &Path, tool: &str, args: Value, stop: &Stop) -> Result<McpResult> {
        let bundle = self.bundle_for(cwd)?;
        let server_name = bundle
            .routes
            .get(tool)
            .ok_or_else(|| anyhow!("unknown MCP tool `{tool}`"))?;
        let server = bundle
            .servers
            .get(server_name)
            .ok_or_else(|| anyhow!("MCP server `{server_name}` is unavailable"))?;
        let args = match args {
            Value::Null => json!({}),
            other => other,
        };
        let value = server.request(
            "tools/call",
            json!({ "name": tool, "arguments": args }),
            Some(stop),
        )?;
        Ok(parse_call_result(&value))
    }

    pub fn shutdown(&self) {
        let mut guard = self.bundles.lock().unwrap_or_else(|e| e.into_inner());
        for (_, bundle) in guard.drain() {
            bundle.shutdown();
        }
    }

    fn bundle_for(&self, cwd: &Path) -> Result<Arc<CwdBundle>> {
        let key = crate::server::agent::tools::workspace::canonicalize_lenient(cwd);
        let config = setup::table(&key)?;
        if config.is_empty() {
            bail!(
                "MCP is enabled for this role, but no MCP servers are configured in mcp.json (checked {}, {}, and {})",
                key.join(crate::server::config::paths::DAYAN_DIR)
                    .join("mcp.json")
                    .display(),
                key.join("mcp.json").display(),
                key.join(crate::server::config::paths::MYPI_DIR)
                    .join("mcp.json")
                    .display(),
            );
        }

        let mut guard = self.bundles.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(&key)
            && existing.config == config
            && existing.is_healthy()
        {
            return Ok(Arc::clone(existing));
        }
        if let Some(stale) = guard.remove(&key) {
            stale.shutdown();
        }

        let built = build_bundle(&key, config)?;
        let bundle = Arc::new(built);
        guard.insert(key, Arc::clone(&bundle));
        Ok(bundle)
    }
}

impl Drop for McpPool {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn build_bundle(cwd: &Path, config: BTreeMap<String, ServerConfig>) -> Result<CwdBundle> {
    let mut servers: BTreeMap<String, Arc<Server>> = BTreeMap::new();
    let mut routes: BTreeMap<String, String> = BTreeMap::new();
    let mut tools: Vec<String> = Vec::new();
    let mut manuals: Vec<ToolDef> = Vec::new();

    let res = (|| -> Result<()> {
        for (server_name, cfg) in &config {
            let server = Arc::new(stdio::spawn(server_name, cfg, cwd)?);
            server
                .initialize()
                .map_err(|e| anyhow!("MCP server `{server_name}` handshake failed: {e:#}"))?;
            let listed = list_server_tools(&server)?;
            for info in listed {
                if let Some(prev) = routes.insert(info.name.clone(), server_name.clone()) {
                    bail!(
                        "duplicate MCP tool name `{}` declared by both `{}` and `{}`; refusing to start",
                        info.name,
                        prev,
                        server_name
                    );
                }
                let schema = normalize_schema(info.parameters);
                tools.push(info.name.clone());
                manuals.push(ToolDef::function(info.name, info.description, schema));
            }
            servers.insert(server_name.clone(), server);
        }
        Ok(())
    })();

    if let Err(err) = res {
        for server in servers.values() {
            server.shutdown();
        }
        return Err(err);
    }

    Ok(CwdBundle {
        config,
        servers,
        routes,
        tools,
        manuals: Arc::new(manuals),
    })
}

fn list_server_tools(server: &Server) -> Result<Vec<ToolInfo>> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let page = server.request("tools/list", params, None)?;
        if let Some(items) = page.get("tools").and_then(Value::as_array) {
            for item in items {
                let Some(name) = item.get("name").and_then(Value::as_str) else {
                    continue;
                };
                if name.trim().is_empty() {
                    continue;
                }
                let description = item
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let schema = item
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
                let required = schema
                    .get("required")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                out.push(ToolInfo {
                    name: name.to_string(),
                    description,
                    required,
                    parameters: schema,
                });
            }
        }
        let next = page
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        match next {
            Some(c) => cursor = Some(c),
            None => break,
        }
    }
    Ok(out)
}

fn normalize_schema(schema: Value) -> Value {
    match schema {
        Value::Object(mut map) => {
            map.entry("type".to_string())
                .or_insert_with(|| json!("object"));
            map.entry("properties".to_string())
                .or_insert_with(|| json!({}));
            Value::Object(map)
        }
        _ => json!({"type": "object", "properties": {}}),
    }
}

fn parse_call_result(value: &Value) -> McpResult {
    let is_error = value
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut content = Vec::new();
    if let Some(items) = value.get("content").and_then(Value::as_array) {
        for item in items {
            let kind = item
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            if kind == "text"
                && let Some(text) = item.get("text").and_then(Value::as_str)
            {
                content.push(McpContent::Text(text.to_string()));
            } else {
                content.push(McpContent::Unsupported {
                    kind: kind.to_string(),
                });
            }
        }
    }
    McpResult { content, is_error }
}
