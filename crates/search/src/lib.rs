//! Find files by name, type, size and date. Read-only: never changes a file.
//!
//! Skeleton only. Planned for roadmap step 2 (SQLite FTS5 index).

#![forbid(unsafe_code)]

use std::path::Path;
use std::time::SystemTime;

use oopsback_core::{Error, FileInfo};

/// What to look for. Every field is optional; `None` means "any".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    /// Part of the file name, ignoring case.
    pub name_contains: Option<String>,
    /// File extension without the dot, e.g. "jpg".
    pub extension: Option<String>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    pub modified_after: Option<SystemTime>,
    pub modified_before: Option<SystemTime>,
}

/// Searches `root` and everything below it.
pub fn search(_root: &Path, _query: &SearchQuery) -> Result<Vec<FileInfo>, Error> {
    Err(Error::NotImplemented("search"))
}
