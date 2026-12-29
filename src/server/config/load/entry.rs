// Config construction: strictly local files only, zero implicit file creation on startup.

use std::sync::{Arc, Mutex, RwLock};

use anyhow::{Context as _, anyhow};

use super::super::model;
use super::super::paths::{self, ConfigPaths};
use super::effective;
use super::types::{Config, Inner, Layers};

impl Config {
    pub fn load() -> anyhow::Result<Self> {
        Self::read(ConfigPaths::startup())
    }

    fn read(paths: ConfigPaths) -> anyhow::Result<Self> {
        let model_files = paths.models_files();
        let Some((chosen_origin, models_path)) = model_files.first().cloned() else {
            let searched = paths
                .roots()
                .iter()
                .map(|(_, root)| root.join(paths::MODELS_FILE).display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(anyhow!(
                "no {} (or {}) found in the current directory (checked: {}). Run `dayan setup` to create starter config files here.",
                paths::MODELS_FILE,
                paths::MODELS_FILE_ALT,
                searched
            ));
        };
        for (other_origin, other_path) in model_files.iter().skip(1) {
            eprintln!(
                "dayan warning: multiple model files found; using `{}` ({}) and ignoring `{}` ({})",
                models_path.display(),
                chosen_origin.label(),
                other_path.display(),
                other_origin.label(),
            );
        }

        let text = std::fs::read_to_string(&models_path)
            .with_context(|| format!("failed to read {}", models_path.display()))?;
        let models = model::parse(&text, &models_path.display().to_string())?;
        let mut notices = models.1;
        let _ = super::super::profile::list(&paths, &mut notices);
        let layers = Layers::read(&paths, &mut notices);
        let state = effective::compose(layers, &models.0);
        Ok(Config {
            inner: Arc::new(Inner {
                paths,
                models: models.0,
                state: RwLock::new(state),
                load_notices: notices,
                runtime: Mutex::new(Vec::new()),
            }),
        })
    }
}
