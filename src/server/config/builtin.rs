// Starter template tree for `dayan setup`: never written implicitly on startup.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use include_dir::{Dir, File, include_dir};

use super::{paths, registry};

static TREE: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/src/server/config/builtin");

// Write starter files (`models.yaml`, `config.yaml`, `profiles/example/*`) into `root`,
// skipping any file that already exists. Returns the paths that were created.
pub fn scaffold(root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(root)
        .with_context(|| format!("failed to create {}", root.display()))?;
    let mut landings = Vec::new();
    land(&TREE, Path::new(""), &mut landings);
    let mut created = Vec::new();
    for (inside, file) in landings {
        let path = root.join(&inside);
        if path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, file.contents())
            .with_context(|| format!("failed to write {}", path.display()))?;
        created.push(path);
    }
    let cfg_yaml = root.join(paths::CONFIG_FILE);
    let cfg_yml = root.join(paths::CONFIG_FILE_ALT);
    if !cfg_yaml.exists() && !cfg_yml.exists() {
        std::fs::write(&cfg_yaml, registry::template())
            .with_context(|| format!("failed to write {}", cfg_yaml.display()))?;
        created.push(cfg_yaml);
    }
    Ok(created)
}

fn land(dir: &'static Dir<'static>, at: &Path, out: &mut Vec<(PathBuf, &'static File<'static>)>) {
    for file in dir.files() {
        out.push((at.join(name_of(file.path())), file));
    }
    for sub in dir.dirs() {
        land(sub, &at.join(name_of(sub.path())), out);
    }
}

fn name_of(path: &Path) -> &Path {
    match path.file_name() {
        Some(name) => Path::new(name),
        None => Path::new(""),
    }
}
