// The lap cycle: ask, run dynamic MCP tool calls when present, take mailboxes, settle.

use std::sync::Arc;

use anyhow::Result;

use crate::ipc::contract::Text;
use crate::server::agent::r#loop::pen::{self, Pen};
use crate::server::agent::r#loop::session::book::{Inner, Retention};
use crate::server::agent::r#loop::session::handle::Handle;
use crate::server::agent::request::contract::{
    CallContext, CompactInput, History, LapInput, ResultsInput, Stop, ToolResult as Reported,
};
use crate::server::agent::request::live::{Element, Notice, Stream};
use crate::server::agent::tools::contract::output::ToolResult;
use crate::server::storage::BlockKind;

#[derive(Clone)]
pub enum Mode {
    Normal,
    Compact {
        retention: Option<Retention>,
        instruction: String,
    },
}

pub(crate) fn run(
    inner: &Arc<Inner>,
    handle: &Arc<Handle>,
    turn: i64,
    mode: Mode,
    first_turn: bool,
    closed: &mut Option<Element>,
) -> Result<Stop> {
    let transcript = handle.transcript().clone();
    let history: Arc<dyn History> = transcript.clone();
    if let Mode::Compact {
        retention,
        instruction,
    } = mode
    {
        let config = handle.config();
        let reply = match inner.ask.compact(CompactInput {
            ctx: call_ctx(inner, handle, &history, &config),
            turn,
            retention,
            instruction: instruction.clone(),
        }) {
            Ok(reply) => reply,
            Err(e) => return finish_err(inner, handle, turn, None, e, "compaction_failed", closed),
        };
        let usage = reply.usage;
        pen::turn::land_compaction(
            &inner.writer,
            handle.id,
            turn,
            instruction,
            reply.text,
            usage,
            &reply.borrows,
        )?;
        handle.headers.renew_compact();
        transcript.reload()?;
        crate::platform::mem::reclaim();
        *closed = settle(inner, handle, turn, Stop::Model, None)?;
        return Ok(Stop::Model);
    }

    let mut baseline = None;
    let mut pen: Option<Arc<Pen>> = None;
    let outcome = laps(
        inner,
        handle,
        turn,
        &history,
        &transcript,
        &mut baseline,
        &mut pen,
        first_turn,
    );
    match outcome {
        Ok(stop) => {
            *closed = settle(inner, handle, turn, stop, baseline)?;
            Ok(stop)
        }
        Err(e) => {
            keep_blocks(pen, handle);
            finish_err(inner, handle, turn, baseline, e, "turn_broke", closed)
        }
    }
}

fn call_ctx(
    inner: &Inner,
    handle: &Handle,
    history: &Arc<dyn History>,
    config: &super::super::session::config::Config,
) -> CallContext {
    CallContext {
        session: handle.id,
        history: history.clone(),
        transport: config.transport(),
        system: config.system.clone(),
        tools_json: config.tools_json.clone(),
        stop: handle.stop.clone(),
        link: handle.link.clone(),
        headers: handle.headers.clone(),
        live: inner.out.clone(),
        effort: config.effort,
        sampling: config.sampling,
    }
}

fn settle(
    inner: &Arc<Inner>,
    handle: &Handle,
    turn: i64,
    stop: Stop,
    baseline: Option<u64>,
) -> Result<Option<Element>> {
    let Some(piece) = pen::turn::settle(&inner.writer, turn, stop, baseline, handle.meta())? else {
        return Ok(None);
    };
    Ok(Some(Element::Structure {
        turn: piece.turn,
        ranges: piece.ranges,
        compact: piece.compact,
        closed: true,
    }))
}

