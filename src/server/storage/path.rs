//! Where the database lives.

use std::path::PathBuf;

/// The sessions database's file name.
pub const DB_FILE: &str = "history.db";

/// Where the sessions database lives by default: in the current working directory.
pub fn default_path() -> PathBuf {
    std::env::current_dir()
        .unwrap_or_default()
        .join(DB_FILE)
}
