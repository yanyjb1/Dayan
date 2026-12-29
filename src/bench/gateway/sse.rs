// SSE payload builders and tokenizers for the orchestra mock gateway.

use std::sync::OnceLock;

use serde_json::{Value, json};

const ORCH_TURN_MAX_CHARS: usize = 10_000;
const MAX_CJK_LINE_CHARS: usize = 500;
const MAX_PARAGRAPH_LINES: usize = 200;
// 25 three-byte CJK scalars (75 UTF-8 bytes) so any char count slices cleanly at `n * 3`.
const CJK_UNIT: &str = "系统正在检查上下文结构并分析渲染路径与内存占用情况，";

// Plain-text orchestra response: up to `ORCH_TURN_MAX_CHARS` CJK chars of reasoning + content with real token counts.
pub(super) fn build_orch_chunks(body: &[u8], seq: u64) -> Vec<String> {
    let model = extract_model(body);
    let prompt_tokens = count_tokens_bytes(&model, body);
    build_final_text_sse(&model, seq, prompt_tokens, ORCH_TURN_MAX_CHARS)
}

fn extract_model(body: &[u8]) -> String {
    let head = head_str(body, 512);
    for needle in ["\"model\":\"", "\"model\": \""] {
        if let Some(pos) = head.find(needle) {
            let rest = &head[pos + needle.len()..];
            if let Some(end) = rest.find('"') {
                return rest[..end].to_string();
            }
        }
    }
    "bench-utf8".to_string()
}

fn head_str(body: &[u8], max: usize) -> &str {
    let mut end = body.len().min(max);
    while end > 0 && std::str::from_utf8(&body[..end]).is_err() {
        end -= 1;
    }
    std::str::from_utf8(&body[..end]).unwrap_or("")
}

fn count_tokens(model: &str, text: &str) -> u64 {
    if model.contains("bytes") {
        (text.len() as u64 / 3).max(1)
    } else {
        (text.chars().count() as u64).max(1)
    }
}

fn count_tokens_bytes(model: &str, body: &[u8]) -> u64 {
    if model.contains("bytes") {
        (body.len() as u64 / 3).max(1)
    } else {
        let chars = body
            .iter()
            .filter(|&&b| (b & 0b1100_0000) != 0b1000_0000)
            .count() as u64;
        chars.max(1)
    }
}

fn sse_data(v: Value) -> String {
    format!("data: {v}\n\n")
}

fn usage_chunk(model: &str, prompt: u64, completion: u64) -> String {
    sse_data(json!({
        "id": "bench",
        "object": "chat.completion.chunk",
        "model": model,
        "choices": [],
        "usage": {
            "prompt_tokens": prompt,
            "completion_tokens": completion,
            "total_tokens": prompt + completion,
            "prompt_tokens_details": { "cached_tokens": 0 }
        }
    }))
}

fn cjk_pool() -> &'static str {
    static POOL: OnceLock<String> = OnceLock::new();
    POOL.get_or_init(|| CJK_UNIT.repeat(84))
}

fn next_rand(state: &mut u64) -> u64 {
    let mut x = *state;
    if x == 0 {
        x = 0x9e37_79b9_7f4a_7c15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn gen_cjk_paragraphs(seed: u64, max_chars: usize, non_empty: bool) -> String {
    if max_chars == 0 {
        return if non_empty {
            "完成。".to_string()
        } else {
            String::new()
        };
    }
    let mut rng = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(1);
    let max_lines = (max_chars / 100).clamp(1, MAX_PARAGRAPH_LINES);
    let lines = (next_rand(&mut rng) % (max_lines as u64 + 1)) as usize;
    if lines == 0 {
        return if non_empty {
            "完成。".to_string()
        } else {
            String::new()
        };
    }
    let pool = cjk_pool();
    let mut out = String::with_capacity((lines * 768).min(max_chars * 3 + lines));
    let mut remaining = max_chars;
    for idx in 0..lines {
        if remaining == 0 {
            break;
        }
        if idx > 0 {
            out.push('\n');
        }
        let wanted = (next_rand(&mut rng) % MAX_CJK_LINE_CHARS as u64 + 1) as usize;
        let chars = wanted.min(remaining);
        let offset_chars = (next_rand(&mut rng) % 25) as usize;
        let start = offset_chars * 3;
        let end = start + chars * 3;
        out.push_str(&pool[start..end]);
        remaining -= chars;
    }
    out
}

fn build_final_text_sse(model: &str, seq: u64, prompt: u64, step_cap: usize) -> Vec<String> {
    let half = (step_cap / 2).max(1);
    let think = gen_cjk_paragraphs(seq ^ 0x1122_3344_5566_7788, half, false);
    let body = gen_cjk_paragraphs(seq ^ 0x8877_6655_4433_2211, half, true);
    let comp = if think.is_empty() {
        count_tokens(model, &body)
    } else {
        count_tokens(model, &think) + count_tokens(model, &body)
    };
    let mut chunks = Vec::with_capacity(4);
    if !think.is_empty() {
        chunks.push(sse_data(
            json!({"id": "f", "choices": [{"index": 0, "delta": {"reasoning_content": think}}]}),
        ));
    }
    chunks.push(sse_data(
        json!({"id": "f", "choices": [{"index": 0, "delta": {"content": body}}]}),
    ));
    chunks.push(sse_data(
        json!({"id": "f", "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}),
    ));
    chunks.push(usage_chunk(model, prompt, comp));
    chunks
}
