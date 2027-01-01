//! Lists, opens and hashes files safely. Strictly read-only.
//!
//! `search`, `dedupe` and `cleanup` all build on this crate, so the rules for
//! touching user files live in one place: never follow links, never download
//! online-only files, and never trust that a file is still the one we listed.

#![forbid(unsafe_code)]
// Tests may delete their own files. See clippy.toml.
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod file_check;
mod hash;
mod walk;

use std::io;
use std::path::{Path, PathBuf};

pub use file_check::{
    AttributeReader, FileId, OFFLINE, OpenFile, PINNED, RECALL_ON_DATA_ACCESS, RECALL_ON_OPEN,
    Sharing, Stopped, is_online_only, open_unchanged, open_unchanged_sharing, still_unchanged,
    windows_attributes,
};
pub use hash::{Hash, hash_start};
pub use walk::{Listing, QUARANTINE_FOLDER, is_in_quarantine, list_files};

/// Why a file or folder is missing from the results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// Locked, no permission, damaged and so on. Holds the message to show.
    Unreadable(String),
    /// It was there when we listed it, and gone when we came to read it.
    Vanished,
    /// Its size, modified time or identity changed during the scan.
    Changed,
}

impl Reason {
    pub fn from_io(err: &io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::NotFound => Reason::Vanished,
            _ => Reason::Unreadable(err.to_string()),
        }
    }
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reason::Unreadable(message) => write!(f, "{message}"),
            Reason::Vanished => write!(f, "disappeared during the scan"),
            Reason::Changed => write!(f, "changed during the scan"),
        }
    }
}

/// A file or folder we had to leave out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub reason: Reason,
}

impl Problem {
    pub fn new(path: &Path, reason: Reason) -> Self {
        let path = path.to_path_buf();
        Problem { path, reason }
    }
}
