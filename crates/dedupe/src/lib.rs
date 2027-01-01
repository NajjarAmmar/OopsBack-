//! Find files with identical content. Read-only: it only reports duplicates;
//! deleting them is the job of the `cleanup` crate.
//!
//! Skeleton only. Planned for roadmap step 1 (BLAKE3 hashing).

#![forbid(unsafe_code)]

use std::path::PathBuf;

use oopsback_core::{Error, FileInfo};

/// A set of files whose content is byte-for-byte the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroup {
    /// Size of each file in the group (they are all equal).
    pub size: u64,
    /// Always two or more files.
    pub files: Vec<FileInfo>,
}

/// Looks for duplicates in the given folders and everything below them.
pub fn find_duplicates(_roots: &[PathBuf]) -> Result<Vec<DuplicateGroup>, Error> {
    Err(Error::NotImplemented("dupes"))
}
