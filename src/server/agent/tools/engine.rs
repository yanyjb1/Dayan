// Dynamic native MCP batch engine: routes each tool call directly to the shared MCP pool.

use std::sync::mpsc::Sender;
use std::time::Instant;

use anyhow::Result;
use serde_json::{Value, json};

use super::contract::call::{Batch, INTERRUPTED};
use super::contract::env::{Env, Limits};
use super::contract::output::ToolResult;
use super::mcp::bridge::McpContent;
use crate::server::agent::request::contract::{ItemOk, Spill, ToolCall};
use crate::server::agent::request::live::{Element, Event, ToolEvent, Truncation};

pub struct Engine;

impl Batch for Engine {
    fn run(
        &self,
        env: &mut Env,
        calls: &[ToolCall],
        out: Sender<Event>,
    ) -> Result<Vec<ToolResult>> {
        let mut results = Vec::with_capacity(calls.len());
        for call in calls {
            if env.stop.is_stopped() {
                results.push(interrupted(call));
                continue;
            }
            results.push(self.one(env, call, &out, Instant::now()));
        }
        Ok(results)
    }
}

impl Engine {
    fn one(
        &self,
        env: &Env,
        call: &ToolCall,
        out: &Sender<Event>,
        started: Instant,
    ) -> ToolResult {
        if !env.allows(&call.name) {
            let why = format!("tool `{}` is not enabled for this session", call.name);
            return self.refused(env, call, out, &why, started);
        }

        let parsed_args: Value = if call.args.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str(&call.args) {
                Ok(val) => val,
                Err(err) => {
                    let why = format!("invalid JSON arguments for `{}`: {err}", call.name);
                    return self.refused(env, call, out, &why, started);
                }
            }
        };

        let _ = out.send(Event {
            session: env.session,
            element: Element::Tool(ToolEvent::Start {
                call_id: call.call_id.clone(),
                name: call.name.clone(),
                intent: call.intent.clone(),
                args: call.args.clone(),
            }),
        });

        let cwd = env.workspace.cwd();
        let outcome = env
            .defaults
            .mcp
            .call(&cwd, &call.name, parsed_args, &env.stop);
        let duration_ms = started.elapsed().as_millis() as u64;

        match outcome {
            Ok(mcp_res) => {
                let mut parts = Vec::new();
                for item in mcp_res.content {
                    match item {
                        McpContent::Text(t) => parts.push(t),
                        McpContent::Unsupported { kind } => {
                            parts.push(format!("[unsupported MCP content: {kind}]"));
                        }
                    }
                }
                let raw = parts.join("\n");
                let (result, spill, truncated) = trim_output(raw, env.defaults.limits);
                let ok = !mcp_res.is_error;
                let reason = (!ok).then(|| "MCP tool returned an error".to_string());
                let items = vec![ItemOk {
                    ok,
                    error: reason.clone(),
                }];
                let _ = out.send(Event {
                    session: env.session,
                    element: Element::Tool(ToolEvent::End {
                        call_id: call.call_id.clone(),
                        items: items.clone(),
                        result: result.clone(),
                        memo: None,
                        duration_ms,
                        truncated,
                    }),
                });
                ToolResult {
                    call_id: call.call_id.clone(),
                    items,
                    result,
                    images: Vec::new(),
                    reason,
                    memo: None,
                    spill,
                    duration_ms,
                }
            }
            Err(err) => {
                let why = if env.stop.is_stopped() {
                    INTERRUPTED.to_string()
                } else {
                    format!("{err:#}")
                };
                self.failed(env, call, out, &why, duration_ms)
            }
        }
    }

    fn refused(
        &self,
        env: &Env,
        call: &ToolCall,
        out: &Sender<Event>,
        why: &str,
        started: Instant,
    ) -> ToolResult {
        let duration_ms = started.elapsed().as_millis() as u64;
        let _ = out.send(Event {
            session: env.session,
            element: Element::Tool(ToolEvent::Start {
                call_id: call.call_id.clone(),
                name: call.name.clone(),
                intent: call.intent.clone(),
                args: call.args.clone(),
            }),
        });
        self.failed(env, call, out, why, duration_ms)
    }

    fn failed(
        &self,
        env: &Env,
        call: &ToolCall,
        out: &Sender<Event>,
        why: &str,
        duration_ms: u64,
    ) -> ToolResult {
        let items = vec![ItemOk {
            ok: false,
            error: Some(why.to_string()),
        }];
        let _ = out.send(Event {
            session: env.session,
            element: Element::Tool(ToolEvent::End {
                call_id: call.call_id.clone(),
                items: items.clone(),
                result: String::new(),
                memo: None,
                duration_ms,
                truncated: None,
            }),
        });
        ToolResult {
            call_id: call.call_id.clone(),
            items,
            result: String::new(),
            images: Vec::new(),
            reason: Some(why.to_string()),
            memo: None,
            spill: None,
            duration_ms,
        }
    }
}

fn interrupted(call: &ToolCall) -> ToolResult {
    ToolResult {
        call_id: call.call_id.clone(),
        items: vec![ItemOk {
            ok: false,
            error: Some(INTERRUPTED.to_string()),
        }],
        result: String::new(),
        images: Vec::new(),
        reason: Some(INTERRUPTED.to_string()),
        memo: None,
        spill: None,
        duration_ms: 0,
    }
}

fn trim_output(full: String, limits: Limits) -> (String, Option<Spill>, Option<Truncation>) {
    let total_lines = full.lines().count();
    let total_bytes = full.len();
    if (limits.lines == 0 || total_lines <= limits.lines)
        && (limits.bytes == 0 || total_bytes <= limits.bytes)
    {
        return (full, None, None);
    }

    let max_lines = if limits.lines == 0 {
        usize::MAX
    } else {
        limits.lines
    };
    let max_bytes = if limits.bytes == 0 {
        usize::MAX
    } else {
        limits.bytes
    };

    let mut kept = String::new();
    let mut kept_lines = 0usize;
    for line in full.split_inclusive('\n') {
        if kept_lines >= max_lines || kept.len() + line.len() > max_bytes {
            break;
        }
        kept.push_str(line);
        kept_lines += 1;
    }
    if kept.is_empty() && !full.is_empty() {
        let mut end = max_bytes.min(full.len());
        while end > 0 && !full.is_char_boundary(end) {
            end -= 1;
        }
        kept.push_str(&full[..end]);
    }
    let note = format!(
        "\n[truncated: kept {kept_lines}/{total_lines} lines, {}/{total_bytes} bytes]",
        kept.len()
    );
    kept.push_str(&note);

    let spill = Spill {
        name: "mcp-output.txt".to_string(),
        content: full,
    };
    let truncated = Truncation {
        lines: total_lines as u64,
        bytes: total_bytes as u64,
    };
    (kept, Some(spill), Some(truncated))
}
