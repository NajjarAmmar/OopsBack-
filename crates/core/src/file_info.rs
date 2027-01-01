use std::path::PathBuf;
use std::time::SystemTime;

/// What we know about one file, as produced by search and dedupe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub path: PathBuf,
    pub size: u64,
    /// `None` when the file system could not tell us; not every one can.
    pub modified: Option<SystemTime>,
}
