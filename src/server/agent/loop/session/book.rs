// The session registry: one slot per session, shared MCP pool, and turn lifecycle management.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};

use super::change::{self, Change};
use super::handle::Handle;
use super::mailbox::Letter;
use super::settings::Settings;
use crate::server::agent::r#loop::pen;
use crate::server::agent::r#loop::turn;
use crate::server::agent::r#loop::turn::cycle::Mode;
use crate::server::agent::request::contract::Ask;
use crate::server::agent::request::live::{Element, Event, Stream};
use crate::server::agent::tools::contract::call::{Batch, Cwd};
use crate::server::agent::tools::contract::env::{Defaults, Limits};
use crate::server::agent::tools::mcp::pool::McpPool;
use crate::server::config::{
    KEY_CONFIG_SERVER_AGENT_TOOLS_OUTPUT_MAX_BYTES,
    KEY_CONFIG_SERVER_AGENT_TOOLS_OUTPUT_MAX_LINES,
};
use crate::server::storage::{ReadPool, Writer};

#[derive(Debug, Clone)]
pub struct Birth {
    pub session: i64,
    pub provider: String,
    pub model: String,
    pub system: String,
    pub tools: Vec<String>,
    pub manuals: Arc<Vec<crate::server::agent::request::message::ToolDef>>,
    pub compact: String,
    pub effort: crate::server::config::Effort,
    pub sampling: crate::server::config::Sampling,
    pub vision: bool,
    pub meta: Option<i64>,
    pub cwd: PathBuf,
}

#[derive(Debug, Clone)]
pub enum Message {
    Submit {
        prefix: Option<String>,
        text: String,
        suffix: Option<String>,
    },
    Compact {
        retention: Option<Retention>,
        focus: Option<String>,
    },
}

pub use crate::server::agent::request::contract::Retention;

#[derive(Clone)]
pub struct Loop {
    inner: Arc<Inner>,
}

pub(crate) struct Inner {
    pub(crate) writer: Writer,
    pub(crate) reader: ReadPool,
    pub(crate) settings: Settings,
    pub(crate) out: Sender<Event>,
    pub(crate) ask: Arc<dyn Ask>,
    pub(crate) batch: Arc<dyn Batch>,
    pub(crate) defaults: Arc<Defaults>,
    sessions: Mutex<HashMap<i64, Arc<Handle>>>,
}

impl Inner {
    pub(crate) fn emit(&self, session: i64, element: Element) {
        let _ = self.out.send(Event { session, element });
    }

    pub(crate) fn get_session(&self, id: i64) -> Option<Arc<Handle>> {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .cloned()
    }

    fn insert_session(&self, id: i64, handle: Arc<Handle>) -> bool {
        let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if map.contains_key(&id) {
            return false;
        }
        map.insert(id, handle);
        true
    }

    fn remove_session(&self, id: i64) -> Option<Arc<Handle>> {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id)
    }

    fn all_sessions(&self) -> Vec<Arc<Handle>> {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect()
    }
}

impl Loop {
    pub fn new(
        writer: Writer,
        pool: ReadPool,
        settings: Settings,
        ask: Arc<dyn Ask>,
        out: Sender<Event>,
        cfg: &crate::server::config::Config,
    ) -> anyhow::Result<Self> {
        let limits = Limits {
            lines: count(cfg.get(KEY_CONFIG_SERVER_AGENT_TOOLS_OUTPUT_MAX_LINES)),
            bytes: count(cfg.get(KEY_CONFIG_SERVER_AGENT_TOOLS_OUTPUT_MAX_BYTES)),
        };
        let global_root = cfg
            .paths()
            .global_root()
            .map(|root| root.to_path_buf())
            .unwrap_or_default();
        let mcp = Arc::new(McpPool::new(global_root.join("mcp.json")));
        let defaults = Defaults { limits, mcp };
        let inner = Arc::new(Inner {
            writer,
            reader: pool,
            settings,
            out,
            ask,
            batch: Arc::new(crate::server::agent::tools::engine::Engine),
            defaults: Arc::new(defaults),
            sessions: Mutex::new(HashMap::new()),
        });
        Ok(Self { inner })
    }

    pub fn mcp(&self) -> &Arc<McpPool> {
        &self.inner.defaults.mcp
    }

    pub fn book(&self, birth: Birth) -> Result<i64> {
        let id = birth.session;
        bind(&self.inner, birth)?;
        Ok(id)
    }

    pub fn deliver(&self, session: i64, msg: Message) -> Result<i64> {
        let handle = self.handle(session)?;
        start_turn(&self.inner, &handle, start_of(&handle, msg), false)
    }

    pub fn write_mail(&self, session: i64, letter: Letter) -> Result<()> {
        let handle = self.handle(session)?;
        handle.mailbox.write(letter);
        kick(&self.inner, &handle);
        Ok(())
    }

