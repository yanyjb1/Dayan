// The config handle's public surface: paths, model table, profile & compaction resolution.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::anyhow;

use super::super::model::{self, ResolvedModel};
use super::super::paths::{self, ConfigPaths};
use super::super::profile::{self, ResolvedProfile};
use super::super::registry::{TypedKey, Value};
use super::super::schema::{
    KEY_CONFIG_SERVER_API_DEFAULT_MODEL, KEY_CONFIG_SERVER_REQUEST_COMPACT_INSTRUCTION_FILE,
};
use super::super::write;
use super::source::child;
use super::types::Config;

impl Config {
    pub fn paths(&self) -> &ConfigPaths {
        &self.inner.paths
    }

    pub fn models(&self) -> impl Iterator<Item = (&str, &model::ModelEntry)> {
        self.inner.models.models()
    }

    pub fn model_by_id(&self, address: &str) -> Option<ResolvedModel> {
        self.inner.models.model_by_id(address)
    }

    pub fn resolve_key(&self, provider: &model::Provider) -> String {
        self.inner.models.resolve_key(provider)
    }

    // The model requests use when the session names none.
    pub fn default_model(&self) -> Option<ResolvedModel> {
        let configured = self.get(KEY_CONFIG_SERVER_API_DEFAULT_MODEL);
        self.inner.models.default_model(configured.as_deref())
    }

    // Resolve a named profile from local roots at `cwd` (`.dayan` > `.` > `.mypi`).
    // When `name` is `None`, returns a blank system prompt with the resolved compaction instruction.
    pub fn resolve_profile(&self, name: Option<&str>, cwd: &Path) -> anyhow::Result<ResolvedProfile> {
        let paths = ConfigPaths::for_cwd(cwd);
        let compact = self
            .profile_value(&paths, KEY_CONFIG_SERVER_REQUEST_COMPACT_INSTRUCTION_FILE)
            .map(PathBuf::from);
        let mut notices = Vec::new();
        let resolved = match name {
            Some(name) => profile::resolve(&paths, name, compact.as_deref(), &mut notices),
            None => Ok(ResolvedProfile {
                system: String::new(),
                compact_instruction: profile::resolve_compact(compact.as_deref(), &mut notices),
            }),
        };
        self.record_notices(notices);
        resolved
    }

    // Resolve only the compaction instruction for `cwd` (used when rebooking archived sessions).
    pub fn resolve_compact(&self, cwd: &Path) -> String {
        let paths = ConfigPaths::for_cwd(cwd);
        let compact = self
            .profile_value(&paths, KEY_CONFIG_SERVER_REQUEST_COMPACT_INSTRUCTION_FILE)
            .map(PathBuf::from);
        let mut notices = Vec::new();
        let out = profile::resolve_compact(compact.as_deref(), &mut notices);
        self.record_notices(notices);
        out
    }

    // The profile names the local directory at `cwd` may open with.
    pub fn profiles(&self, cwd: &Path) -> Vec<String> {
        let paths = ConfigPaths::for_cwd(cwd);
        profile::list(&paths, &mut Vec::new())
    }

    pub fn set_default_model(&self, id: &str) -> anyhow::Result<PathBuf> {
        self.inner
            .models
            .model_by_id(id)
            .ok_or_else(|| anyhow!("unknown model: {id}"))?;
        let target = self.layer_target("server.api", "defaultModel");
        write::write_key(&target, &["config", "server", "api", "defaultModel"], id)?;
        self.record("server.api", "defaultModel", id);
        Ok(target)
    }

    // Every provider the request half can reach, credentials expanded.
    pub fn providers(&self) -> Vec<model::Provider> {
        self.inner
            .models
            .providers
            .iter()
            .map(|provider| model::Provider {
                name: provider.name.clone(),
                base_url: provider.base_url.clone(),
                protocol: provider.protocol,
                api_key: self.inner.models.resolve_key(provider),
                auth_header: provider.auth_header,
                custom_headers: provider.custom_headers.clone(),
                retry_statuses: provider.retry_statuses.clone(),
                models: provider.models.clone(),
            })
            .collect()
    }

    // The declared output cap of every configured model, keyed `provider:model`.
    pub fn output_caps(&self) -> BTreeMap<String, u32> {
        self.models()
            .map(|(provider, entry)| {
                let address = format!("{provider}:{}", entry.id);
                (address, entry.max_output_tokens.min(u32::MAX as u64) as u32)
            })
            .collect()
    }

    // The file one key is written to: the highest layer that already holds it, else the highest existing layer, else primary root.
    fn layer_target(&self, section: &str, leaf: &str) -> PathBuf {
        let state = self.inner.state.read().unwrap_or_else(|e| e.into_inner());
        for (_, path, map) in &state.layers.entries {
            if child(map, section).and_then(|m| m.get(leaf)).is_some() {
                return path.clone();
            }
        }
        if let Some((_, path, _)) = state.layers.entries.first() {
            return path.clone();
        }
        self.inner
            .paths
            .primary_root()
            .map(|r| r.join(paths::CONFIG_FILE))
            .unwrap_or_else(|| PathBuf::from(paths::CONFIG_FILE))
    }

    // A written key lands in memory too: the layer it was written to takes the value, and the merge
    // runs again, so the process reads what it just wrote.
    fn record(&self, section: &str, leaf: &str, value: &str) {
        let target = self.layer_target(section, leaf);
        {
            let mut state = self.inner.state.write().unwrap_or_else(|e| e.into_inner());
            if let Some((_, _, map)) = state
                .layers
                .entries
                .iter_mut()
                .find(|(_, path, _)| *path == target)
                && let Some(slot) = child_mut(map, section).and_then(|m| m.get_mut(leaf))
            {
                *slot = serde_yaml::Value::String(value.to_string());
            }
        }
        self.refresh();
    }

    // One config key, read as the profile resolution of `cwd` sees it.
    fn profile_value(
        &self,
        paths: &ConfigPaths,
        key: TypedKey<Option<String>>,
    ) -> Option<String> {
        let mut notices = Vec::new();
        let layers = super::types::Layers::read(paths, &mut notices);
        self.record_notices(notices);
        let merged = super::effective::merge(&layers, &self.inner.models);
        merged
            .values
            .get(key.full())
            .and_then(Value::as_text)
            .map(str::to_string)
    }

    fn record_notices(&self, notices: Vec<crate::server::config::ConfigNotice>) {
        if notices.is_empty() {
            return;
        }
        if let Ok(mut runtime) = self.inner.runtime.lock() {
            runtime.extend(notices);
        }
    }
}

fn child_mut<'a>(
    map: &'a mut serde_yaml::Mapping,
    path: &str,
) -> Option<&'a mut serde_yaml::Mapping> {
    let mut cur = map;
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        cur = cur.get_mut(seg)?.as_mapping_mut()?;
    }
    Some(cur)
}
