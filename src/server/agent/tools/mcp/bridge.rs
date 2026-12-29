// MCP tool discovery and result value types.

use serde_json::Value;

#[derive(Debug, Clone)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    #[allow(dead_code)]
    pub required: Vec<String>,
    // The tool's declared parameter map, verbatim from its `inputSchema`.
    pub parameters: Value,
}

#[derive(Debug, Clone)]
pub struct McpResult {
    pub content: Vec<McpContent>,
    pub is_error: bool,
}

#[derive(Debug, Clone)]
pub enum McpContent {
    Text(String),
    Unsupported { kind: String },
}
