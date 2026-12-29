// One session's tool conditions: output limits, shared MCP pool, allowed tools, and stop signal.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::server::agent::tools::mcp::pool::McpPool;
use crate::server::agent::tools::workspace::Workspace;

// Inline budget for one tool result.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub lines: usize,
    pub bytes: usize,
}

// Process-level read-only configuration and shared MCP pool, built once when the loop starts.
#[derive(Clone)]
pub struct Defaults {
    pub limits: Limits,
    pub mcp: Arc<McpPool>,
}

// Per-session tool state.
pub struct Env {
    pub defaults: Arc<Defaults>,
    pub workspace: Workspace,
    pub stop: Arc<crate::platform::stop::Stop>,
    pub session: i64,
    pub tools: BTreeSet<String>,
    pub vision: bool,
}

impl Env {
    pub fn allows(&self, name: &str) -> bool {
        self.tools.contains(name)
    }
}

impl Defaults {
    pub fn session(
        self: &Arc<Self>,
        session: i64,
        cwd: super::call::Cwd,
        tools: Vec<String>,
        stop: Arc<crate::platform::stop::Stop>,
        vision: bool,
    ) -> Env {
        Env {
            defaults: Arc::clone(self),
            workspace: Workspace::new(cwd),
            stop,
            session,
            tools: tools.into_iter().collect(),
            vision,
        }
    }
}