    pub fn clear_mail(&self, session: i64) -> Result<()> {
        self.handle(session)?.mailbox.del();
        Ok(())
    }

    pub fn interrupt(&self, session: i64) {
        if let Ok(handle) = self.handle(session) {
            handle.interrupt();
        }
    }

    pub fn drop(&self, id: i64) {
        unbook(&self.inner, id);
    }

    // Stop every session, wait for active turns to settle, and shut down shared MCP servers.
    pub fn halt(&self, wait: std::time::Duration) {
        let handles = self.inner.all_sessions();
        for handle in &handles {
            unbook(&self.inner, handle.id);
        }
        let deadline = std::time::Instant::now() + wait;
        for handle in handles {
            while handle.busy.load(Ordering::Acquire) {
                let left = deadline.saturating_duration_since(std::time::Instant::now());
                if left.is_zero() {
                    break;
                }
                handle.wait_idle_for(left);
            }
        }
        self.inner.defaults.mcp.shutdown();
    }

    pub fn forget(&self, session: i64) {
        let Ok(handle) = self.handle(session) else {
            return;
        };
        if let Err(e) = handle.transcript().reload() {
            crate::platform::log::warn(
                "loop",
                format!("session {session}: history reload failed: {e:#}"),
            );
        }
        crate::platform::mem::reclaim();
    }

    pub fn change(&self, session: i64, change: Change) -> Result<Option<std::path::PathBuf>> {
        change::apply(&self.inner, session, change)
    }

    pub(crate) fn apply_effort(&self, session: i64, effort: crate::server::config::Effort) {
        if let Some(handle) = self.inner.get_session(session) {
            handle.config_mut().effort = effort;
        }
    }

    pub(crate) fn effort_value(&self, session: i64) -> &'static str {
        self.inner
            .get_session(session)
            .map(|handle| handle.config().effort.as_str())
            .unwrap_or("auto")
    }

    pub fn booked(&self, session: i64) -> bool {
        self.inner.get_session(session).is_some()
    }

    pub fn cwd(&self, session: i64) -> Option<std::path::PathBuf> {
        self.inner.get_session(session).map(|handle| handle.cwd())
    }

    fn handle(&self, session: i64) -> Result<Arc<Handle>> {
        self.inner
            .get_session(session)
            .with_context(|| format!("session {session} is not booked"))
    }
}

pub(crate) fn bind(inner: &Arc<Inner>, birth: Birth) -> Result<Arc<Handle>> {
    let transcript = Arc::new(super::history::Transcript::open(
        inner.reader.clone(),
        birth.session,
    )?);
    let cwd: Cwd = Arc::new(std::sync::RwLock::new(
        crate::server::agent::tools::workspace::standing_dir(&birth.cwd),
    ));
    let stop = crate::platform::stop::Stop::new();
    let env = inner.defaults.session(
        birth.session,
        cwd.clone(),
        birth.tools.clone(),
        stop,
        birth.vision,
    );
    let handle = Arc::new(Handle::new(birth, env, cwd, transcript));
    crate::platform::mem::reclaim();
    if !inner.insert_session(handle.id, handle.clone()) {
        bail!("session {} is already booked", handle.id);
    }
    Ok(handle)
}

pub(crate) fn unbook(inner: &Arc<Inner>, id: i64) {
    if let Some(handle) = inner.remove_session(id) {
        handle.gone.store(true, Ordering::Release);
        handle.interrupt();
    }
    crate::platform::mem::reclaim();
}

pub(crate) fn kick(inner: &Arc<Inner>, handle: &Arc<Handle>) {
    if handle.gone.load(Ordering::Acquire) || handle.busy.load(Ordering::Acquire) {
        return;
    }
    let Some(next) = next_start(handle) else {
        return;
    };
    let queued = next.queued();
    let start = next.start();
    if let Err(e) = start_turn(inner, handle, start, queued) {
        crate::platform::log::error(
            "loop",
            format!("session {}: queued mail did not start: {e:#}", handle.id),
        );
        next.requeue(handle);
    }
}

fn open_turn(
    inner: &Inner,
    handle: &Handle,
    start: pen::turn::Start,
    queued: bool,
) -> Result<(i64, Mode)> {
    let wake = match &start {
        pen::turn::Start::Wake { text } => Some(text.clone()),
        _ => None,
    };
    let (user, prefix, suffix) = match &start {
        pen::turn::Start::User {
            text,
            prefix,
            suffix,
        } => (Some(text.clone()), prefix.clone(), suffix.clone()),
        _ => (None, None, None),
    };
    handle.stop.reset();
    let mode = mode_of(&start);
    let cwd = handle.cwd();
    let model = Some(handle.model());
    let (turn, opening) = pen::turn::open(&inner.writer, handle.id, start, &cwd, model)?;
    if let Some(opening) = opening {
        handle.transcript().append_user(opening);
    }
    handle.transcript().started();
    if queued {
        inner.emit(
            handle.id,
            Element::Mailbox {
                turn,
                text: user,
                prefix,
                suffix,
            },
        );
    }
    if let Some(text) = wake {
        inner.emit(handle.id, Element::Stream(Stream::Wake(text)));
    }
    Ok((turn, mode))
}

