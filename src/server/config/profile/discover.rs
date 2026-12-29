use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use super::super::notice::{ConfigNotice, warn};
use super::super::paths::{self, ConfigPaths, Origin};

static WARNED_SHADOWS: LazyLock<Mutex<HashSet<(String, PathBuf, PathBuf)>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

pub fn locate(paths: &ConfigPaths, name: &str, notices: &mut Vec<ConfigNotice>) -> Option<PathBuf> {
    let (found, unusable) = collect(paths, notices);
    if unusable.contains(name) {
        return None;
    }
    found.get(name).map(|(_, dir)| dir.clone())
}

pub fn list(paths: &ConfigPaths, notices: &mut Vec<ConfigNotice>) -> Vec<String> {
    let (found, unusable) = collect(paths, notices);
    let mut out: Vec<String> = found
        .keys()
        .filter(|n| !unusable.contains(*n))
        .cloned()
        .collect();
    out.sort();
    out
}

pub(super) fn collect(
    paths: &ConfigPaths,
    notices: &mut Vec<ConfigNotice>,
) -> (BTreeMap<String, (Origin, PathBuf)>, BTreeSet<String>) {
    let mut found: BTreeMap<String, (Origin, PathBuf)> = BTreeMap::new();
    let mut unusable: BTreeSet<String> = BTreeSet::new();
    for (origin, root) in paths.profiles_dirs() {
        let mut local: BTreeMap<String, PathBuf> = BTreeMap::new();
        for dir in scan(&root) {
            let name = dir_name(&root, &dir);
            if local.contains_key(&name) {
                unusable.insert(name.clone());
                notices.push(warn(
                    &format!("profile.{name}"),
                    &root.display().to_string(),
                    "config_profile_duplicate",
                    "unusable",
                ));
            } else {
                local.insert(name, dir);
            }
        }
        for (name, dir) in local {
            if unusable.contains(&name) {
                continue;
            }
            if let Some((chosen_origin, chosen_dir)) = found.get(&name) {
                notices.push(warn(
                    &format!("profile.{name}"),
                    &dir.display().to_string(),
                    "config_profile_shadowed",
                    chosen_origin.label(),
                ));
                warn_shadow_once(&name, *chosen_origin, chosen_dir, origin, &dir);
            } else {
                found.insert(name, (origin, dir));
            }
        }
    }
    for name in &unusable {
        found.remove(name);
    }
    (found, unusable)
}

fn warn_shadow_once(
    name: &str,
    chosen_origin: Origin,
    chosen_dir: &Path,
    ignored_origin: Origin,
    ignored_dir: &Path,
) {
    let key = (
        name.to_string(),
        chosen_dir.to_path_buf(),
        ignored_dir.to_path_buf(),
    );
    let mut seen = WARNED_SHADOWS.lock().unwrap_or_else(|e| e.into_inner());
    if seen.insert(key) {
        eprintln!(
            "dayan warning: duplicate profile `{name}` found in `{}` ({}) and `{}` ({}); using `{}` ({})",
            chosen_dir.display(),
            chosen_origin.label(),
            ignored_dir.display(),
            ignored_origin.label(),
            chosen_dir.display(),
            chosen_origin.label(),
        );
    }
}

fn scan(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(root) else {
        return out;
    };
    walk(read, &mut out);
    out.sort();
    out
}

fn walk(read: std::fs::ReadDir, out: &mut Vec<PathBuf>) {
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if path.join(paths::SYSTEM_FILE).is_file() {
            out.push(path.clone());
        }
        if let Ok(sub) = std::fs::read_dir(&path) {
            walk(sub, out);
        }
    }
}

fn dir_name(root: &Path, dir: &Path) -> String {
    dir.strip_prefix(root)
        .unwrap_or(dir)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(".")
}
