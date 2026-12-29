// The whole schema: one declaration per key, expanded into the table and the typed constants.

use super::registry::{BoolOrInt, DefaultValue, Key, Kind, TypedKey, keys};

pub(crate) const STREAMING: &[&str] = &["immediate", "buffered"];

keys! {
    KEY_CONFIG_SERVER_API_DEFAULT_MODEL: Option<String> = "config", "server.api", "defaultModel", Text, DefaultValue::Null, "Model requests use unless the session says otherwise.";
    KEY_CONFIG_SERVER_REQUEST_STREAMING: String = "config", "server.request", "streaming", Text, DefaultValue::Text("immediate"), "immediate = every chunk; buffered = one piece per block.";
    KEY_CONFIG_SERVER_REQUEST_MAX_RETRIES: i64 = "config", "server.request", "maxRetries", Int, DefaultValue::Int(10), "Attempts after the first before a request fails.";
    KEY_CONFIG_SERVER_REQUEST_RETRY_INTERVAL: i64 = "config", "server.request", "retryInterval", Int, DefaultValue::Int(30), "Seconds between retry attempts.";
    KEY_CONFIG_SERVER_REQUEST_RETRY_TIMEOUT: i64 = "config", "server.request", "retryTimeout", Int, DefaultValue::Int(120), "Seconds one attempt waits for the response head.";
    KEY_CONFIG_SERVER_REQUEST_COMPACT_RETAIN_TAIL: i64 = "config", "server.request.compact", "retainTail", Int, DefaultValue::Int(0), "Characters of the tail a compaction keeps verbatim; 0 summarizes the whole history.";
    KEY_CONFIG_SERVER_REQUEST_COMPACT_INSTRUCTION_FILE: Option<String> = "config", "server.request.compact", "instructionFile", Text, DefaultValue::Null, "Compaction instruction file; a profile's compact.md wins.";
    KEY_CONFIG_SERVER_AGENT_LOOP_MAX_TOOL_CALLS: BoolOrInt = "config", "server.agent.loop", "maxToolCalls", BoolOrInt, DefaultValue::Int(20000), "Fence on tool-call rounds; false turns it off.";
    KEY_CONFIG_SERVER_AGENT_LOOP_SCROOGE: bool = "config", "server.agent.loop", "scrooge", Bool, DefaultValue::Bool(false), "Forbid a model change in-session.";
    KEY_CONFIG_SERVER_AGENT_TOOLS_OUTPUT_MAX_LINES: i64 = "config", "server.agent.tools", "outputMaxLines", Int, DefaultValue::Int(120), "Lines of one tool result kept inline.";
    KEY_CONFIG_SERVER_AGENT_TOOLS_OUTPUT_MAX_BYTES: i64 = "config", "server.agent.tools", "outputMaxBytes", Int, DefaultValue::Int(32768), "Bytes of one tool result kept inline.";
    KEY_CONFIG_SERVER_PLATFORM_TIMEZONE: Option<String> = "config", "server.platform", "timezone", Text, DefaultValue::Null, "Fixed UTC offset, e.g. UTC+8; empty or a name = the machine's offset.";
    KEY_CONFIG_SERVER_PLATFORM_HOME: Option<String> = "config", "server.platform", "home", Text, DefaultValue::Null, "What `~` stands for everywhere; empty = this platform's own home directory.";
    KEY_CONFIG_SERVER_PLATFORM_IPC: String = "config", "server.platform", "ipc", Text, DefaultValue::Text("os"), "Cross-process endpoint: os, or unix/pipe on the matching platform.";
    KEY_CONFIG_SERVER_PRUNE_ON_REWIND: bool = "config", "server", "pruneOnRewind", Bool, DefaultValue::Bool(false), "On a rewind, true prunes in place and false forks a new branch.";
    KEY_CONFIG_UI_LANG: String = "config", "ui", "lang", Text, DefaultValue::Text("en"), "Display language: en or zh; anything else keeps en.";
    KEY_CONFIG_UI_TUI_FX_USD_CNY: f64 = "config", "ui.tui.fx", "usdCny", Float, DefaultValue::Float(6.0), "1 USD in CNY, for display only.";
    KEY_CONFIG_UI_TUI_FX_CURRENCY: String = "config", "ui.tui.fx", "currency", Text, DefaultValue::Text("CNY"), "The currency the cost summary counts in: CNY or USD.";
}