fn start_turn(
    inner: &Arc<Inner>,
    handle: &Arc<Handle>,
    start: pen::turn::Start,
    queued: bool,
) -> Result<i64> {
    if handle
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        bail!("session {} is already in a turn", handle.id);
    }
    if handle.gone.load(Ordering::Acquire) {
        handle.mark_idle();
        bail!("session {} is gone", handle.id);
    }
    let first = handle.transcript().blank();
    let (turn, mode) = match open_turn(inner, handle, start, queued) {
        Ok(pair) => pair,
        Err(e) => {
            handle.mark_idle();
            return Err(e);
        }
    };
    let inner = inner.clone();
    let thread_handle = handle.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("turn-{}", thread_handle.id))
        .spawn(move || {
            let mut guard = TurnGuard {
                inner: inner.clone(),
                handle: thread_handle.clone(),
                pending_close: None,
            };
            let mut current = turn;
            let mut mode = mode;
            let mut first_turn = first;
            loop {
                let outcome = turn::cycle::run(
                    &inner,
                    &thread_handle,
                    current,
                    mode.clone(),
                    first_turn,
                    &mut guard.pending_close,
                );
                first_turn = false;
                match outcome {
                    Ok(turn::Stop::User) => {
                        if thread_handle.gone.load(Ordering::Acquire) {
                            break;
                        }
                        let Some(next) = next_start(&thread_handle) else {
                            break;
                        };
                        if let Some(el) = guard.pending_close.take() {
                            inner.emit(thread_handle.id, el);
                        }
                        match open_turn(&inner, &thread_handle, next.start(), next.queued()) {
                            Ok((next_turn, next_mode)) => {
                                current = next_turn;
                                mode = next_mode;
                            }
                            Err(e) => {
                                crate::platform::log::error(
                                    "loop",
                                    format!(
                                        "session {}: follow-up did not open: {e:#}",
                                        thread_handle.id
                                    ),
                                );
                                break;
                            }
                        }
                    }
                    Ok(_) => break,
                    Err(e) => {
                        crate::platform::log::error(
                            "loop",
                            format!("session {}: turn {current} died: {e:#}", thread_handle.id),
                        );
                        break;
                    }
                }
            }
        });
    if let Err(e) = spawned {
        handle.mark_idle();
        return Err(e.into());
    }
    Ok(turn)
}

struct TurnGuard {
    inner: Arc<Inner>,
    handle: Arc<Handle>,
    pending_close: Option<Element>,
}

impl Drop for TurnGuard {
    fn drop(&mut self) {
        self.handle.stop.reset();
        self.handle.mark_idle();
        if let Some(el) = self.pending_close.take() {
            self.inner.emit(self.handle.id, el);
        }
        kick(&self.inner, &self.handle);
    }
}

fn mode_of(start: &pen::turn::Start) -> Mode {
    match start {
        pen::turn::Start::Compact {
            retention,
            instruction,
            ..
        } => Mode::Compact {
            retention: *retention,
            instruction: instruction.clone(),
        },
        _ => Mode::Normal,
    }
}

fn start_of(handle: &Handle, msg: Message) -> pen::turn::Start {
    match msg {
        Message::Submit {
            prefix,
            text,
            suffix,
        } => pen::turn::Start::User {
            prefix,
            text,
            suffix,
        },
        Message::Compact { retention, focus } => {
            let template = handle.config().compact;
            let instruction = crate::server::agent::request::compact::render_instruction(
                &template,
                focus.as_deref().unwrap_or(""),
            );
            pen::turn::Start::Compact {
                retention,
                instruction,
            }
        }
    }
}

enum Next {
    Wake(String),
    Send(Letter),
}

impl Next {
    fn queued(&self) -> bool {
        matches!(self, Next::Send(_))
    }

    fn start(&self) -> pen::turn::Start {
        match self {
            Next::Wake(text) => pen::turn::Start::Wake { text: text.clone() },
            Next::Send(letter) => pen::turn::Start::User {
                prefix: letter.prefix.clone(),
                text: letter.text.clone(),
                suffix: letter.suffix.clone(),
            },
        }
    }

    fn requeue(&self, handle: &Handle) {
        match self {
            Next::Wake(text) => handle.mailbox.push_wake(text.clone()),
            Next::Send(letter) => handle.mailbox.write(letter.clone()),
        }
    }
}

fn next_start(handle: &Handle) -> Option<Next> {
    if let Some(text) = handle.mailbox.take_wake() {
        return Some(Next::Wake(text));
    }
    handle.mailbox.take().map(Next::Send)
}

fn count(value: i64) -> usize {
    value.max(0) as usize
}
