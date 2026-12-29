// Workspace directory resolution for session initialization and MCP server cwd.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};

use super::contract::call::Cwd;

pub struct Workspace {
    shared: Cwd,
}

impl Workspace {
    pub fn new(shared: Cwd) -> Self {
        Self { shared }
    }

    pub fn cwd(&self) -> PathBuf {
        self.shared
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

// `\\?\C:\x` -> `C:\x`: the windows canonical form without its verbatim prefix.
pub(crate) fn unverbatim(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) => PathBuf::from(rest),
        None => p,
    }
}

pub(crate) fn canonicalize_lenient(p: &Path) -> PathBuf {
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(real) = cur.canonicalize() {
            let mut out = unverbatim(real);
            for part in tail.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (cur.parent().map(|x| x.to_path_buf()), cur.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_os_string());
                cur = parent;
            }
            _ => return p.to_path_buf(),
        }
    }
}

// A directory that exists and is a directory.
pub fn resolve_dir(cwd: &Path, raw: &str) -> Result<PathBuf> {
    anyhow::ensure!(!raw.trim().is_empty(), "empty path");
    let raw = raw.trim();
    let target =
        crate::platform::env::expand(raw).context("no home directory to expand `~` into")?;
    let target = if target.is_absolute() {
        target
    } else {
        cwd.join(target)
    };
    let real = unverbatim(target.canonicalize().with_context(|| "no such dir")?);
    anyhow::ensure!(real.is_dir(), "not a directory");
    Ok(real)
}

pub fn launch_dir(raw: &str) -> PathBuf {
    let raw = raw.trim();
    let Some(given) = crate::platform::env::expand(raw) else {
        return canonicalize_lenient(&crate::platform::env::temp_dir());
    };
    let given = if given.is_absolute() {
        given
    } else {
        std::env::current_dir().unwrap_or_default().join(given)
    };
    standing_dir(&given)
}

pub fn standing_dir(dir: &Path) -> PathBuf {
    let real = canonicalize_lenient(dir);
    if real.is_dir() {
        return real;
    }
    canonicalize_lenient(&crate::platform::env::temp_dir())
}
