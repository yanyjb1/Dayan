//! Profile discovery and resolution. A profile is a local directory under `profiles/`.

mod discover;
mod resolve;
mod types;

pub use discover::{list, locate};
pub use resolve::{resolve, resolve_compact};
pub use types::ResolvedProfile;
