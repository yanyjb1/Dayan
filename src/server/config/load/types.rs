// The config handle, the state behind it, and the local layers one merge reads.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use serde_yaml::Mapping;

use super::super::model::ModelsConfig;
use super::super::notice::ConfigNotice;
use super::super::paths::{ConfigPaths, Origin};
use super::super::registry::Value;

#[derive(Clone)]
pub struct Config {
    pub(super) inner: Arc<Inner>,
}

pub(super) struct Inner {
    pub(super) paths: ConfigPaths,
    pub(super) models: ModelsConfig,
    // The source layers and the merge over them: one write refreshes both under one lock.
    pub(super) state: RwLock<ConfigState>,
    pub(super) load_notices: Vec<ConfigNotice>,
    pub(super) runtime: std::sync::Mutex<Vec<ConfigNotice>>,
}

pub(super) struct ConfigState {
    pub(super) layers: Layers,
    pub(super) effective: Effective,
}

// Local config layers ordered from highest priority to lowest priority (`.dayan` > `.` > `.mypi`).
pub(super) struct Layers {
    pub(super) entries: Vec<(Origin, PathBuf, Mapping)>,
}

#[derive(Default)]
pub struct Effective {
    pub values: HashMap<&'static str, Value>,
    pub notices: Vec<ConfigNotice>,
}
