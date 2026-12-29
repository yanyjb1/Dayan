// What a tool call hands back.

use crate::server::agent::request::contract::{ItemOk, Spill};
use crate::server::agent::request::message::ImagePart;

#[derive(Debug, Clone)]
pub struct ToolResult {
    pub call_id: String,
    pub items: Vec<ItemOk>,
    pub result: String,
    pub images: Vec<ImagePart>,
    pub reason: Option<String>,
    pub memo: Option<String>,
    pub spill: Option<Spill>,
    pub duration_ms: u64,
}
