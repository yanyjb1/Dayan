// Local observer web view: tails JSONL output files over SSE, bridges human turns,
// and exposes single-role full context inspection over IPC.

mod context;
mod hub;

pub(crate) use hub::WebViewer;
