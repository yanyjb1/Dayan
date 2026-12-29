// Local-only config discovery: `.dayan/` > `.` (cwd) > `.mypi/`, never reading global home paths.

use std::path::{Path, PathBuf};

pub const CONFIG_FILE: &str = "config.yaml";
pub const CONFIG_FILE_ALT: &str = "config.yml";
pub const MODELS_FILE: &str = "models.yaml";
pub const MODELS_FILE_ALT: &str = "models.yml";
pub const PROFILES_SUBDIR: &str = "profiles";
pub const SYSTEM_FILE: &str = "system.md";
pub const COMPACT_FILE: &str = "compact.md";
pub const MCP_FILE: &str = "mcp.json";
pub const DAYAN_DIR: &str = ".dayan";
pub const MYPI_DIR: &str = ".mypi";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Dayan,
    Local,
    Mypi,
}

impl Origin {
    pub fn label(self) -> &'static str {
        match self {
            Origin::Dayan => DAYAN_DIR,
            Origin::Local => ".",
            Origin::Mypi => MYPI_DIR,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConfigPaths {
    // Ordered from highest priority to lowest priority: `.dayan` > `.` > `.mypi`.
    roots: Vec<(Origin, PathBuf)>,
}

impl ConfigPaths {
    pub fn new(roots: Vec<(Origin, PathBuf)>) -> Self {
        let mut out: Vec<(Origin, PathBuf)> = Vec::new();
        for (origin, root) in roots {
            let root = absolute(&root);
            if out.iter().any(|(_, seen)| *seen == root) {
                continue;
            }
            out.push((origin, root));
        }
        Self { roots: out }
    }

    // The process's local roots, anchored at the startup working directory.
    pub fn startup() -> Self {
        Self::roots_at(&std::env::current_dir().unwrap_or_default())
    }

    // One directory's local roots: `.dayan/`, the directory itself, then `.mypi/` (compatibility).
    // Never walks parent directories or global system config directories.
    pub fn for_cwd(cwd: &Path) -> Self {
        Self::roots_at(cwd)
    }

    fn roots_at(cwd: &Path) -> Self {
        let mut roots = Vec::new();
        let dayan = cwd.join(DAYAN_DIR);
        if dayan.is_dir() {
            roots.push((Origin::Dayan, dayan));
        }
        roots.push((Origin::Local, cwd.to_path_buf()));
        let mypi = cwd.join(MYPI_DIR);
        if mypi.is_dir() {
            roots.push((Origin::Mypi, mypi));
        }
        Self::new(roots)
    }

    pub fn primary_root(&self) -> Option<&Path> {
        self.roots.first().map(|(_, p)| p.as_path())
    }

    pub fn roots(&self) -> &[(Origin, PathBuf)] {
        &self.roots
    }

    pub fn config_files(&self) -> Vec<(Origin, PathBuf)> {
        self.existing_any(&[CONFIG_FILE, CONFIG_FILE_ALT])
    }

    pub fn models_files(&self) -> Vec<(Origin, PathBuf)> {
        self.existing_any(&[MODELS_FILE, MODELS_FILE_ALT])
    }

    pub fn models_file(&self) -> Option<(Origin, PathBuf)> {
        self.models_files().into_iter().next()
    }

    pub fn mcp_files(&self) -> Vec<(Origin, PathBuf)> {
        self.existing_any(&[MCP_FILE])
    }

    pub fn profiles_dirs(&self) -> Vec<(Origin, PathBuf)> {
        self.roots
            .iter()
            .filter_map(|(origin, root)| {
                let p = root.join(PROFILES_SUBDIR);
                p.is_dir().then_some((*origin, p))
            })
            .collect()
    }

    fn existing_any(&self, names: &[&str]) -> Vec<(Origin, PathBuf)> {
        self.roots
            .iter()
            .filter_map(|(origin, root)| {
                names
                    .iter()
                    .map(|name| root.join(name))
                    .find(|p| p.is_file())
                    .map(|p| (*origin, p))
            })
            .collect()
    }
}

fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        return p.to_path_buf();
    }
    match std::env::current_dir() {
        Ok(cwd) => cwd.join(p),
        Err(_) => p.to_path_buf(),
    }
}
