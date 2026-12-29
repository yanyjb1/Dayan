// One field at a time, as the caller named it.

use std::path::PathBuf;

use anyhow::Result;

use super::book::Inner;
use crate::server::storage::{Row, Submit};

// One session-scoped change.
#[derive(Debug, Clone)]
pub enum Change {
    Model {
        provider: String,
        model: String,
        vision: bool,
        sampling: crate::server::config::Sampling,
    },
    Cwd(PathBuf),
}

pub(crate) fn apply(inner: &Inner, session: i64, change: Change) -> Result<Option<PathBuf>> {
    let handle = inner.get_session(session);
    match change {
        Change::Model {
            provider,
            model,
            vision,
            sampling,
        } => {
            if inner.settings.scrooge {
                anyhow::bail!("this loop does not allow a model change mid-session");
            }
            if let Some(handle) = &handle {
                {
                    let mut config = handle.config_mut();
                    config.provider = provider.clone();
                    config.model = model.clone();
                    config.effort = crate::server::config::Effort::Auto;
                    config.sampling = sampling;
                }
                handle.headers.renew_session();
                handle.env().vision = vision;
            }
            inner.writer.push(Submit {
                rows: vec![Row::Switch {
                    session,
                    model: Some((provider, model)),
                }],
            })?;
        }
        Change::Cwd(path) => {
            let base = match &handle {
                Some(handle) => handle.cwd(),
                None => {
                    let reader = inner.reader.reader()?;
                    let row = reader
                        .session(session)?
                        .ok_or_else(|| anyhow::anyhow!("no session {session}"))?;
                    PathBuf::from(row["cwd"].as_str().unwrap_or_default())
                }
            };
            let real = crate::server::agent::tools::workspace::resolve_dir(
                &base,
                &path.to_string_lossy(),
            )?;
            if let Some(handle) = &handle {
                handle.chdir(real.clone());
            }
            if real != base {
                inner.writer.push(Submit {
                    rows: vec![Row::MoveCwd {
                        session,
                        cwd: real.to_string_lossy().into_owned(),
                    }],
                })?;
            }
            return Ok(Some(real));
        }
    }
    Ok(None)
}
