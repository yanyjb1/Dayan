//! Profile types.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedProfile {
    pub system: String,
    pub compact_instruction: String,
}
