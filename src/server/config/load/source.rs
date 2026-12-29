// Reading local config layers off disk without writing anything implicitly on startup.

use std::path::Path;

use serde_yaml::{Mapping, Value as Yaml};

use super::super::notice::{ConfigNotice, warn, warn_args};
use super::super::paths::{ConfigPaths, Origin};
use super::types::Layers;

impl Layers {
    pub(super) fn read(paths: &ConfigPaths, notices: &mut Vec<ConfigNotice>) -> Self {
        let mut entries = Vec::new();
        for (origin, path) in paths.config_files() {
            let file = path.display().to_string();
            match read(&path, notices) {
                Ok(map) => entries.push((origin, path, map)),
                Err(problem) => notices.push(warn_args(
                    "config",
                    &file,
                    "config_unreadable",
                    "next_layer",
                    serde_json::json!({"detail": problem}),
                )),
            }
        }
        if entries.len() > 1
            && let Some((top_origin, top_path, _)) = entries.first()
        {
            for (lower_origin, lower_path, _) in entries.iter().skip(1) {
                if *top_origin == Origin::Dayan && *lower_origin == Origin::Mypi {
                    eprintln!(
                        "dayan warning: both `{}` and `{}` exist; `.dayan` takes precedence over `.mypi`",
                        top_path.display(),
                        lower_path.display()
                    );
                }
            }
        }
        Layers { entries }
    }
}

// One file, read and parsed once: the `config:` block it carries, and a notice per other top key.
pub(super) fn read(path: &Path, notices: &mut Vec<ConfigNotice>) -> Result<Mapping, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let root: Yaml = serde_yaml::from_str(&text).map_err(|e| e.to_string())?;
    let top = root
        .as_mapping()
        .ok_or_else(|| "the file must be a mapping".to_string())?;
    for key in top.keys() {
        if let Some(name) = key.as_str()
            && name != "config"
        {
            notices.push(warn(
                name,
                &path.display().to_string(),
                "config_unknown_top_key",
                "ignored",
            ));
        }
    }
    let config = top
        .get("config")
        .ok_or_else(|| "missing the `config:` block".to_string())?;
    config
        .as_mapping()
        .cloned()
        .ok_or_else(|| "`config:` must be a mapping".to_string())
}

pub(super) fn child<'a>(map: &'a Mapping, path: &str) -> Option<&'a Mapping> {
    let mut cur = map;
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        cur = cur.get(seg)?.as_mapping()?;
    }
    Some(cur)
}