#[allow(clippy::too_many_arguments)]
fn laps(
    inner: &Arc<Inner>,
    handle: &Arc<Handle>,
    turn: i64,
    history: &Arc<dyn History>,
    transcript: &Arc<super::super::session::history::Transcript>,
    baseline: &mut Option<u64>,
    pen: &mut Option<Arc<Pen>>,
    first_turn: bool,
) -> Result<Stop> {
    let mut rounds: usize = 0;
    let mut first_lap = true;

    loop {
        if handle.stop.is_stopped() {
            return Ok(Stop::User);
        }
        take_mail(inner, handle, turn, transcript)?;
        if inner
            .settings
            .max_tool_rounds
            .is_some_and(|max| rounds >= max)
        {
            return Ok(Stop::Fence);
        }

        let blocks = Arc::new(Pen::new(inner.writer.clone(), turn));
        *pen = Some(blocks.clone());
        let config = handle.config();
        let lap = inner.ask.lap(LapInput {
            ctx: call_ctx(inner, handle, history, &config),
            blocks: blocks.clone(),
        })?;
        if first_lap && first_turn {
            *baseline = Some(lap.usage.prompt);
        }
        first_lap = false;

        if lap.calls.is_empty() {
            let (_, landed_blocks) = blocks.flush()?;
            transcript.append(landed_blocks)?;
            if lap.stop == Stop::User || handle.stop.is_stopped() {
                return Ok(Stop::User);
            }
            if take_mail(inner, handle, turn, transcript)? {
                batch(inner, handle, turn);
                continue;
            }
            return Ok(lap.stop);
        }

        let calls = lap.calls.clone();
        let mut env = handle.env();
        let results = inner.batch.run(&mut env, &calls, inner.out.clone())?;
        drop(env);
        let unanswered: std::collections::BTreeSet<String> = lap
            .calls
            .iter()
            .filter(|call| !results.iter().any(|run| run.call_id == call.call_id))
            .map(|call| call.call_id.clone())
            .collect();
        blocks.drop_calls(&unanswered);

        let reported = ResultsInput {
            session: handle.id,
            history: history.clone(),
            calls: lap.calls.clone(),
            results: results.into_iter().map(report).collect(),
        };
        inner.ask.results(reported, &*blocks)?;
        let (_, landed_blocks) = blocks.flush()?;
        transcript.append(landed_blocks)?;
        batch(inner, handle, turn);
        rounds += 1;
    }
}

fn batch(inner: &Arc<Inner>, handle: &Handle, turn: i64) {
    let Ok(reader) = inner.reader.reader() else {
        return;
    };
    let Ok(ranges) = reader.turn_ranges(turn) else {
        return;
    };
    drop(reader);
    inner.emit(
        handle.id,
        Element::Structure {
            turn,
            ranges,
            compact: false,
            closed: false,
        },
    );
}

fn keep_blocks(pen: Option<Arc<Pen>>, handle: &Handle) {
    let Some(pen) = pen else {
        return;
    };
    match pen.flush() {
        Ok((_, blocks)) => {
            if let Err(e) = handle.transcript().append(blocks) {
                crate::platform::log::error(
                    "loop",
                    format!(
                        "session {}: a dead lap's blocks were not cached: {e:#}",
                        handle.id
                    ),
                );
            }
        }
        Err(e) => crate::platform::log::error(
            "loop",
            format!(
                "session {}: a dead lap's blocks were not stored: {e:#}",
                handle.id
            ),
        ),
    }
}

fn report(result: ToolResult) -> Reported {
    Reported {
        call_id: result.call_id,
        items: result.items,
        result: result.result,
        images: result.images,
        reason: result.reason,
        memo: result.memo,
        spill: result.spill,
        duration_ms: result.duration_ms,
    }
}

fn stopped(handle: &Handle, why: &anyhow::Error) -> bool {
    if handle.stop.is_stopped() {
        return true;
    }
    matches!(
        why.downcast_ref::<crate::server::agent::request::retry::Failure>(),
        Some(crate::server::agent::request::retry::Failure::Cancelled)
    )
}

fn finish_err(
    inner: &Arc<Inner>,
    handle: &Handle,
    turn: i64,
    baseline: Option<u64>,
    why: anyhow::Error,
    key: &str,
    closed: &mut Option<Element>,
) -> Result<Stop> {
    if stopped(handle, &why) {
        *closed = settle(inner, handle, turn, Stop::User, baseline)?;
        return Ok(Stop::User);
    }
    let text = Text::error(key).args(serde_json::json!({"why": format!("{why:#}")}));
    inner.emit(handle.id, Element::Notice(Notice { text }));
    if let Ok(event) = settle(inner, handle, turn, Stop::Broken, baseline) {
        *closed = event;
    }
    Err(why)
}

fn take_mail(
    inner: &Arc<Inner>,
    handle: &Handle,
    turn: i64,
    transcript: &super::super::session::history::Transcript,
) -> Result<bool> {
    let mut taken = false;
    while let Some(text) = handle.mailbox.take_wake() {
        let msg = pen::turn::append(
            &inner.writer,
            turn,
            BlockKind::Wake,
            None,
            text.clone(),
            None,
        )?;
        inner.emit(handle.id, Element::Stream(Stream::Wake(text)));
        transcript.append_user(msg);
        taken = true;
    }
    if let Some(letter) = handle.mailbox.take() {
        let msg = pen::turn::append(
            &inner.writer,
            turn,
            BlockKind::User,
            letter.prefix.clone(),
            letter.text.clone(),
            letter.suffix.clone(),
        )?;
        inner.emit(
            handle.id,
            Element::Mailbox {
                turn,
                text: Some(letter.text),
                prefix: letter.prefix,
                suffix: letter.suffix,
            },
        );
        transcript.append_user(msg);
        taken = true;
    }
    Ok(taken)
}
